//! Polish (R2-6c): what the accessibility layer says about Start's and the floating phone's controls: element lists
//! (key, name, role, bounds) for the UIA provider (a11y.rs) and the tooltip text of icon-only controls.
use super::a11y::{BUTTON, EDIT, LIST_ITEM, MENU_ITEM, TAB_ITEM};
use super::float::{Float, Mode, FT};
use super::model::*;
use super::scene::{Scene, SIDE};
use super::wings::CellKind;

/// One element in bloom (Start) or phone-local (float) coordinates: key, name, role, corner points, offscreen.
pub struct Item<T> {
    pub key: String,
    pub target: T,
    pub name: String,
    pub role: i32,
    pub pts: Vec<(f32, f32)>,
    pub offscreen: bool,
    pub help: String,
    pub value: Option<String>,
}

/// Name + control type of a phone control (shared by Start's phone face and the floating phone).
pub fn ph_label(m: &Model, p: &Ph) -> Option<(String, i32)> {
    let onoff = |b: bool| if b { "on" } else { "off" };
    let notif = |k: &str| m.notif(k).map(|n| (n.app.clone(), n.title.clone(), n.text.clone())).unwrap_or_default();
    Some(match p {
        Ph::Dnd => (format!("Do not disturb, {}", onoff(m.phone.dnd)), BUTTON),
        Ph::Ring => (format!("Ring phone, {}", onoff(m.ringing)), BUTTON),
        Ph::Mirror => ("Mirror the phone screen".into(), BUTTON),
        Ph::TabAlerts => (format!("Alerts, {} notifications", m.phone.notifs.len()), TAB_ITEM),
        Ph::TabApps => ("Phone apps".into(), TAB_ITEM),
        Ph::Clear => ("Clear all notifications".into(), BUTTON),
        Ph::Dismiss(k) => (format!("Dismiss {} notification", notif(k).0), BUTTON),
        Ph::Reply(k) => (format!("Reply to {}", notif(k).1), BUTTON),
        Ph::Open(k) => {
            let (a, t, x) = notif(k);
            (format!("{a}: {t}. {x}. Open on phone"), LIST_ITEM)
        }
        Ph::Send(_) => ("Send reply".into(), BUTTON),
        Ph::ReplyBox(_) => ("Reply".into(), EDIT),
        Ph::Answer => (format!("Answer call from {}", if m.phone.caller.is_empty() { "unknown caller" } else { &m.phone.caller }), BUTTON),
        Ph::Reject => ("Decline call".into(), BUTTON),
        Ph::End => ("End call".into(), BUTTON),
        Ph::CallDismiss => ("Dismiss: call status unknown".into(), BUTTON),
        Ph::App(pkg) => (m.phone_apps.iter().find(|a| a.pkg == *pkg).map(|a| a.label.clone()).unwrap_or_else(|| pkg.clone()), BUTTON),
        Ph::Stack | Ph::Face => return None,
    })
}

/// Tooltip of an icon-only phone control.
pub fn ph_tip(p: &Ph) -> Option<&'static str> {
    Some(match p {
        Ph::Dismiss(_) => "Dismiss",
        Ph::Answer => "Answer",
        Ph::Reject => "Decline",
        Ph::End => "End call",
        _ => return None,
    })
}

/// Tooltip of an icon-only control in Start.
pub fn tip(t: &Target) -> Option<String> {
    match t {
        Target::Place(i) => Some(PLACES[*i].1.to_string()),
        Target::Power => Some("Power".into()),
        Target::Phone(p) => ph_tip(p).map(str::to_string),
        _ => None,
    }
}

/// Tooltip of an icon-only control on the floating phone.
pub fn float_tip(t: &FT, f: &Float) -> Option<String> {
    Some(match t {
        FT::Top => if f.s.top { "Always on top: on" } else { "Always on top" }.into(),
        FT::Size => "Size".into(),
        FT::Back => "Put back in Start".into(),
        FT::Key(k) => key_name(k).into(),
        FT::Rotate => "Rotate".into(),
        FT::Shot => "Screenshot to clipboard".into(),
        FT::Ph(p) => ph_tip(p)?.into(),
        _ => return None,
    })
}

fn key_name(k: &str) -> &'static str {
    match k {
        "back" => "Back",
        "home" => "Home",
        "recents" => "Recent apps",
        "vol_down" => "Volume down",
        _ => "Volume up",
    }
}

pub fn key_of(m: &Model, sc: &Scene, t: &Target) -> String {
    match t {
        // a pinned app is in the drum twice (favourites + A-Z): keys must stay unique
        Target::Tile(r, _) => {
            let pin = sc.lay.rows.get(*r).map(|r| r.kind == super::wings::RowKind::Pin).unwrap_or(false);
            sc.app_of(t).map(|i| format!("{}:{}", if pin { "pin" } else { "tile" }, m.apps[i].id)).unwrap_or_default()
        }
        Target::RailAll => "rail:all".into(),
        Target::Rail(c) => format!("rail:{c}"),
        Target::Me => "me".into(),
        Target::Place(i) => format!("place:{i}"),
        Target::Power => "power".into(),
        Target::Phone(p) => format!("ph:{p:?}"),
        Target::MenuItem(i) => format!("menu:{i}"),
        Target::Shape => "shape".into(),
    }
}

fn rect_pts(l: f32, t: f32, r: f32, b: f32) -> Vec<(f32, f32)> { vec![(l, t), (r, t), (l, b), (r, b)] }

impl Scene {
    /// Every control of the open Start, in reading order (pinned + library tiles, phone, rail, console, menu).
    pub fn a11y_items(&self) -> Vec<Item<Target>> {
        let m = &self.m;
        let mut v = Vec::new();
        let mut push = |t: Target, name: String, role: i32, pts: Vec<(f32, f32)>, off: bool, help: String, value: Option<String>| {
            let key = key_of(m, self, &t);
            if !v.iter().any(|i: &Item<Target>| i.key == key) {
                v.push(Item { key, target: t, name, role, pts, offscreen: off, help, value });
            }
        };
        if let Some(mn) = &self.menu {
            for (i, (it, (y, h))) in mn.items.iter().zip(mn.rows()).enumerate() {
                let name = if it.kbd.is_empty() { it.label.to_string() } else { format!("{} ({})", it.label, it.kbd) };
                push(Target::MenuItem(i), name, MENU_ITEM, rect_pts(mn.x, mn.y + y, mn.x + mn.w, mn.y + y + h), false, String::new(), None);
            }
        }
        for (ri, row) in self.lay.rows.iter().enumerate() {
            let s = row.spec();
            for (ci, cell) in row.cells.iter().enumerate() {
                let CellKind::App(a) = cell.kind else { continue };
                let t = Target::Tile(ri, ci);
                let pinned = row.kind == super::wings::RowKind::Pin;
                let name = if pinned { format!("{} (pinned)", m.apps[a].name) } else { m.apps[a].name.clone() };
                let live = super::wings::row_live(row.pos, self.ty);
                let pts = match self.tile_m(ri, ci) {
                    Some(mx) if live => [(0.0, 0.0), (s.w, 0.0), (0.0, s.h), (s.w, s.h)].iter().map(|&(x, y)| {
                        let (px, py) = mx.project(x, y);
                        (px + SIDE, py)
                    }).collect(),
                    _ => Vec::new(),
                };
                let off = pts.is_empty();
                push(t, name, LIST_ITEM, pts, off, String::new(), None);
            }
        }
        let fm = self.face_m();
        for h in self.face_hits.iter() {
            let Some((name, role)) = ph_label(m, &h.t) else { continue };
            let pts = [(h.r.left, h.r.top), (h.r.right, h.r.top), (h.r.left, h.r.bottom), (h.r.right, h.r.bottom)].iter().map(|&(x, y)| {
                let (px, py) = fm.project(x, y);
                (px + SIDE, py)
            }).collect();
            let value = if let Ph::ReplyBox(_) = h.t { Some(m.reply_text.clone()) } else { None };
            push(Target::Phone(h.t.clone()), name, role, pts, false, ph_tip(&h.t).unwrap_or("").to_string(), value);
        }
        let top = self.lay.at_top(self.ty);
        let rail_all = if top { format!("All apps, {}", m.apps.len()) } else { "Back to the top".to_string() };
        if let Some((x, y)) = self.center_of(&Target::RailAll) {
            push(Target::RailAll, rail_all, BUTTON, rect_pts(x - 16.0, y - 20.0, x + 16.0, y + 20.0), false, String::new(), None);
        }
        for l in &self.lay.letters {
            if *l == '#' {
                continue;
            }
            if let Some((x, y)) = self.center_of(&Target::Rail(*l)) {
                push(Target::Rail(*l), format!("Jump to {l}"), BUTTON, rect_pts(x - 16.0, y - 9.0, x + 16.0, y + 9.0), false, String::new(), None);
            }
        }
        for (r, t) in &self.console_hits {
            let name = match t {
                Target::Me => format!("Account, {}", m.user),
                Target::Place(i) => PLACES[*i].1.to_string(),
                _ => "Power".to_string(),
            };
            let help = tip(t).unwrap_or_default();
            push(t.clone(), name, BUTTON, rect_pts(r.left + SIDE, r.top, r.right + SIDE, r.bottom), false, help, None);
        }
        v
    }
}

impl Float {
    /// Every control of the floating phone (phone-local coordinates).
    pub fn a11y_items(&self, m: &Model) -> Vec<Item<FT>> {
        let mut v: Vec<Item<FT>> = Vec::new();
        for (r, t) in &self.hits {
            let (name, role) = match t {
                FT::Grip | FT::Surface => continue,
                FT::Mode(Mode::Hub) => ("Hub".to_string(), TAB_ITEM),
                FT::Mode(Mode::Mirror) => ("Mirror".to_string(), TAB_ITEM),
                FT::Top => (format!("Always on top, {}", if self.s.top { "on" } else { "off" }), BUTTON),
                FT::Size => (format!("Size, {}", ["small", "medium", "large"][self.s.size.min(2)]), BUTTON),
                FT::Back => ("Put back in Start".to_string(), BUTTON),
                FT::Key(k) => (key_name(k).to_string(), BUTTON),
                FT::Rotate => ("Rotate".to_string(), BUTTON),
                FT::Shot => ("Screenshot to clipboard".to_string(), BUTTON),
                FT::Ph(p) => match ph_label(m, p) {
                    Some(x) => x,
                    None => continue,
                },
            };
            let key = format!("f:{t:?}");
            if v.iter().any(|i| i.key == key) {
                continue;
            }
            let help = float_tip(t, self).unwrap_or_default();
            let value = if let FT::Ph(Ph::ReplyBox(_)) = t { Some(m.reply_text.clone()) } else { None };
            v.push(Item { key, target: t.clone(), name, role, pts: rect_pts(r.left, r.top, r.right(), r.bottom()), offscreen: false, help, value });
        }
        v
    }

    /// Phone-local logical px -> screen px (inverse of `local`).
    pub fn local_to_screen(&self, x: f32, y: f32) -> (f64, f64) {
        let v = &self.v;
        let qx = (x - v.ox) * v.s + v.ox + v.px;
        let qy = (y - v.oy) * v.s + v.oy + v.py;
        let r = self.mon.rect;
        (r.left as f64 + (qx * self.mon.dpi) as f64, r.top as f64 + (qy * self.mon.dpi) as f64)
    }
}

// ---------------------------------------------------------------- App glue: UIA snapshot, UIA requests, tooltips

use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Accessibility::UiaRootObjectId;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::a11y::{self, Act, Elem};
use super::app::App;
use super::gfx::*;

/// Tooltip delay (the first one); later ones within TIP_WARM ms of the last show instantly.
const TIP_MS: u32 = 500;
const TIP_WARM: u128 = 800;
pub const T_TIP: usize = 5;
pub const T_FTIP: usize = 0x7a11;

#[derive(Default)]
pub struct Tips {
    pub on: Option<Target>,
    pub f_on: Option<FT>,
    shown: bool,
    f_shown: bool,
    off_at: Option<Instant>,
}

impl App {
    /// WM_GETOBJECT / WM_A11Y for either window (before anything else routes the message).
    pub(super) fn a11y_message(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        if msg == WM_GETOBJECT && lp.0 as i32 == UiaRootObjectId {
            self.a11y_publish(hwnd, false);
            return Some(a11y::reply(hwnd, wp, lp));
        }
        if msg == a11y::WM_A11Y {
            self.a11y_run(hwnd);
            self.a11y_sync(hwnd);
            return Some(LRESULT(0));
        }
        None
    }

    /// After a message that can move focus or change what is on screen: republish (only while a client listens).
    pub(super) fn a11y_after(&mut self, hwnd: HWND, msg: u32) {
        let relevant = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEWHEEL | WM_TIMER)
            || msg == super::app::WM_FRAME
            || msg == super::app::WM_PHONE
            || msg == super::app::WM_ICONS
            || msg == self.msg_toggle
            || msg == crate::sys::hook::WM_HOLO_TOGGLE;
        if relevant && (self.qa || a11y::listening()) {
            self.a11y_sync(hwnd);
            if hwnd == self.host.hwnd && !self.float.hwnd.is_invalid() && msg == super::app::WM_PHONE {
                let f = self.float.hwnd;
                self.a11y_sync(f);
            }
        }
    }

    /// Publish the window's elements in screen pixels (and raise focus changes).
    pub(super) fn a11y_sync(&mut self, hwnd: HWND) { self.a11y_publish(hwnd, true) }
    fn a11y_publish(&mut self, hwnd: HWND, raise: bool) {
        if hwnd == self.host.hwnd {
            let items = if self.open { self.sc.a11y_items() } else { Vec::new() };
            let mut wr = RECT::default();
            unsafe {
                let _ = GetWindowRect(hwnd, &mut wr);
            }
            let (s, bx, by) = (self.sc.g.scale, self.sc.bx, self.sc.by);
            let to = |x: f32, y: f32| ((wr.left as f32 + bx + x * s) as f64, (wr.top as f32 + by + y * s) as f64);
            let focus = match (&self.sc.menu, &self.sc.focus) {
                (Some(mn), _) => Some(format!("menu:{}", mn.sel)),
                (None, Some(t)) => Some(key_of(&self.sc.m, &self.sc, t)),
                _ => None,
            };
            let elems = items.into_iter().map(|i| Elem { rect: a11y::bounds(&i.pts, to), key: i.key, name: i.name, role: i.role, offscreen: i.offscreen, help: i.help, value: i.value }).collect();
            a11y::publish(hwnd, "Start", elems, if self.open { focus } else { None }, raise);
        } else if hwnd == self.float.hwnd {
            let items = if self.float.open { self.float.a11y_items(&self.sc.m) } else { Vec::new() };
            let f = &self.float;
            let focus = f.focus.as_ref().map(|t| format!("f:{t:?}"));
            let elems = items.into_iter().map(|i| Elem { rect: a11y::bounds(&i.pts, |x, y| f.local_to_screen(x, y)), key: i.key, name: i.name, role: i.role, offscreen: i.offscreen, help: i.help, value: i.value }).collect();
            a11y::publish(hwnd, "Phone", elems, focus, raise);
        }
    }

    /// Run what UIA clients asked for (on the UI thread, through the keyboard paths).
    fn a11y_run(&mut self, hwnd: HWND) {
        for (key, act) in a11y::take_acts(hwnd) {
            if hwnd == self.host.hwnd && self.open {
                let Some(t) = self.sc.a11y_items().into_iter().find(|i| i.key == key).map(|i| i.target) else { continue };
                match act {
                    Act::Focus => self.focus_and_reveal(t),
                    Act::Invoke => {
                        if !matches!(t, Target::MenuItem(_)) {
                            self.focus_and_reveal(t.clone());
                        }
                        self.activate(&t, true);
                    }
                }
                self.kick();
            } else if hwnd == self.float.hwnd && self.float.open {
                let Some(t) = self.float.a11y_items(&self.sc.m).into_iter().find(|i| i.key == key).map(|i| i.target) else { continue };
                self.float.focus = Some(t.clone());
                self.float.focus_vis = true;
                match act {
                    Act::Focus => self.float_redraw(),
                    Act::Invoke => self.float_activate(t, super::float::liquid::p(0.0, 0.0)),
                }
            }
        }
    }

    // ------------------------------------------------------------ tooltips (Start)

    /// The pointer now hovers `t` in Start: icon-only controls get their tooltip (500 ms, then instant).
    pub(super) fn tip_hover(&mut self, t: Option<Target>) {
        let want = t.filter(|t| tip(t).is_some());
        if want == self.tips.on {
            return;
        }
        self.tip_hide();
        self.tips.on = want.clone();
        if want.is_some() {
            if self.tip_warm() {
                self.tip_show();
            } else if !self.qa {
                unsafe {
                    let _ = SetTimer(self.host.hwnd, T_TIP, TIP_MS, None);
                }
            }
        }
    }
    fn tip_warm(&self) -> bool { self.tips.shown || self.tips.f_shown || self.tips.off_at.map(|i| i.elapsed().as_millis() < TIP_WARM).unwrap_or(false) }
    pub(super) fn tip_show(&mut self) {
        if !self.qa {
            unsafe {
                let _ = KillTimer(self.host.hwnd, T_TIP);
            }
        }
        let Some(t) = self.tips.on.clone() else { return };
        if !self.open {
            return;
        }
        if let Some(s) = tip(&t) {
            self.sc.show_tip(&s, &t);
            self.tips.shown = true;
        }
    }
    fn tip_hide(&mut self) {
        if !self.qa {
            unsafe {
                let _ = KillTimer(self.host.hwnd, T_TIP);
            }
        }
        if self.tips.shown {
            self.sc.hide_tip();
            self.tips.shown = false;
            self.tips.off_at = Some(Instant::now());
        }
    }
    /// A press, a key or closing: hide, and the next tooltip waits again.
    pub(super) fn tip_reset(&mut self) {
        self.tip_hide();
        self.tips.on = None;
        self.tips.off_at = None;
    }

    // ------------------------------------------------------------ tooltips (floating phone)

    pub(super) fn ftip_hover(&mut self, t: Option<FT>) {
        let want = t.filter(|t| float_tip(t, &self.float).is_some());
        if want == self.tips.f_on {
            return;
        }
        self.ftip_hide();
        self.tips.f_on = want.clone();
        if want.is_some() {
            if self.tip_warm() {
                self.ftip_show();
            } else if !self.qa && !self.float.hwnd.is_invalid() {
                unsafe {
                    let _ = SetTimer(self.float.hwnd, T_FTIP, TIP_MS, None);
                }
            }
        }
    }
    pub(super) fn ftip_show(&mut self) {
        if !self.qa && !self.float.hwnd.is_invalid() {
            unsafe {
                let _ = KillTimer(self.float.hwnd, T_FTIP);
            }
        }
        let Some(t) = self.tips.f_on.clone() else { return };
        let Some(s) = float_tip(&t, &self.float) else { return };
        let Some((r, _)) = self.float.hits.iter().find(|(_, x)| *x == t).cloned() else { return };
        let g = &self.sc.g;
        self.float.show_tip(g, &s, r);
        self.tips.f_shown = true;
    }
    fn ftip_hide(&mut self) {
        if !self.qa && !self.float.hwnd.is_invalid() {
            unsafe {
                let _ = KillTimer(self.float.hwnd, T_FTIP);
            }
        }
        if self.tips.f_shown {
            self.float.hide_tip();
            self.tips.f_shown = false;
            self.tips.off_at = Some(Instant::now());
        }
    }
    pub(super) fn ftip_reset(&mut self) {
        self.ftip_hide();
        self.tips.f_on = None;
        self.tips.off_at = None;
    }
}

/// The tooltip pill: 12 px text (scaled with Windows text size), dark glass, hairline.
pub fn tip_size(g: &Gfx, text: &str) -> (f32, f32) {
    let mut w = 0.0;
    g.measure_with(|p| w = p.measure(&Text::new(text, 12.0, Rgba::hex(0xffffff))));
    (w.ceil() + 20.0, (12.0 * g.text_scale * 1.4).ceil() + 12.0)
}
pub fn draw_tip(p: &Painter, text: &str, w: f32, h: f32) {
    p.fill(0.0, 0.0, w, h, 7.0, Rgba::rgba(20, 22, 32, 0.97));
    p.ring(0.0, 0.0, w, h, 7.0, 1.0, Rgba::rgba(255, 255, 255, 0.14));
    p.text_mid(&Text::new(text, 12.0, Rgba::hex(0xeef0f8)).center(), 0.0, h / 2.0, w);
}

impl Scene {
    /// The box (bloom px) of a console / rail / phone control, for placing its tooltip.
    pub fn target_box(&self, t: &Target) -> Option<(f32, f32, f32, f32)> {
        if let Some((r, _)) = self.console_hits.iter().find(|(_, x)| x == t) {
            return Some((r.left + SIDE, r.top, r.right + SIDE, r.bottom));
        }
        if let Target::Phone(p) = t {
            let h = self.face_hits.iter().find(|h| h.t == *p)?;
            let fm = self.face_m();
            let (l, tp) = fm.project(h.r.left, h.r.top);
            let (r, b) = fm.project(h.r.right, h.r.bottom);
            return Some((l + SIDE, tp, r + SIDE, b));
        }
        let (x, y) = self.center_of(t)?;
        Some((x - 16.0, y - 16.0, x + 16.0, y + 16.0))
    }
    pub fn show_tip(&mut self, text: &str, t: &Target) {
        let Some((l, tp, r, b)) = self.target_box(t) else { return };
        let (w, h) = tip_size(&self.g, text);
        self.g.redraw(&self.tip_v, w, h, |p| draw_tip(p, text, w, h));
        let x = ((l + r) / 2.0 - w / 2.0).clamp(4.0, super::scene::BW - w - 4.0);
        let y = if tp - 8.0 - h >= 4.0 { tp - 8.0 - h } else { b + 8.0 };
        self.tip_v.SetOffset(v3(x, y, 0.0)).unwrap();
        // the tooltip is always the top-most layer of the bloom
        let ch = self.bloom.Children().unwrap();
        let _ = ch.Remove(&self.tip_v);
        ch.InsertAtTop(&self.tip_v).unwrap();
        self.tip_v.SetIsVisible(true).unwrap();
    }
    pub fn hide_tip(&mut self) { let _ = self.tip_v.SetIsVisible(false); }
}

impl Float {
    /// Show a tooltip for the control at phone-local rect `r` (below controls in the top half, above otherwise).
    pub fn show_tip(&mut self, g: &Gfx, text: &str, r: super::float::liquid::R) {
        if self.vis.is_none() {
            return;
        }
        let sp = match &self.tip {
            Some(s) => s.clone(),
            None => {
                let s = g.comp.CreateSpriteVisual().unwrap();
                s.SetBrush(&g.comp.CreateSurfaceBrush().unwrap()).unwrap();
                self.tip = Some(s.clone());
                s
            }
        };
        let (w, h) = tip_size(g, text);
        self.paint(g, &sp, w, h, 1.0, |p| draw_tip(p, text, w, h));
        let v = &self.v;
        let to_ml = |x: f32, y: f32| ((x - v.ox) * v.s + v.ox + v.px, (y - v.oy) * v.s + v.oy + v.py);
        let (cx, top) = to_ml(r.left + r.width / 2.0, r.top);
        let (_, bot) = to_ml(r.left, r.bottom());
        let below = r.top < self.lay().h / 2.0;
        let y = if below { bot + 6.0 } else { top - 6.0 - h };
        sp.SetOffset(v3(cx - w / 2.0, y, 0.0)).unwrap();
        let Some(vis) = &self.vis else { return };
        let ch = vis.space.Children().unwrap();
        let _ = ch.Remove(&sp);
        ch.InsertAtTop(&sp).unwrap();
        sp.SetIsVisible(true).unwrap();
    }
    pub fn hide_tip(&mut self) {
        if let Some(s) = &self.tip {
            let _ = s.SetIsVisible(false);
        }
    }
}
