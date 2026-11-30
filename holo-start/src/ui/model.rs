//! UI state: apps, pins, phone, and the ids of everything you can point at or focus.
use std::collections::HashMap;

use crate::sys::apps::{AppEntry, Bitmap};
use crate::sys::phone::{CallState, Link, Notif, PhoneApp, PhoneState};

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// An app tile in the drum: (row index, cell index).
    Tile(usize, usize),
    RailAll,
    Rail(char),
    Me,
    Place(usize), // index into PLACES
    Power,
    Phone(Ph),
    MenuItem(usize),
    /// The bloom surface itself (eats the click, nothing happens).
    Shape,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ph {
    Dnd,
    Ring,
    Mirror,
    TabAlerts,
    TabApps,
    Clear,
    Dismiss(String),
    Reply(String),
    Open(String),
    Send(String),
    ReplyBox(String),
    Answer,
    Reject,
    End,
    App(String),
    Stack, // the notification list (wheel target)
    Face,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab { Alerts, Apps }

pub const PLACES: [(char, &str, crate::sys::life::Place); 4] = [
    ('\u{E713}', "Settings", crate::sys::life::Place::Settings),
    ('\u{EC50}', "File Explorer", crate::sys::life::Place::FileExplorer),
    ('\u{E896}', "Downloads", crate::sys::life::Place::Downloads),
    ('\u{E8A5}', "Documents", crate::sys::life::Place::Documents),
];

pub struct Model {
    pub apps: Vec<AppEntry>,
    pub pinned: Vec<String>,
    pub phone: PhoneState,
    pub phone_apps: Vec<PhoneApp>,
    pub sample: bool,
    pub tab: Tab,
    pub ringing: bool, // "Ring phone" toggled on (local: the contract has no echo for it)
    pub replying: Option<String>,
    pub reply_text: String,
    pub sent: HashMap<String, String>,
    pub stack_scroll: f32,
    pub user: String,
    pub user_pic: Option<Bitmap>,
    pub now_ms: i64,
    pub clock: String,
    pub date: String,
}

pub fn letter_of(name: &str) -> char {
    match name.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase(),
        _ => '#',
    }
}

impl Model {
    pub fn by_id(&self, id: &str) -> Option<usize> { self.apps.iter().position(|a| a.id == id) }
    pub fn is_pinned(&self, i: usize) -> bool { self.pinned.iter().any(|p| *p == self.apps[i].id) }
    /// Letter groups in display order ('#' first).
    pub fn groups(&self) -> Vec<(char, Vec<usize>)> {
        let mut g: Vec<(char, Vec<usize>)> = Vec::new();
        let mut idx: Vec<usize> = (0..self.apps.len()).collect();
        idx.sort_by_key(|&i| (letter_of(&self.apps[i].name), self.apps[i].name.to_lowercase()));
        for i in idx {
            let l = letter_of(&self.apps[i].name);
            match g.last_mut() {
                Some((gl, v)) if *gl == l => v.push(i),
                _ => g.push((l, vec![i])),
            }
        }
        g
    }
    pub fn call_live(&self) -> bool { self.phone.call == CallState::Active }
    pub fn call_ringing(&self) -> bool { self.phone.call == CallState::Ringing }
    pub fn offline(&self) -> bool { self.phone.link == Link::Offline }
    pub fn link_word(&self) -> String {
        match self.phone.link {
            Link::Connected => "Connected".into(),
            Link::Reconnecting => "Reconnecting".into(),
            Link::Offline => match self.phone.last_seen_ms {
                Some(t) if self.now_ms > t => format!("Last seen {} ago", ago((self.now_ms - t) / 60000)),
                _ => "Offline".into(),
            },
        }
    }
    pub fn elapsed(&self) -> String {
        let s = match self.phone.call_started_ms { Some(t) if self.now_ms > t => (self.now_ms - t) / 1000, _ => 0 };
        format!("{}:{:02}", s / 60, s % 60)
    }
    pub fn notif(&self, key: &str) -> Option<&Notif> { self.phone.notifs.iter().find(|n| n.key == key) }
}

pub fn ago(min: i64) -> String {
    if min < 1 { "now".into() } else if min < 60 { format!("{min} min") } else { format!("{} h", (min as f32 / 60.0).round() as i64) }
}

/// The prototype's sample phone (shown only when no phone hub data is available in QA, labelled "Sample phone data").
pub fn sample_phone(now: i64) -> (PhoneState, Vec<PhoneApp>) {
    let n = |k: &str, app: &str, title: &str, text: &str, min: i64, reply: bool| Notif {
        key: k.into(), app: app.into(), title: title.into(), text: text.into(), ts_ms: now - min * 60000, can_reply: reply,
    };
    let st = PhoneState {
        name: "Pixel 8".into(),
        link: Link::Connected,
        battery: Some(64),
        charging: true,
        dnd: false,
        call: CallState::Idle,
        caller: String::new(),
        call_started_ms: None,
        notifs: vec![
            n("1", "WhatsApp", "Amma", "Did you eat? Call me when you are free", 2, true),
            n("2", "Telegram", "Rahul", "pushing the build tonight? the mesh branch still has the hotspot thing", 11, true),
            n("3", "Messages", "AX-HDFCBK", "Rs 1,240.00 debited from a/c XX4521 on 30-11 to SWIGGY. Not you? Call 1800-202-6161", 26, false),
            n("4", "Gmail", "GitHub", "[pctracker] All checks passed on features/mesh", 48, false),
            n("5", "Calendar", "Standup", "10:30 to 10:45, Google Meet", 124, false),
        ],
        last_seen_ms: Some(now - 12 * 60000),
    };
    let apps = ["WhatsApp", "Instagram", "Spotify", "Maps", "Camera", "GPay", "Swiggy", "YouTube", "Gmail", "Telegram", "Photos", "Uber"]
        .iter()
        .map(|l| PhoneApp { pkg: format!("sample.{}", l.to_lowercase()), label: l.to_string(), icon_png: None })
        .collect();
    (st, apps)
}

/// A stable accent for a phone app / notification monogram (known apps get their brand colour).
pub fn app_color(name: &str) -> u32 {
    match name.to_lowercase().as_str() {
        "whatsapp" => 0x1fa855, "telegram" => 0x2a9ad8, "messages" => 0x4f7cf0, "gmail" => 0xd94a3d, "calendar" => 0x7d5bd6,
        "instagram" => 0xc13584, "spotify" => 0x1db954, "maps" => 0x34a853, "camera" => 0x5f6368, "gpay" => 0x4285f4,
        "swiggy" => 0xfc8019, "youtube" => 0xe62117, "photos" => 0xf4b400, "uber" => 0x222222,
        n => {
            let h = n.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
            [0x4f7cf0, 0x7d5bd6, 0x2a9ad8, 0x1fa855, 0xc13584, 0xfc8019, 0x5f6bd6][(h % 7) as usize]
        }
    }
}
