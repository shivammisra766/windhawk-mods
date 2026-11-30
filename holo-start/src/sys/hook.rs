//! Win key takeover (low-level keyboard hook on its own thread).
//! Win pressed and released alone -> PostMessage(main, WM_HOLO_TOGGLE). Win+anything keeps working.
//! Explorer must not see a "Win alone" press (it would try to open the blocked Windows Start): mask it.
//!
//! How: every real Win key-down is passed on untouched, and right after it the hook thread injects a dummy key
//! (VK 0xE8, unassigned) down+up, tagged with MASK_TAG in dwExtraInfo. Explorer then sees "Win + some key" and never
//! opens Start on the Win key-up (the AutoHotkey "menu mask key" technique). Win+combos are not touched at all.
//! The hook callback does no I/O and never blocks: it feeds a tiny state machine (WinTap), and at most posts two
//! messages (PostMessage / PostThreadMessage). The injection itself happens in the hook thread's message loop.
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HC_ACTION, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
    WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

/// Posted to the main window when Win is tapped alone. Value is part of the contract.
pub const WM_HOLO_TOGGLE: u32 = 0x8000 + 0x51; // WM_APP + 0x51

/// dwExtraInfo of our own injected keys ("HOLO" + 1), so the hook ignores them.
pub const MASK_TAG: usize = 0x484F_4C4F_0001;
/// The dummy mask key (unassigned VK).
pub const MASK_VK: u16 = 0xE8;
const VK_LWIN: u32 = 0x5B;
const VK_RWIN: u32 = 0x5C;
/// Hook thread message: "inject the mask key now".
const WM_HOLO_MASK: u32 = 0x8000 + 0x52;

/// One keyboard event as the state machine sees it.
#[derive(Clone, Copy, Debug)]
pub struct KeyEvent {
    pub vk: u32,
    pub down: bool,
    /// Injected by us (dwExtraInfo == MASK_TAG): ignored entirely.
    pub ours: bool,
    /// Ctrl, Shift or Alt was already held when this event happened (only looked at for the Win key-down).
    pub mods_held: bool,
}

/// What the hook does with an event. The event itself is always passed on (we never swallow keys).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Pass it on, nothing else.
    Pass,
    /// Pass the Win key-down on, then inject the mask key.
    PassAndMask,
    /// Pass the Win key-up on and toggle Start (Win was tapped alone).
    Toggle,
}

/// Pure state machine for "Win tapped alone" (tested with synthetic events; see tests/hook_logic.rs).
#[derive(Clone, Debug, Default)]
pub struct WinTap {
    /// The Win key currently held (first one pressed), if any.
    win: Option<u32>,
    /// No other key went down since the Win key-down, and no modifier was held at the Win key-down.
    lone: bool,
}

impl WinTap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, e: KeyEvent) -> Decision {
        if e.ours {
            return Decision::Pass;
        }
        let is_win = e.vk == VK_LWIN || e.vk == VK_RWIN;
        match (is_win, e.down) {
            (true, true) => match self.win {
                None => {
                    self.win = Some(e.vk);
                    self.lone = !e.mods_held;
                    Decision::PassAndMask
                }
                Some(v) if v == e.vk => Decision::Pass, // auto-repeat: already masked
                Some(_) => {
                    self.lone = false; // both Win keys
                    Decision::Pass
                }
            },
            (true, false) => {
                if self.win == Some(e.vk) {
                    self.win = None;
                    let lone = std::mem::replace(&mut self.lone, false);
                    if lone { Decision::Toggle } else { Decision::Pass }
                } else {
                    Decision::Pass
                }
            }
            (false, true) => {
                if self.win.is_some() {
                    self.lone = false;
                }
                Decision::Pass
            }
            (false, false) => Decision::Pass,
        }
    }

    pub fn win_held(&self) -> bool {
        self.win.is_some()
    }
}

static MAIN: AtomicIsize = AtomicIsize::new(0);
static THREAD: AtomicU32 = AtomicU32::new(0);
thread_local!(static TAP: RefCell<WinTap> = RefCell::new(WinTap::new()));

/// Install the hook. `main` receives WM_HOLO_TOGGLE. Returns false if the hook could not be installed
/// (or the app is in crash-loop safe mode, D11: then the Win key is left to Windows).
pub fn install(main: HWND) -> bool {
    if super::life::safe_mode() {
        return false;
    }
    MAIN.store(main.0 as isize, Ordering::SeqCst);
    if THREAD.load(Ordering::SeqCst) != 0 {
        return true;
    }
    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    let spawned = std::thread::Builder::new().name("holo-win-hook".into()).spawn(move || unsafe {
        let hmod = GetModuleHandleW(None).unwrap_or_default();
        let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), hmod, 0) {
            Ok(h) => h,
            Err(_) => {
                let _ = tx.send(false);
                return;
            }
        };
        THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
        let _ = tx.send(true);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            if msg.hwnd.is_invalid() && msg.message == WM_HOLO_MASK {
                inject_mask();
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = UnhookWindowsHookEx(hook);
        THREAD.store(0, Ordering::SeqCst);
    });
    if spawned.is_err() {
        return false;
    }
    rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap_or(false)
}

pub fn uninstall() {
    let tid = THREAD.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

/// The two inputs injected after a Win key-down.
pub fn mask_inputs() -> [INPUT; 2] {
    let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(MASK_VK), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: MASK_TAG },
        },
    };
    [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)]
}

fn inject_mask() {
    let inputs = mask_inputs();
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && lparam.0 != 0 {
        let k = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let msg = wparam.0 as u32;
        let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
        if down || up {
            let is_win = k.vkCode == VK_LWIN || k.vkCode == VK_RWIN;
            let mods_held = down && is_win && {
                // GetAsyncKeyState is an in-memory read (no I/O); VK_CONTROL/VK_SHIFT/VK_MENU.
                [0x11i32, 0x10, 0x12].iter().any(|&vk| (GetAsyncKeyState(vk) as u16 & 0x8000) != 0)
            };
            let e = KeyEvent { vk: k.vkCode, down, ours: k.dwExtraInfo == MASK_TAG, mods_held };
            let d = TAP.with(|t| t.try_borrow_mut().map(|mut t| t.feed(e)).unwrap_or(Decision::Pass));
            match d {
                Decision::Pass => {}
                Decision::PassAndMask => {
                    let _ = PostThreadMessageW(GetCurrentThreadId(), WM_HOLO_MASK, WPARAM(0), LPARAM(0));
                }
                Decision::Toggle => {
                    let main = MAIN.load(Ordering::SeqCst);
                    if main != 0 {
                        let _ = PostMessageW(HWND(main as _), WM_HOLO_TOGGLE, WPARAM(0), LPARAM(0));
                    }
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}
