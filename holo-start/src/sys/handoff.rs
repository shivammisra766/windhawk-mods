//! Typing hand-off: Start is closed by the UI first, then this opens PowerToys Command Palette (x-cmdpal:)
//! and re-types `text` once Command Palette is the foreground window (timeout ~1.5 s). Runs on its own thread.
//! On timeout (Command Palette not installed / did not come to the front) nothing is typed anywhere.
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

pub fn to_command_palette(text: String) {
    let units = typed_units(&text);
    let _ = std::thread::Builder::new().name("holo-cmdpal-handoff".into()).spawn(move || {
        let start = Instant::now();
        if super::life::shell_open("x-cmdpal:").is_err() {
            return;
        }
        if units.is_empty() {
            return;
        }
        // Wait for Command Palette to be the foreground window.
        let mut seen: Option<Instant> = None;
        while start.elapsed() < TIMEOUT {
            if foreground_is_cmdpal() {
                let t = *seen.get_or_insert_with(Instant::now);
                if t.elapsed() >= SETTLE && !modifiers_down() {
                    if foreground_is_cmdpal() {
                        let inputs = unicode_inputs(&units);
                        unsafe {
                            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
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
    });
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
