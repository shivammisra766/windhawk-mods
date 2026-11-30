//! Small menus (app menu, account, power): drawn 2D above the bloom.
use super::gfx::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd { Open, Admin, Location, Pin, Unpin, Lock, SignOut, AccountSettings, Sleep, Restart, ShutDown }

#[derive(Clone, Debug)]
pub struct Item { pub cmd: Cmd, pub icon: char, pub label: &'static str, pub kbd: &'static str, pub sep_before: bool }

pub struct Menu {
    pub items: Vec<Item>,
    pub x: f32,
    pub y: f32,
    pub sel: usize,
    pub hover: Option<usize>,
    /// The app the menu is about (app menus).
    pub app: Option<usize>,
    /// Width (W, or wider when Windows text scaling makes a label + shortcut longer).
    pub w: f32,
}

pub const PAD: f32 = 20.0; // room for the shadow around the menu surface
pub const W: f32 = 284.0;
const ITEM_H: f32 = 34.0;

impl Menu {
    pub fn app(app: usize, pinned: bool, packaged: bool) -> Vec<Item> {
        let mut v = vec![Item { cmd: Cmd::Open, icon: '\u{ECAA}', label: "Open", kbd: "Enter", sep_before: false }];
        if !packaged {
            v.push(Item { cmd: Cmd::Admin, icon: '\u{EA18}', label: "Run as administrator", kbd: "Ctrl+Shift+Enter", sep_before: false });
            v.push(Item { cmd: Cmd::Location, icon: '\u{E8B7}', label: "Open file location", kbd: "", sep_before: false });
        }
        let _ = app;
        v.push(if pinned {
            Item { cmd: Cmd::Unpin, icon: '\u{E77A}', label: "Unpin from Start", kbd: "", sep_before: true }
        } else {
            Item { cmd: Cmd::Pin, icon: '\u{E718}', label: "Pin to Start", kbd: "", sep_before: true }
        });
        v
    }
    pub fn account() -> Vec<Item> {
        vec![
            Item { cmd: Cmd::Lock, icon: '\u{E72E}', label: "Lock", kbd: "Win+L", sep_before: false },
            Item { cmd: Cmd::SignOut, icon: '\u{F3B1}', label: "Sign out", kbd: "", sep_before: false },
            Item { cmd: Cmd::AccountSettings, icon: '\u{E713}', label: "Account settings", kbd: "", sep_before: false },
        ]
    }
    pub fn power() -> Vec<Item> {
        vec![
            Item { cmd: Cmd::Sleep, icon: '\u{E708}', label: "Sleep", kbd: "", sep_before: false },
            Item { cmd: Cmd::Restart, icon: '\u{E777}', label: "Restart", kbd: "", sep_before: false },
            Item { cmd: Cmd::ShutDown, icon: '\u{E7E8}', label: "Shut down", kbd: "", sep_before: false },
        ]
    }
    pub fn height(&self) -> f32 {
        10.0 + self.items.len() as f32 * ITEM_H + self.items.iter().filter(|i| i.sep_before).count() as f32 * 9.0
    }
    /// Item rectangles in menu-local coordinates (without PAD).
    pub fn rows(&self) -> Vec<(f32, f32)> {
        let mut y = 5.0;
        self.items
            .iter()
            .map(|it| {
                if it.sep_before { y += 9.0; }
                let r = (y, ITEM_H);
                y += ITEM_H;
                r
            })
            .collect()
    }
    pub fn item_at(&self, lx: f32, ly: f32) -> Option<usize> {
        if lx < 5.0 || lx > self.w - 5.0 { return None; }
        self.rows().iter().position(|(y, h)| ly >= *y && ly < y + h)
    }
    /// The width the items need (label + gap + shortcut), at least W.
    pub fn width(&self, p: &Painter) -> f32 {
        let need = self.items.iter().map(|it| {
            let k = if it.kbd.is_empty() { 0.0 } else { p.measure(&Text::new(it.kbd, 11.5, Rgba::hex(0))) + 16.0 };
            5.0 + 10.0 + 16.0 + 10.0 + p.measure(&Text::new(it.label, 13.0, Rgba::hex(0))) + k + 10.0 + 5.0
        });
        need.fold(W, f32::max).ceil()
    }
    pub fn draw(&self, p: &Painter, keyboard: bool) {
        let mw = self.w;
        let h = self.height();
        p.shadow(PAD, PAD, mw, h, 10.0, 0.0, 12.0, 32.0, 0.0, Rgba::rgba(0, 0, 0, 0.45));
        p.fill(PAD, PAD, mw, h, 10.0, Rgba::hex(0x26283a));
        for (i, ((y, ih), it)) in self.rows().iter().zip(&self.items).enumerate() {
            if it.sep_before {
                p.fill(PAD + 6.0, PAD + y - 5.0, mw - 12.0, 1.0, 0.0, Rgba::rgba(255, 255, 255, 0.08));
            }
            let on = self.hover == Some(i) || (keyboard && self.sel == i);
            if on {
                p.fill(PAD + 5.0, PAD + y, mw - 10.0, *ih, 6.0, Rgba::rgba(255, 255, 255, 0.08));
            }
            if keyboard && self.sel == i {
                p.ring(PAD + 5.0, PAD + y, mw - 10.0, *ih, 6.0, 1.5, Rgba::hex(0xc9d3ff));
            }
            p.icon(it.icon, PAD + 5.0 + 10.0 + 8.0, PAD + y + ih / 2.0, 15.0, Rgba::hex(0xe6e9fb));
            p.text_mid(&Text::new(it.label, 13.0, Rgba::hex(0xeef0f8)), PAD + 5.0 + 10.0 + 16.0 + 10.0, PAD + y + ih / 2.0, mw - 61.0);
            if !it.kbd.is_empty() {
                p.text_mid(&Text::new(it.kbd, 11.5, Rgba::hex(0x9aa2c4)).right(), PAD + 5.0, PAD + y + ih / 2.0, mw - 10.0 - 10.0);
            }
        }
    }
}
