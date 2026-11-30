//! Mirror mode glue over sys::mirror (WebView2 child HWND, R2-3) and the panel handshake
//! (sys::phone::PhoneHub::request_panel). The WebView exists only while Mirror is shown on an open floating phone.
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};

pub type Host = crate::sys::mirror::Mirror;

/// What the mirror screen shows under (or instead of) the WebView.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum MState {
    #[default]
    Off,
    Connecting,
    Live,
    Failed(String),
}
impl MState {
    /// (label, dot colour) for the status pill of the placeholder screen.
    pub fn label(&self, qa_preview: bool) -> (String, u32) {
        match self {
            MState::Off if qa_preview => ("Mirror preview, sample screen".into(), 0x8d93ad),
            MState::Off | MState::Connecting => ("Connecting to the phone".into(), 0xffb547),
            MState::Live => ("Live".into(), 0xff5a6a),
            MState::Failed(m) => (format!("{m}. Click to retry"), 0x8d93ad),
        }
    }
}

/// Clip the child window to the screen's rounded corners (physical px).
pub fn round(h: HWND, w: i32, hgt: i32, r: i32) {
    unsafe {
        let rgn = CreateRoundRectRgn(0, 0, w + 1, hgt + 1, 2 * r, 2 * r);
        let _ = SetWindowRgn(h, rgn, true);
    }
}
