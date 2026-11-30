//! Mirror mode glue over sys::mirror (WebView2 child HWND, R2-3) and the panel handshake
//! (sys::phone::PhoneHub::request_panel). The WebView exists only while Mirror is shown on an open floating phone.
//!
//! Round 3: the agent page runs "bare" (`&bare=1`: the phone's screen only, never its hub or its own chrome) and
//! reports the stream through the WebView2 message channel (`{t:"mirror_state", s, text}`). The WebView is revealed
//! ONLY while that report says frames are on screen (`Live`); every other state is drawn natively (START-UI-DESIGN
//! 7.3), never fake phone content.
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, CreateRoundRectRgn, SetWindowRgn};

pub type Host = crate::sys::mirror::Mirror;

/// What the mirror screen shows. Only `Live` shows the page; the rest is our own state screen.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum MState {
    #[default]
    Off,
    /// asking PCTracker / the phone, ICE, first frames (the text says which step)
    Connecting(String),
    /// the phone's frames are on screen: the WebView is revealed
    Live,
    /// the phone is locked or its screen is off
    Locked,
    /// the phone is not connected to this PC
    Offline(String),
    /// anything that needs a retry (lost connection, refused, agent too old, WebView2 failed)
    Failed(String),
}

/// The native state screen: glyph (Segoe Fluent), title, subtitle, offers a retry, shows the spinner.
pub struct Screen { pub glyph: char, pub title: String, pub sub: String, pub retry: bool, pub spin: bool }

impl MState {
    pub fn live(&self) -> bool { *self == MState::Live }
    /// A click on the screen starts over (new WebView, new ticket).
    pub fn retry(&self) -> bool { matches!(self, MState::Failed(_) | MState::Offline(_)) }
    pub fn screen(&self, phone: &str) -> Screen {
        let phone = if phone.trim().is_empty() { "the phone" } else { phone };
        match self {
            MState::Off | MState::Connecting(_) => Screen {
                glyph: '\0',
                title: format!("Connecting to {phone}"),
                sub: match self { MState::Connecting(s) if !s.is_empty() => s.clone(), _ => "Asking PCTracker".into() },
                retry: false,
                spin: true,
            },
            MState::Live => Screen { glyph: '\0', title: String::new(), sub: String::new(), retry: false, spin: false },
            MState::Locked => Screen {
                glyph: '\u{E72E}',
                title: "Unlock your phone".into(),
                sub: "The screen shows here as soon as it is unlocked".into(),
                retry: false,
                spin: false,
            },
            MState::Offline(s) => Screen {
                glyph: '\u{E8EA}',
                title: "Phone not connected".into(),
                sub: if s.is_empty() { format!("Open PCTracker on {phone}, then try again") } else { s.clone() },
                retry: true,
                spin: false,
            },
            MState::Failed(s) => Screen {
                glyph: '\u{E7BA}',
                title: "Mirror stopped".into(),
                sub: if s.is_empty() { "Something went wrong".into() } else { s.clone() },
                retry: true,
                spin: false,
            },
        }
    }
    /// A `{t:"mirror_state", s, text[, w, h]}` report of the bare page -> the state (None for anything else).
    #[cfg(test)]
    pub fn from_page(json: &str) -> Option<MState> { Self::from_page_size(json).map(|(s, _)| s) }
    /// The same, plus the stream's size in px when the page reports it (live).
    pub fn from_page_size(json: &str) -> Option<(MState, Option<(u32, u32)>)> {
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        if v.get("t")?.as_str()? != "mirror_state" {
            return None;
        }
        let text: String = v.get("text").and_then(|t| t.as_str()).unwrap_or("").chars().take(200).collect();
        let text = text.trim_end_matches(['.', ' ']).to_string();
        let dim = |k: &str| v.get(k).and_then(|x| x.as_u64()).filter(|&x| x > 0 && x < 20000).map(|x| x as u32);
        let size = dim("w").zip(dim("h"));
        Some((match v.get("s")?.as_str()? {
            "connecting" => MState::Connecting(text),
            "live" => MState::Live,
            "locked" => MState::Locked,
            "offline" => MState::Offline(text),
            "stopped" => MState::Failed(if text.is_empty() { "The mirror was stopped".into() } else { text }),
            _ => MState::Failed(text),
        }, size))
    }
}

/// Clip the child window to the screen's rounded corners (physical px), or hide it completely (empty region: the page
/// keeps running and decoding, nothing of it is visible and clicks reach the phone window underneath).
pub fn round(h: HWND, w: i32, hgt: i32, r: i32, show: bool) {
    unsafe {
        let rgn = if show { CreateRoundRectRgn(0, 0, w + 1, hgt + 1, 2 * r, 2 * r) } else { CreateRectRgn(0, 0, 0, 0) };
        let _ = SetWindowRgn(h, rgn, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_reports() {
        assert_eq!(MState::from_page(r#"{"t":"mirror_state","s":"live","text":""}"#), Some(MState::Live));
        assert_eq!(MState::from_page(r#"{"t":"mirror_state","s":"locked","text":"Unlock your phone"}"#), Some(MState::Locked));
        assert_eq!(MState::from_page(r#"{"t":"mirror_state","s":"offline","text":"The phone is not reachable right now"}"#), Some(MState::Offline("The phone is not reachable right now".into())));
        assert_eq!(MState::from_page(r#"{"t":"mirror_state","s":"failed","text":"The connection to the phone was lost."}"#), Some(MState::Failed("The connection to the phone was lost".into())));
        assert_eq!(MState::from_page(r#"{"t":"mirror_state","s":"stopped"}"#), Some(MState::Failed("The mirror was stopped".into())));
        assert_eq!(MState::from_page(r#"{"t":"mirror_state","s":"weird"}"#), Some(MState::Failed(String::new())));
        assert_eq!(MState::from_page(r#"{"t":"other","s":"live"}"#), None);
        assert_eq!(MState::from_page("not json"), None);
        assert_eq!(MState::from_page_size(r#"{"t":"mirror_state","s":"live","text":"","w":720,"h":1600}"#), Some((MState::Live, Some((720, 1600)))));
        assert_eq!(MState::from_page_size(r#"{"t":"mirror_state","s":"live","w":0,"h":1600}"#), Some((MState::Live, None)));
        assert!((super::super::screen_ratio(720, 1600) - 2.222).abs() < 0.01);
        assert!((super::super::screen_ratio(1600, 720) - 2.222).abs() < 0.01);
        assert_eq!(super::super::screen_ratio(100, 1000), 2.35);
        assert!(MState::Failed("x".into()).retry() && MState::Offline(String::new()).retry() && !MState::Live.retry());
        assert!(MState::Connecting(String::new()).screen("Nothing A015").title.contains("Nothing A015"));
    }
}
