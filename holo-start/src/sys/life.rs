//! Process life: single instance, crash restart, crash log, session actions, places.
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{GetLastError, CloseHandle, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LUID, RECT, WPARAM};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Recovery::{RegisterApplicationRestart, RESTART_NO_PATCH, RESTART_NO_REBOOT};
use windows::Win32::System::Shutdown::{
    ExitWindowsEx, LockWorkStation, EWX_HYBRID_SHUTDOWN, EWX_LOGOFF, EWX_POWEROFF, EWX_REBOOT, EWX_SHUTDOWN,
    SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER, SHTDN_REASON_MINOR_OTHER,
};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowRect, IsWindowVisible, PostMessageW, RegisterWindowMessageW,
    ASFW_ANY, HWND_BROADCAST, SC_MONITORPOWER, SW_SHOWNORMAL, WM_SYSCOMMAND,
};

use super::util::wide;

/// Window class of the resident main window (other tools find it with FindWindowW).
pub const MAIN_CLASS: &str = "HoloStart.Main";
/// RegisterWindowMessageW names other processes (dock mod, top-bar mod) use to talk to us.
pub const MSG_TOGGLE: &str = "HoloStart.Toggle";   // wParam 0 = toggle, 1 = open, 2 = close
pub const MSG_ISLAND: &str = "HoloStart.Island";   // we SEND this to the top bar: wParam 1 = hide its island pill, 0 = show
/// The top bar's window classes (local@top-bar.wh.cpp kClassName / kIslandClass).
pub const BAR_CLASS: &str = "WindhawkTopBar";
pub const BAR_ISLAND_CLASS: &str = "WindhawkTopBarIsland";
/// Command-line flag RegisterApplicationRestart passes when Windows restarts us after a crash/hang.
pub const RESTARTED_ARG: &str = "--restarted";

/// Crash-loop rule (D11): this many crashes within CRASH_WINDOW_MS -> safe mode.
pub const CRASH_LIMIT: usize = 3;
pub const CRASH_WINDOW_MS: i64 = 60_000;

static SAFE: AtomicBool = AtomicBool::new(false);
static PANICS_LOGGED: AtomicU32 = AtomicU32::new(0);

/// Returns false if another instance already runs (then the caller asks it to open and exits).
/// (It also posts the "open" request itself, so calling post_self_open afterwards is optional and harmless.)
pub fn single_instance() -> bool {
    let name = wide(r"Local\HoloStart.SingleInstance");
    unsafe {
        match CreateMutexW(None, false, PCWSTR(name.as_ptr())) {
            Ok(h) => {
                let exists = GetLastError() == ERROR_ALREADY_EXISTS;
                if exists {
                    let _ = CloseHandle(h);
                    post_self_open(HWND::default());
                    return false;
                }
                let _ = h; // never closed: held for the life of the process
                true
            }
            Err(_) => true, // cannot tell: run
        }
    }
}

/// RegisterApplicationRestart + panic hook that writes paths::data_dir()/crash.log. Call once at start.
/// Also applies the crash-loop guard: if the app crashed CRASH_LIMIT times within 60 s, safe_mode() becomes true
/// (start hidden, do not hook; hook::install refuses) and no restart is registered.
pub fn install_crash_handling() {
    let dir = super::paths::data_dir();
    let stamps_path = dir.join("crashes.txt");
    let now = super::util::now_ms();
    let restarted = std::env::args().any(|a| a == RESTARTED_ARG);
    if restarted {
        append_line(&stamps_path, &now.to_string());
    }
    let text = std::fs::read_to_string(&stamps_path).unwrap_or_default();
    let stamps = parse_stamps(&text);
    if crash_loop(&stamps, now) {
        SAFE.store(true, Ordering::SeqCst);
        log(&format!("crash loop: {} crashes within 60 s; starting hidden without the Win hook", CRASH_LIMIT));
    } else {
        let cmd = wide(RESTARTED_ARG);
        unsafe {
            let _ = RegisterApplicationRestart(PCWSTR(cmd.as_ptr()), RESTART_NO_PATCH | RESTART_NO_REBOOT);
        }
    }
    // Keep only recent stamps.
    let keep: Vec<String> = stamps.iter().filter(|&&t| now - t < 3_600_000).map(|t| t.to_string()).collect();
    let _ = std::fs::write(&stamps_path, keep.join("\n") + if keep.is_empty() { "" } else { "\n" });

    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let n = PANICS_LOGGED.fetch_add(1, Ordering::SeqCst);
        if n < 20 {
            let th = std::thread::current();
            let bt = std::backtrace::Backtrace::force_capture();
            log(&format!("panic on thread '{}': {}\n{}", th.name().unwrap_or("?"), info, bt));
            append_line(&super::paths::data_dir().join("crashes.txt"), &super::util::now_ms().to_string());
        }
        prev(info);
    }));
    native::install();
}

/// True when the crash-loop guard tripped (D11): start hidden, do not install the hook.
pub fn safe_mode() -> bool {
    SAFE.load(Ordering::SeqCst)
}

/// Epoch-ms stamps, one per line; garbage ignored.
pub fn parse_stamps(text: &str) -> Vec<i64> {
    text.lines().filter_map(|l| l.trim().parse::<i64>().ok()).collect()
}

/// D11: CRASH_LIMIT or more stamps in the last CRASH_WINDOW_MS.
pub fn crash_loop(stamps: &[i64], now: i64) -> bool {
    stamps.iter().filter(|&&t| t <= now && now - t <= CRASH_WINDOW_MS).count() >= CRASH_LIMIT
}

/// Append a timestamped entry to data_dir()/crash.log (rotated to crash.old.log at 1 MB).
pub fn log(msg: &str) {
    let dir = super::paths::data_dir();
    let path = dir.join("crash.log");
    if std::fs::metadata(&path).map(|m| m.len() > 1_000_000).unwrap_or(false) {
        let _ = std::fs::rename(&path, dir.join("crash.old.log"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{}] pid {} {}", super::util::now_ms(), std::process::id(), msg);
    }
}

fn append_line(path: &std::path::Path, line: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

/// Native crashes (access violations etc.) never reach the panic hook: log them and count them for the guard,
/// then let Windows continue (WER + RegisterApplicationRestart).
mod native {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn SetUnhandledExceptionFilter(f: Option<unsafe extern "system" fn(*const c_void) -> i32>) -> *const c_void;
    }
    unsafe extern "system" fn filter(ptrs: *const c_void) -> i32 {
        // EXCEPTION_POINTERS { EXCEPTION_RECORD* rec, CONTEXT* ctx }; EXCEPTION_RECORD { u32 code, u32 flags, rec*, addr* }
        let (mut code, mut addr) = (0u32, 0usize);
        if !ptrs.is_null() {
            let rec = *(ptrs as *const *const u8);
            if !rec.is_null() {
                code = *(rec as *const u32);
                addr = *(rec.add(16) as *const usize);
            }
        }
        super::log(&format!("native crash: exception 0x{code:08x} at 0x{addr:x}"));
        super::append_line(&super::super::paths::data_dir().join("crashes.txt"), &super::super::util::now_ms().to_string());
        0 // EXCEPTION_CONTINUE_SEARCH
    }
    pub fn install() {
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Session { Lock, SignOut, Sleep, Restart, ShutDown }
pub fn session(s: Session) -> windows::core::Result<()> {
    let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
    unsafe {
        match s {
            Session::Lock => LockWorkStation(),
            Session::SignOut => ExitWindowsEx(EWX_LOGOFF, reason),
            Session::Sleep => {
                // This PC is Modern Standby (S0 low power idle, no S3, hibernate off). SetSuspendState(FALSE) is the
                // documented call; if the platform refuses it, switching the display off enters Modern Standby.
                if SetSuspendState(false, false, false).as_bool() {
                    Ok(())
                } else {
                    PostMessageW(HWND_BROADCAST, WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2))
                }
            }
            Session::Restart => {
                enable_shutdown_privilege();
                ExitWindowsEx(EWX_REBOOT, reason)
            }
            Session::ShutDown => {
                enable_shutdown_privilege();
                // Like Start: hybrid shutdown (Fast Startup) when available, else a plain power-off.
                ExitWindowsEx(EWX_SHUTDOWN | EWX_POWEROFF | EWX_HYBRID_SHUTDOWN, reason)
                    .or_else(|_| ExitWindowsEx(EWX_SHUTDOWN | EWX_POWEROFF, reason))
            }
        }
    }
}

unsafe fn enable_shutdown_privilege() {
    let mut token = HANDLE::default();
    if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).is_err() {
        return;
    }
    let mut luid = LUID::default();
    if LookupPrivilegeValueW(PCWSTR::null(), SE_SHUTDOWN_NAME, &mut luid).is_ok() {
        let tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
        };
        let _ = AdjustTokenPrivileges(token, false, Some(&tp), 0, None, None);
    }
    let _ = CloseHandle(token);
}

#[derive(Clone, Copy, Debug)]
pub enum Place { Settings, FileExplorer, Downloads, Documents, AccountSettings }

/// The ShellExecute target for a place.
pub fn place_target(p: Place) -> &'static str {
    match p {
        Place::Settings => "ms-settings:",
        Place::FileExplorer => "explorer.exe",
        Place::Downloads => "shell:Downloads",
        Place::Documents => "shell:Personal",
        Place::AccountSettings => "ms-settings:yourinfo",
    }
}

pub fn open_place(p: Place) -> windows::core::Result<()> {
    shell_open(place_target(p))
}

/// ShellExecute "open" (used for places and URIs).
pub fn shell_open(target: &str) -> windows::core::Result<()> {
    let file = wide(target);
    let verb = wide("open");
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let h = ShellExecuteW(HWND::default(), PCWSTR(verb.as_ptr()), PCWSTR(file.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        if h.0 as isize > 32 {
            Ok(())
        } else {
            Err(windows::core::Error::from_win32())
        }
    }
}

fn registered(name: &str) -> u32 {
    let w = wide(name);
    unsafe { RegisterWindowMessageW(PCWSTR(w.as_ptr())) }
}

fn find(class: &str) -> HWND {
    let w = wide(class);
    unsafe { FindWindowW(PCWSTR(w.as_ptr()), PCWSTR::null()) }.unwrap_or_default()
}

/// Tell the top bar to hide (true) / show (false) its island pill. No-op if the bar is not running.
pub fn bar_island(hidden: bool) {
    let bar = find(BAR_CLASS);
    if bar.is_invalid() {
        return;
    }
    let msg = registered(MSG_ISLAND);
    if msg != 0 {
        unsafe {
            let _ = PostMessageW(bar, msg, WPARAM(hidden as usize), LPARAM(0));
        }
    }
}

/// Screen rect (physical pixels: left, top, right, bottom) of the top bar's island pill window, if the bar runs
/// and the pill is visible. D6: Start draws its own pill exactly over it.
pub fn bar_island_rect() -> Option<(i32, i32, i32, i32)> {
    let h = find(BAR_ISLAND_CLASS);
    if h.is_invalid() || !unsafe { IsWindowVisible(h) }.as_bool() {
        return None;
    }
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.ok()?;
    (r.right > r.left && r.bottom > r.top).then_some((r.left, r.top, r.right, r.bottom))
}

pub fn user_display_name() -> String {
    super::util::com_init();
    let winrt = (|| -> windows::core::Result<String> {
        use windows::System::{KnownUserProperties, User};
        let users = User::FindAllAsync()?.get()?;
        let user = users.GetAt(0)?;
        let get = |k: windows::core::HSTRING| -> String {
            user.GetPropertyAsync(&k)
                .and_then(|op| op.get())
                .and_then(|v| v.cast::<windows::Foundation::IReference<windows::core::HSTRING>>())
                .and_then(|r| r.Value())
                .map(|h| h.to_string_lossy().trim().to_string())
                .unwrap_or_default()
        };
        let mut name = get(KnownUserProperties::DisplayName()?);
        if name.is_empty() {
            name = format!("{} {}", get(KnownUserProperties::FirstName()?), get(KnownUserProperties::LastName()?)).trim().to_string();
        }
        Ok(name)
    })();
    match winrt {
        Ok(n) if !n.is_empty() => n,
        _ => std::env::var("USERNAME").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "User".into()),
    }
}

/// The account picture as BGRA, or None (UI shows an initial).
pub fn user_picture(px: u32) -> Option<super::apps::Bitmap> {
    super::util::com_init();
    let bytes = (|| -> windows::core::Result<Vec<u8>> {
        use windows::Storage::Streams::DataReader;
        use windows::System::{User, UserPictureSize};
        let users = User::FindAllAsync()?.get()?;
        let user = users.GetAt(0)?;
        let size = if px > 208 { UserPictureSize::Size424x424 } else { UserPictureSize::Size208x208 };
        let r = user.GetPictureAsync(size)?.get()?;
        let stream = r.OpenReadAsync()?.get()?;
        let n = stream.Size()? as u32;
        if n == 0 || n > 16 * 1024 * 1024 {
            return Ok(Vec::new());
        }
        let reader = DataReader::CreateDataReader(&stream)?;
        reader.LoadAsync(n)?.get()?;
        let mut buf = vec![0u8; n as usize];
        reader.ReadBytes(&mut buf)?;
        Ok(buf)
    })()
    .ok()?;
    super::util::decode_image(&bytes, px)
}

/// Ask the running instance to open Start (`main` = its window; null = find it by class).
pub fn post_self_open(main: HWND) {
    let target = if main.is_invalid() { find(MAIN_CLASS) } else { main };
    if target.is_invalid() {
        return;
    }
    let msg = registered(MSG_TOGGLE);
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let _ = PostMessageW(target, msg, WPARAM(1), LPARAM(0));
    }
}
