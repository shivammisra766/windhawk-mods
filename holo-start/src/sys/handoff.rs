//! Typing hand-off: Start is closed by the UI first, then this opens PowerToys Command Palette (x-cmdpal:)
//! and re-types `text` once Command Palette is the foreground window (timeout ~1.5 s). Runs on its own thread.
//! On timeout (Command Palette not installed / did not come to the front) nothing is typed anywhere.
//! Characters arriving while it starts go to `extend` (same hand-off: typed once, in order; REQUESTS.md R1).
use std::time::{Duration, Instant};

use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Command Palette's process (PowerToys).
pub const CMDPAL_EXE: &str = "Microsoft.CmdPal.UI.exe";
pub const TIMEOUT: Duration = Duration::from_millis(1500);
/// After Command Palette is foreground, give its search box this long to take focus.
pub const SETTLE: Duration = Duration::from_millis(80);
/// Tag for our injected characters (so sys::hook would ignore them too).
const TAG: usize = super::hook::MASK_TAG;

/// After the first characters were typed, `extend` keeps feeding the same hand-off for this long (characters that
/// still reached Start's window are typed right after, in order).
pub const TAIL: Duration = Duration::from_millis(500);
/// Most characters one hand-off types.
const MAX_UNITS: usize = 256;

/// The one running hand-off (REQUESTS.md R1): every character goes through this buffer, so they are typed by one
/// thread, once, in the order they were given.
struct Pending {
    id: u64,
    buf: Vec<u16>,
    total: usize,
}

static PENDING: std::sync::Mutex<Option<Pending>> = std::sync::Mutex::new(None);
static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn pending_lock() -> std::sync::MutexGuard<'static, Option<Pending>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Start a hand-off with `text` (may be empty). A hand-off already running is abandoned (its untyped characters
/// are dropped). Characters typed afterwards while Start still has the keyboard go to `extend`.
pub fn to_command_palette(text: String) {
    let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let units = typed_units(&text);
    *pending_lock() = Some(Pending { id, total: units.len(), buf: units });
    let spawned = std::thread::Builder::new().name("holo-cmdpal-handoff".into()).spawn(move || {
        run(id);
        let mut g = pending_lock();
        if g.as_ref().is_some_and(|p| p.id == id) {
            *g = None;
        }
    });
    if spawned.is_err() {
        *pending_lock() = None;
    }
}

/// Append `text` to the running hand-off (before it typed, or within TAIL after it typed, while Command Palette is
/// still in front). Returns false if no hand-off is running (then nothing is queued: the caller decides).
/// Characters are typed exactly once, after everything given earlier.
pub fn extend(text: &str) -> bool {
    let units = typed_units(text);
    let mut g = pending_lock();
    let Some(p) = g.as_mut() else { return false };
    let room = MAX_UNITS.saturating_sub(p.total);
    let n = units.len().min(room);
    // never split a surrogate pair at the cap
    let n = if n > 0 && n < units.len() && (0xD800..0xDC00).contains(&units[n - 1]) { n - 1 } else { n };
    p.buf.extend_from_slice(&units[..n]);
    p.total += n;
    true
}

/// True while a hand-off is running (waiting for Command Palette or in its TAIL).
pub fn pending() -> bool {
    pending_lock().is_some()
}

/// Take what is buffered for hand-off `id`; None if it was replaced by a newer one.
fn drain(id: u64) -> Option<Vec<u16>> {
    let mut g = pending_lock();
    let p = g.as_mut().filter(|p| p.id == id)?;
    Some(std::mem::take(&mut p.buf))
}

fn send(units: &[u16]) {
    if units.is_empty() {
        return;
    }
    let inputs = unicode_inputs(units);
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn run(id: u64) {
    let start = Instant::now();
    if super::life::shell_open("x-cmdpal:").is_err() {
        return;
    }
    // Wait for Command Palette to be the foreground window.
    let mut seen: Option<Instant> = None;
    while start.elapsed() < TIMEOUT {
        if foreground_is_cmdpal() {
            let t = *seen.get_or_insert_with(Instant::now);
            if t.elapsed() >= SETTLE && !modifiers_down() {
                if !foreground_is_cmdpal() {
                    return;
                }
                let Some(first) = drain(id) else { return };
                send(&first);
                // Tail: characters that still reached Start (the UI passes them to extend) follow in order.
                let typed_at = Instant::now();
                while typed_at.elapsed() < TAIL {
                    std::thread::sleep(Duration::from_millis(15));
                    let more = {
                        let mut g = pending_lock();
                        match g.as_mut().filter(|p| p.id == id) {
                            Some(p) if !p.buf.is_empty() => std::mem::take(&mut p.buf),
                            Some(_) => continue,
                            None => return,
                        }
                    };
                    if foreground_is_cmdpal() {
                        send(&more);
                    } else {
                        return; // the user moved on: never type into another window
                    }
                }
                return;
            }
        } else {
            seen = None;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    // Timeout: do nothing (never type into whatever else is in front).
}

/// The UTF-16 units that will be typed: control characters (Enter, Tab, Esc, ...) are dropped.
pub fn typed_units(text: &str) -> Vec<u16> {
    text.chars().filter(|c| !c.is_control()).take(256).collect::<String>().encode_utf16().collect()
}

/// KEYEVENTF_UNICODE down/up pairs, one per UTF-16 unit (surrogate pairs are sent as two units, as Windows expects).
pub fn unicode_inputs(units: &[u16]) -> Vec<INPUT> {
    let mut v = Vec::with_capacity(units.len() * 2);
    for &u in units {
        for up in [false, true] {
            let flags = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
            v.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: u, dwFlags: flags, time: 0, dwExtraInfo: TAG } },
            });
        }
    }
    v
}

/// True if `path`'s file name is Command Palette's exe (case-insensitive).
pub fn is_cmdpal_path(path: &str) -> bool {
    path.rsplit(['\\', '/']).next().is_some_and(|n| n.eq_ignore_ascii_case(CMDPAL_EXE))
}

fn foreground_is_cmdpal() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return false;
        }
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        ok && is_cmdpal_path(&String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Ctrl, Alt or Win still held (typing now could fire shortcuts): wait until released.
fn modifiers_down() -> bool {
    [0x11i32, 0x12, 0x5B, 0x5C].iter().any(|&vk| unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000 != 0)
}
