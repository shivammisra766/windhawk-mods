//! Round 2: the floating phone (BUILD.md R2-1 / R2-2, START-UI-DESIGN 7.2). A second top-level window of the same
//! process, Island bloom's near-black device with its own live island pill, the controls row (grip, name, battery,
//! Hub/Mirror, always on top, S/M/L, put back), Hub = Start's phone face (phone::draw_face_h), Mirror = sys::mirror
//! WebView2 child (placeholder until it lands). The liquid drag-out / hang / pull engine is engine.rs.
//!
//! Coordinates: "ML" = logical px relative to the top-left of the monitor the phone lives on (CSS px of the
//! prototype). `space` maps ML -> window client device px (scale dpi, minus the window origin `org`).
pub mod draw;
pub mod engine;
pub mod glue;
pub mod liquid;
pub mod mirror;
pub mod qa;
pub mod qa_real;

use std::time::Instant;

use windows::Foundation::Numerics::Vector2;
use windows::UI::Composition::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;

use super::gfx::*;
use super::math::M4;
use super::model::*;
use liquid::{p, Shape, P, R};

pub const SIZES: [f32; 3] = [0.86, 1.0, 1.16];
pub const SNAP: f32 = 200.0; // gap between socket and phone at which a drag-out neck snaps
pub const PULL: f32 = 130.0; // pull-down distance at which a hung phone tears free
pub const FIL: f32 = 24.0; // fillet radius where the hung phone meets the top edge
pub const BODY: Rgba = Rgba::hex(0x070709);
pub const SCREEN_Y: f32 = 90.0; // 8 pad + 34 top row + 8 + 32 bar + 8
pub const NAV_H: f32 = 36.0;
/// Margins of the compact window around the phone (room for the fillets and most of the shadow).
pub const MX: f32 = 28.0;
pub const MT: f32 = 16.0;
pub const MB: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode { #[default] Hub, Mirror }

/// What is remembered in data_dir\settings.json ("float" key). x/y = physical screen px of the phone's top-left.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved { pub mode: Mode, pub x: i32, pub y: i32, pub land: bool, pub top: bool, pub size: usize, pub hung: bool, pub open: bool,
    /// the mirrored phone's screen, long side / short side (0 = not known yet: the 264x540 frame)
    pub ratio: f32 }
impl Default for Saved {
    fn default() -> Self { Saved { mode: Mode::Hub, x: i32::MIN, y: i32::MIN, land: false, top: true, size: 1, hung: false, open: false, ratio: 0.0 } }
}

/// The mirror frame's long/short ratio for a phone stream of w x h px (either orientation), kept to sane phones.
pub fn screen_ratio(w: u32, h: u32) -> f32 {
    let (a, b) = (w.max(h) as f32, w.min(h).max(1) as f32);
    (a / b).clamp(1.6, 2.35)
}

/// Everything you can point at on the floating phone.
#[derive(Clone, Debug, PartialEq)]
pub enum FT { Grip, Mode(Mode), Top, Size, Back, Key(&'static str), Rotate, Shot, Ph(Ph), Surface }

/// Side effects the App performs for the float (it owns Start, the bar and the phone hub).
#[derive(Clone, Debug, PartialEq)]
pub enum Ev { CloseStart, Unvacate, Save, Settled, Close, BarChanged }

#[derive(Clone, Copy, Debug, Default)]
pub struct Mon { pub rect: RECT, pub dpi: f32 }
impl Mon {
    pub fn w(&self) -> f32 { (self.rect.right - self.rect.left) as f32 / self.dpi }
    pub fn h(&self) -> f32 { (self.rect.bottom - self.rect.top) as f32 / self.dpi }
    pub fn to_ml(&self, x: i32, y: i32) -> P { p((x - self.rect.left) as f32 / self.dpi, (y - self.rect.top) as f32 / self.dpi) }
    pub fn to_phys(&self, q: P) -> (i32, i32) { (self.rect.left + (q.x * self.dpi).round() as i32, self.rect.top + (q.y * self.dpi).round() as i32) }
}

/// The monitor under a physical point (DPI-aware).
pub fn monitor_at(x: i32, y: i32) -> Mon {
    unsafe {
        let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        Mon { rect: mi.rcMonitor, dpi: dx as f32 / 96.0 }
    }
}

/// What is on screen right now (the phone is placed only with this transform): translate(px,py) scale(s) about (ox,oy).
#[derive(Clone, Copy, Debug)]
pub struct View { pub px: f32, pub py: f32, pub s: f32, pub ox: f32, pub oy: f32, pub op: f32, pub wob: f64 }

/// The phone's layout in phone-local logical px (chrome at 1x; the screen is zoomed by the S/M/L factor k).
#[derive(Clone, Copy, Debug)]
pub struct Lay { pub w: f32, pub h: f32, pub k: f32, pub screen: R, pub base_w: f32, pub base_h: f32, pub nav_y: Option<f32> }

pub struct Vis {
    /// the phone window's tree (ML -> client px with the window origin `org`)
    pub root: ContainerVisual,
    pub space: ContainerVisual,
    /// Round 3: the liquid window's tree (neck, socket blob, magnet glow + outline, QA bar stand-in). The liquid lives
    /// in its own monitor-sized window shown only while it is on screen, so the phone's window never has to resize.
    pub lroot: ContainerVisual,
    pub lspace: ContainerVisual,
    /// the magnet outline again, in the phone window (above the phone, where they overlap; shares the geometry)
    pub mag2: ShapeVisual,
    pub goo: ShapeVisual,
    pub goo_geo: CompositionPathGeometry,
    /// the neck shape (hidden by scale 0 while there is no liquid: SetPath(null) crashes dcomp, see push_goo)
    pub goo_sh: CompositionSpriteShape,
    pub pud_geo: CompositionRoundedRectangleGeometry,
    pub pud: CompositionSpriteShape,
    pub glow: SpriteVisual,
    pub phone: ContainerVisual,
    pub body: SpriteVisual,
    pub chrome: SpriteVisual,
    pub screen_c: ContainerVisual,
    pub screen: SpriteVisual,
    /// the mirror's connecting spinner (rotated by the compositor while visible)
    pub spin: SpriteVisual,
    pub isl: SpriteVisual,
    pub ring: SpriteVisual,
    pub mag: ShapeVisual,
    pub mag_geo: CompositionPathGeometry,
    pub fake_pill: SpriteVisual,
}

pub struct Float {
    pub hwnd: HWND,
    pub target: Option<DesktopWindowTarget>,
    pub qa: bool,
    pub s: Saved,
    pub open: bool,
    pub mon: Mon,
    /// window origin in ML; overlay = the window covers the whole monitor (liquid drags)
    pub org: P,
    /// the liquid window is up (a drag with liquid / magnet on screen)
    pub overlay: bool,
    /// the real phone window follows the phone (false in the off-screen QA render: one root = the monitor)
    pub compact: bool,
    /// put back / hidden: the phone is folding back into its island; the window hides when that ends (T_FHIDE)
    pub vanishing: bool,
    /// the liquid window (monitor-sized, click-through, shown only during drags) and its target
    pub lhwnd: HWND,
    pub ltarget: Option<DesktopWindowTarget>,
    /// the phone window's last applied rect (physical px): moved only when it changes
    pub wrect: Option<(i32, i32, i32, i32)>,
    pub v: View,
    pub d: Option<engine::Drag>,
    pub ptr: P,
    pub vis: Option<Vis>,
    pub hover: Option<FT>,
    pub focus: Option<FT>,
    pub focus_vis: bool,
    pub pressed: Option<FT>,
    pub hits: Vec<(R, FT)>,
    /// Polish (R2-6c): the tooltip of icon-only controls (created on first use).
    pub tip: Option<SpriteVisual>,
    pub tab: Tab,
    pub scroll: f32,
    pub scroll_max: f32,
    pub isl_cache: Option<R>,
    pub events: Vec<Ev>,
    pub t0: Instant,
    pub reduce_motion: bool,
    pub caret: bool,
    pub ring_on: bool,
    pub spin_on: bool,
    pub mirror: Option<mirror::Host>,
    pub pkg: Option<String>,
    pub ripple: Option<(P, f64)>,
    /// liquid shapes of this frame (n0 main neck, n1/n2 recoiling halves, the socket blob, the magnet outline)
    pub n: [Shape; 3],
    pub pud_r: Option<(R, f32)>,
    pub mag: Shape,
    pub goo_op: f32,
    pub magnet_on: bool,
    /// sys::mirror::available() (WebView2 runtime present); without it the Mirror switch is not offered
    pub mirror_ok: bool,
    /// QA: draw a stand-in for the top bar's island pill (there is no bar in an off-screen render)
    pub fake_bar: bool,
    /// the body is drawn fused to the top edge (hung look); the engine flips it mid-gesture like the prototype's class
    pub hung_vis: bool,
    pub body_drawn: Option<(bool, f32, f32)>,
    /// the magnet preview state the engine wants this frame (the glue applies the glow)
    pub magnet_want: Option<bool>,
    /// Start: pointer went down on the phone body here (physical screen px); a drag-out starts after 10 px
    pub press_start: Option<(i32, i32)>,
    pub mstate: mirror::MState,
    /// the page has reported its state at least once (a bare-mode agent page)
    pub mpage: bool,
    pub mgen: u32,
    pub bar_sent: Option<bool>,
    /// QA: a fixed clock (ms) so frames are deterministic
    pub qa_now: Option<f64>,
    /// QA `--qa-float-real`: the real window path, on a fake monitor outside every real one
    pub real: bool,
    /// QA `--qa-mirror-live`: do the real panel handshake (a QA fake agent answers in the fixture PCTracker dir)
    pub qa_agent: bool,
    pub last_call: crate::sys::phone::CallState,
}

impl Float {
    pub fn new(qa: bool) -> Float {
        let s = if qa { Saved::default() } else { load() };
        Float {
            hwnd: HWND::default(), target: None, qa, s, open: false, mon: Mon { rect: RECT { left: 0, top: 0, right: 1536, bottom: 864 }, dpi: 1.0 },
            org: p(0.0, 0.0), overlay: false, compact: false, vanishing: false, lhwnd: HWND::default(), ltarget: None, wrect: None, v: View { px: 0.0, py: 0.0, s: 1.0, ox: 0.0, oy: 0.0, op: 1.0, wob: 0.0 }, d: None, ptr: p(0.0, 0.0),
            vis: None, hover: None, focus: None, focus_vis: false, pressed: None, hits: Vec::new(), tip: None, tab: Tab::Alerts, scroll: 0.0, scroll_max: 0.0,
            isl_cache: None, events: Vec::new(), t0: Instant::now(), reduce_motion: false, caret: true, ring_on: false, spin_on: false, mirror: None, pkg: None,
            ripple: None, n: [Vec::new(), Vec::new(), Vec::new()], pud_r: None, mag: Vec::new(), goo_op: 1.0, magnet_on: false, mirror_ok: true,
            fake_bar: false, hung_vis: false, body_drawn: None, magnet_want: None,
            press_start: None, mstate: mirror::MState::Off, mpage: false, mgen: 0, bar_sent: None, qa_now: None, real: false, qa_agent: false, last_call: Default::default(),
        }
    }
    pub fn now(&self) -> f64 { self.qa_now.unwrap_or_else(|| self.t0.elapsed().as_secs_f64() * 1000.0) }
    pub fn liquid(&self) -> bool { !self.reduce_motion }
    pub fn hung_open(&self) -> bool { self.open && self.s.hung }
    /// Mirror mode with the phone's frames on screen (the island shows the red privacy dot).
    pub fn mirror_live(&self) -> bool { self.s.mode == Mode::Mirror && self.mstate.live() }

    pub fn lay(&self) -> Lay {
        let k = SIZES[self.s.size.min(2)];
        let mirror = self.s.mode == Mode::Mirror;
        // Mirror: the screen takes the phone's own proportions (edge to edge, no bars); 264 wide like the hub
        let long = if mirror && self.s.ratio > 0.0 { (264.0 * self.s.ratio).round() } else { 540.0 };
        let (bw, bh) = if mirror && self.s.land { (long, 264.0) } else { (264.0, long) };
        let (sw, sh) = (bw * k, bh * k);
        let w = (sw + 16.0).max(if mirror { 268.0 } else { 240.0 });
        let nav_y = mirror.then_some(SCREEN_Y + sh + 8.0);
        let h = SCREEN_Y + sh + 10.0 + if mirror { 8.0 + NAV_H } else { 0.0 };
        Lay { w, h, k, screen: R { left: (w - sw) / 2.0, top: SCREEN_Y, width: sw, height: sh }, base_w: bw, base_h: bh, nav_y }
    }

    /// The bar's island pill in ML (the live window, else the last one seen, else 150x34 at top 8, centred).
    pub fn isl_rect(&mut self) -> R {
        if !self.qa {
            if let Some((l, t, r, b)) = crate::sys::life::bar_island_rect() {
                let a = self.mon.to_ml(l, t);
                let z = self.mon.to_ml(r, b);
                if a.x >= 0.0 && a.x < self.mon.w() && a.y >= 0.0 && a.y < self.mon.h() {
                    let rr = R { left: a.x, top: a.y, width: z.x - a.x, height: z.y - a.y };
                    self.isl_cache = Some(rr);
                    return rr;
                }
            }
        }
        if let Some(c) = self.isl_cache {
            return c;
        }
        let w = self.mon.w();
        R { left: w / 2.0 - 75.0, top: 8.0, width: 150.0, height: 34.0 }
    }
    pub fn dock_pos(&mut self) -> P {
        let r = self.isl_rect();
        let l = self.lay();
        p((r.left + r.width / 2.0 - l.w / 2.0).round(), 0.0)
    }
    pub fn clamp_xy(&self, x: f32, y: f32) -> P {
        let l = self.lay();
        p(x.min(self.mon.w() - l.w - 8.0).max(8.0), y.min(self.mon.h() - l.h - 8.0).max(48.0))
    }
    /// Where the phone rests when not dragged (ML).
    pub fn rest_pos(&mut self) -> P {
        if self.s.hung {
            return self.dock_pos();
        }
        let q = self.mon.to_ml(self.s.x, self.s.y);
        self.clamp_xy(q.x, q.y)
    }
    pub fn set_pos(&mut self, q: P) {
        let (x, y) = self.mon.to_phys(q);
        self.s.x = x;
        self.s.y = y;
    }
    /// The phone's visual rect right now (ML).
    pub fn vrect(&self) -> R {
        let l = self.lay();
        let v = &self.v;
        let s = v.s;
        R { left: v.px + v.ox * (1.0 - s), top: v.py + v.oy * (1.0 - s), width: l.w * s, height: l.h * s }
    }
    pub fn in_zone(&mut self, x: f32, y: f32) -> bool {
        let r = self.isl_rect();
        (x - (r.left + r.width / 2.0)).abs() < 170.0 && y < r.top + r.height + 70.0
    }
    pub fn wobble(&self, now: f64) -> f32 {
        if self.v.wob == 0.0 {
            return 1.0;
        }
        let dt = now - self.v.wob;
        if dt > 700.0 {
            return 1.0;
        }
        1.0 + 0.035 * (-dt / 110.0).exp() as f32 * (dt / 26.0).cos() as f32
    }

    // ------------------------------------------------------------ visuals

    pub fn build(&mut self, g: &Gfx) {
        if self.vis.is_some() {
            return;
        }
        let c = &g.comp;
        let root = g.container();
        let space = g.container();
        root.Children().unwrap().InsertAtTop(&space).unwrap();
        let lroot = g.container();
        let lspace = g.container();
        lroot.Children().unwrap().InsertAtTop(&lspace).unwrap();
        let fake_pill = g.sprite(150.0, 34.0, |pt| {
            pt.fill(0.0, 0.0, 150.0, 34.0, 17.0, Rgba::rgba(18, 18, 24, 0.92));
            pt.text_mid(&Text::new("20:30", 13.0, Rgba::hex(0xe8e8e8)).w(600).center(), 0.0, 17.0, 150.0);
        });
        fake_pill.SetIsVisible(false).unwrap();
        lspace.Children().unwrap().InsertAtTop(&fake_pill).unwrap();
        // the liquid: one path geometry (all necks) + the socket blob, filled with the body colour
        let goo = c.CreateShapeVisual().unwrap();
        goo.SetSize(Vector2 { X: 8192.0, Y: 8192.0 }).unwrap();
        let fill = c.CreateColorBrushWithColor(BODY.ui()).unwrap();
        let goo_geo = c.CreatePathGeometry().unwrap();
        let sh = c.CreateSpriteShapeWithGeometry(&goo_geo).unwrap();
        sh.SetFillBrush(&fill).unwrap();
        goo.Shapes().unwrap().Append(&sh).unwrap();
        let pud_geo = c.CreateRoundedRectangleGeometry().unwrap();
        let pud = c.CreateSpriteShapeWithGeometry(&pud_geo).unwrap();
        pud.SetFillBrush(&fill).unwrap();
        goo.Shapes().unwrap().Append(&pud).unwrap();
        lspace.Children().unwrap().InsertAtTop(&goo).unwrap();
        // the island glow of the magnet preview
        let glow = g.sprite(1.0, 1.0, |_| {});
        glow.SetOpacity(0.0).unwrap();
        lspace.Children().unwrap().InsertAtTop(&glow).unwrap();
        // the phone
        let phone = g.container();
        let body = g.sprite(1.0, 1.0, |_| {});
        let ds = c.CreateDropShadow().unwrap();
        ds.SetBlurRadius(44.0).unwrap();
        ds.SetOffset(v3(0.0, 20.0, 0.0)).unwrap();
        ds.SetColor(Rgba(0.0, 0.0, 0.0, 1.0).ui()).unwrap();
        ds.SetOpacity(0.7).unwrap();
        ds.SetMask(&body.Brush().unwrap()).unwrap();
        body.SetShadow(&ds).unwrap();
        phone.Children().unwrap().InsertAtTop(&body).unwrap();
        let chrome = g.sprite(1.0, 1.0, |_| {});
        phone.Children().unwrap().InsertAtTop(&chrome).unwrap();
        let screen_c = g.container();
        let screen = g.sprite(1.0, 1.0, |_| {});
        screen_c.Children().unwrap().InsertAtTop(&screen).unwrap();
        let spin = g.sprite_at(36.0, 36.0, 2.0, draw::spinner);
        spin.SetCenterPoint(v3(18.0, 18.0, 0.0)).unwrap();
        spin.SetIsVisible(false).unwrap();
        screen_c.Children().unwrap().InsertAtTop(&spin).unwrap();
        phone.Children().unwrap().InsertAtTop(&screen_c).unwrap();
        let ring = g.sprite(1.0, 1.0, |_| {});
        ring.SetOpacity(0.0).unwrap();
        phone.Children().unwrap().InsertAtTop(&ring).unwrap();
        let isl = g.sprite(1.0, 1.0, |_| {});
        phone.Children().unwrap().InsertAtTop(&isl).unwrap();
        space.Children().unwrap().InsertAtTop(&phone).unwrap();
        // the magnet outline (above the phone so it reads while the phone covers the spot)
        let mag = c.CreateShapeVisual().unwrap();
        mag.SetSize(Vector2 { X: 8192.0, Y: 8192.0 }).unwrap();
        let mag_geo = c.CreatePathGeometry().unwrap();
        let ms = c.CreateSpriteShapeWithGeometry(&mag_geo).unwrap();
        ms.SetStrokeBrush(&c.CreateColorBrushWithColor(Rgba::rgba(160, 172, 255, 0.85).ui()).unwrap()).unwrap();
        ms.SetStrokeThickness(1.5).unwrap();
        mag.Shapes().unwrap().Append(&ms).unwrap();
        lspace.Children().unwrap().InsertAtTop(&mag).unwrap();
        let mag2 = c.CreateShapeVisual().unwrap();
        mag2.SetSize(Vector2 { X: 8192.0, Y: 8192.0 }).unwrap();
        let ms2 = c.CreateSpriteShapeWithGeometry(&mag_geo).unwrap();
        ms2.SetStrokeBrush(&c.CreateColorBrushWithColor(Rgba::rgba(160, 172, 255, 0.85).ui()).unwrap()).unwrap();
        ms2.SetStrokeThickness(1.5).unwrap();
        mag2.Shapes().unwrap().Append(&ms2).unwrap();
        mag2.SetIsVisible(false).unwrap();
        space.Children().unwrap().InsertAtTop(&mag2).unwrap();
        self.vis = Some(Vis { root, space, lroot, lspace, mag2, goo, goo_geo, goo_sh: sh, pud_geo, pud, glow, phone, body, chrome, screen_c, screen, spin, isl, ring, mag, mag_geo, fake_pill });
    }

    /// Raster helper: draw a sprite at this monitor's DPI (the scene's Gfx keeps Start's scale).
    pub fn paint(&self, g: &Gfx, v: &SpriteVisual, w: f32, h: f32, k: f32, draw: impl FnOnce(&Painter)) {
        v.SetSize(Vector2 { X: w, Y: h }).unwrap();
        if let Ok(b) = v.Brush().and_then(|b| windows::core::Interface::cast::<CompositionSurfaceBrush>(&b)) {
            g.redraw_brush(&b, w, h, self.mon.dpi * k / g.scale.max(0.01), draw); // polish: redraw in place
        }
    }

    /// Everything that depends on the layout / mode / phone state (not the drag transform).
    pub fn redraw(&mut self, g: &Gfx, m: &mut Model) {
        self.build(g);
        let l = self.lay();
        let vis = self.vis.as_ref().unwrap();
        let (chrome, screen) = (vis.chrome.clone(), vis.screen.clone());
        self.body_drawn = None;
        self.redraw_body(g);
        // chrome: top row sides, the controls row, the nav row
        let mut hits = Vec::new();
        let st = draw::ChromeState { hover: self.hover.clone(), focus: if self.focus_vis { self.focus.clone() } else { None }, s: self.s.clone(), pressed: self.pressed.clone(), mirror_ok: self.mirror_ok };
        let iw = self.island_w(g, m);
        self.paint(g, &chrome, l.w, l.h, 1.0, |pt| hits = draw::chrome(pt, m, &l, &st, iw));
        // the screen: hub (Start's face) or mirror
        let sc = &self.vis.as_ref().unwrap().screen_c;
        sc.SetOffset(v3(l.screen.left, l.screen.top, 0.0)).unwrap();
        sc.SetSize(v2(l.screen.width, l.screen.height)).unwrap();
        let rad = if l.base_w > l.base_h { 28.0 } else { 34.0 };
        let clip = g.comp.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, l.screen.width, l.screen.height, v2(rad, rad), v2(rad, rad), v2(rad, rad), v2(rad, rad)).unwrap();
        sc.SetClip(&clip).unwrap();
        screen.SetScale(v3(l.k, l.k, 1.0)).unwrap();
        let mut shits = Vec::new();
        let mut maxs = 0.0;
        let hv = match &self.hover { Some(FT::Ph(x)) => Some(x.clone()), _ => None };
        let fo = match (&self.focus, self.focus_vis) { (Some(FT::Ph(x)), true) => Some(x.clone()), _ => None };
        let mirror = self.s.mode == Mode::Mirror;
        let (saved_tab, saved_scroll) = (m.tab, m.stack_scroll);
        m.tab = self.tab;
        m.stack_scroll = self.scroll;
        let caret = self.caret;
        let scr = self.mstate.screen(&m.phone.name);
        let retry_hover = self.hover == Some(FT::Surface);
        self.paint(g, &screen, l.base_w, l.base_h, l.k, |pt| {
            if mirror {
                draw::state_screen(pt, l.base_w, l.base_h, &scr, retry_hover);
            } else {
                let lookup = |_: &str| None;
                let ui = super::phone::FaceUi { hover: hv.as_ref(), focus: fo.as_ref(), phone_icons: &lookup, caret };
                let (h, mx) = draw::hub_screen(pt, m, &ui, l.base_w, l.base_h);
                shits = h;
                maxs = mx;
            }
        });
        m.tab = saved_tab;
        m.stack_scroll = saved_scroll;
        self.scroll_max = maxs;
        if self.scroll > maxs {
            self.scroll = maxs;
        }
        for (r, t) in shits {
            hits.push((R { left: l.screen.left + r.left * l.k, top: l.screen.top + r.top * l.k, width: r.width * l.k, height: r.height * l.k }, t));
        }
        if mirror {
            // the mirrored surface is the lowest-priority target (checked last)
            hits.insert(0, (l.screen, FT::Surface));
        }
        self.hits = hits;
        self.set_spinner(g, mirror && scr.spin && self.open);
        self.redraw_island(g, m);
        self.place();
    }

    /// The connecting spinner: shown and turning only while a mirror connects (nothing animates otherwise, D4).
    pub fn set_spinner(&mut self, g: &Gfx, on: bool) {
        let l = self.lay();
        let Some(vis) = &self.vis else { return };
        let (ax, ay) = draw::state_anchor(l.base_w, l.base_h);
        let _ = vis.spin.SetOffset(v3(ax * l.k - 18.0, ay * l.k - 18.0, 0.0));
        let _ = vis.spin.SetScale(v3(l.k, l.k, 1.0));
        if on == self.spin_on {
            return;
        }
        self.spin_on = on;
        let _ = vis.spin.SetIsVisible(on);
        let key = windows::core::HSTRING::from("RotationAngleInDegrees");
        let _ = vis.spin.StopAnimation(&key);
        if on && !self.reduce_motion {
            let a = g.comp.CreateScalarKeyFrameAnimation().unwrap();
            let lin = g.comp.CreateLinearEasingFunction().unwrap();
            a.InsertKeyFrame(0.0, 0.0).unwrap();
            a.InsertKeyFrameWithEasingFunction(1.0, 360.0, &lin).unwrap();
            a.SetDuration(windows::Foundation::TimeSpan::from(std::time::Duration::from_millis(900))).unwrap();
            a.SetIterationBehavior(AnimationIterationBehavior::Forever).unwrap();
            let _ = vis.spin.StartAnimation(&key, &a);
        }
    }

    /// The body shape (with the fillet ears when hung); only when the look or the size changed.
    pub fn redraw_body(&mut self, g: &Gfx) {
        self.build(g);
        let l = self.lay();
        let want = (self.hung_vis, l.w, l.h);
        if self.body_drawn == Some(want) {
            return;
        }
        self.body_drawn = Some(want);
        let body = self.vis.as_ref().unwrap().body.clone();
        let hung = self.hung_vis;
        self.paint(g, &body, l.w + 2.0 * FIL, l.h, 1.0, |pt| draw::body(pt, l.w, l.h, hung));
        body.SetOffset(v3(-FIL, 0.0, 0.0)).unwrap();
    }

    pub fn island_w(&self, g: &Gfx, m: &Model) -> f32 {
        let mut w = 150.0;
        let pw = self.lay().w;
        let live = self.mirror_live();
        g.measure_with(|pt| w = draw::float_island_w(pt, m, pw, live));
        w
    }

    /// The live island pill + its ring pulse (ringing).
    pub fn redraw_island(&mut self, g: &Gfx, m: &Model) {
        self.build(g);
        let l = self.lay();
        let w = self.island_w(g, m);
        let pad = 20.0;
        let mirror = self.mirror_live();
        let vis = self.vis.as_ref().unwrap();
        let (isl, ring) = (vis.isl.clone(), vis.ring.clone());
        self.paint(g, &isl, w + 2.0 * pad, 34.0 + 2.0 * pad, 1.0, |pt| {
            if mirror && !m.call_ringing() && !m.call_live() {
                // the live dot gets its own slot at the right end; the clock stays centred in the rest
                pt.fill(pad, pad, w, 34.0, 17.0, Rgba::hex(0x000000));
                super::phone::draw_island(pt, m, w - 16.0, pad);
                pt.circle(pad + w - 16.0, pad + 17.0, 3.5, Rgba::hex(0xff5a6a));
            } else {
                super::phone::draw_island(pt, m, w, pad);
            }
        });
        isl.SetOffset(v3((l.w - w) / 2.0 - pad, 8.0 - pad, 0.0)).unwrap();
        let rw = w + 4.0;
        self.paint(g, &ring, rw + 4.0, 42.0, 1.0, |pt| pt.ring(2.0, 2.0, rw, 38.0, 19.0, 1.5, Rgba::hex(0xa184ff)));
        ring.SetOffset(v3((l.w - rw) / 2.0 - 2.0, 4.0, 0.0)).unwrap();
        ring.SetCenterPoint(v3(rw / 2.0 + 2.0, 21.0, 0.0)).unwrap();
        let ringing = m.call_ringing();
        if ringing != self.ring_on || !ringing {
            self.ring_on = ringing;
            let _ = ring.StopAnimation(&windows::core::HSTRING::from("Opacity"));
            let _ = ring.StopAnimation(&windows::core::HSTRING::from("Scale"));
            if ringing && !self.reduce_motion {
                let c = &g.comp;
                let ts = windows::Foundation::TimeSpan::from(std::time::Duration::from_millis(1400));
                let o = c.CreateScalarKeyFrameAnimation().unwrap();
                o.InsertKeyFrame(0.0, 0.9).unwrap();
                o.InsertKeyFrameWithEasingFunction(1.0, 0.0, &g.easing).unwrap();
                o.SetDuration(ts).unwrap();
                o.SetIterationBehavior(AnimationIterationBehavior::Forever).unwrap();
                ring.StartAnimation(&windows::core::HSTRING::from("Opacity"), &o).unwrap();
                let sa = c.CreateVector3KeyFrameAnimation().unwrap();
                sa.InsertKeyFrame(0.0, v3(1.0, 1.0, 1.0)).unwrap();
                sa.InsertKeyFrameWithEasingFunction(1.0, v3(1.08, 1.4, 1.0), &g.easing).unwrap();
                sa.SetDuration(ts).unwrap();
                sa.SetIterationBehavior(AnimationIterationBehavior::Forever).unwrap();
                ring.StartAnimation(&windows::core::HSTRING::from("Scale"), &sa).unwrap();
            } else {
                ring.SetOpacity(if ringing { 0.7 } else { 0.0 }).unwrap();
                ring.SetScale(v3(1.0, 1.0, 1.0)).unwrap();
            }
        }
    }

    /// Stop the ring loops (nothing animates while the phone is closed, D4).
    pub fn stop_loops(&mut self) {
        if let Some(vis) = &self.vis {
            let _ = vis.spin.StopAnimation(&windows::core::HSTRING::from("RotationAngleInDegrees"));
            let _ = vis.spin.SetIsVisible(false);
            let _ = vis.ring.StopAnimation(&windows::core::HSTRING::from("Opacity"));
            let _ = vis.ring.StopAnimation(&windows::core::HSTRING::from("Scale"));
            let _ = vis.ring.SetOpacity(0.0);
        }
        self.ring_on = false;
        self.spin_on = false;
    }

    /// Push the view transform, the window origin and this frame's liquid to Composition.
    pub fn place(&mut self) {
        let now = self.now();
        let wob = self.wobble(now);
        let dpi = self.mon.dpi;
        let mut v = self.v;
        if self.compact {
            // the window moves with the phone: snap the phone to device px and put the window origin a fixed margin
            // away, so the phone's content never moves inside its window (DWM moves window + WebView child together)
            v.px = (v.px * dpi).round() / dpi;
            v.py = (v.py * dpi).round() / dpi;
            self.org = p(v.px - MX, v.py - MT);
        }
        let Some(vis) = &self.vis else { return };
        vis.space.SetTransformMatrix((M4::s(dpi, dpi, 1.0) * M4::t(-self.org.x, -self.org.y, 0.0)).comp()).unwrap();
        vis.lspace.SetTransformMatrix(M4::s(dpi, dpi, 1.0).comp()).unwrap();
        // a live WebView cannot follow a scale: no wobble while the mirror's page is up
        let s = v.s * if self.mirror.is_some() { 1.0 } else { wob };
        vis.phone.SetTransformMatrix((M4::t(v.px, v.py, 0.0) * M4::s(s, s, 1.0).about(v.ox, v.oy, 0.0)).comp()).unwrap();
        vis.phone.SetOpacity(v.op.clamp(0.0, 1.0)).unwrap();
        vis.phone.SetIsVisible(self.open || self.vanishing).unwrap();
        // QA stand-in for the bar's pill (hidden while our own pill replaces it)
        vis.fake_pill.SetIsVisible(self.fake_bar && !(self.open && self.hung_vis)).unwrap();
        let fp = vis.fake_pill.clone();
        let r = self.isl_rect();
        fp.SetOffset(v3(r.left, r.top, 0.0)).unwrap();
    }

    /// This frame's liquid shapes -> Composition.
    pub fn push_goo(&mut self, g: &Gfx) {
        let Some(vis) = &self.vis else { return };
        let shapes: Vec<&Shape> = self.n.iter().filter(|s| !s.is_empty()).collect();
        let path = if shapes.is_empty() { None } else { liquid::to_path(&g.d2d_factory, &shapes) };
        // Never SetPath(null): on dcomp 10.0.26100 put_Path(nullptr) on a geometry that already holds a path reads
        // through a null pointer (AV dcomp.dll+0x48282, the live drag-out crash: the neck ends -> no shapes). Keep the
        // last path and hide the shape instead; a geometry that never had a path is left alone.
        match &path {
            Some(pa) => {
                let _ = vis.goo_geo.SetPath(pa);
                let _ = vis.goo_sh.SetScale(v2(1.0, 1.0));
            }
            None => {
                let _ = vis.goo_sh.SetScale(v2(0.0, 0.0));
            }
        }
        match self.pud_r {
            Some((r, rad)) if r.width > 0.5 && r.height > 0.5 => {
                vis.pud_geo.SetOffset(v2(r.left, r.top)).unwrap();
                vis.pud_geo.SetSize(v2(r.width, r.height)).unwrap();
                let rr = rad.min(r.width / 2.0).min(r.height / 2.0);
                vis.pud_geo.SetCornerRadius(v2(rr, rr)).unwrap();
                vis.pud.SetFillBrush(&g.comp.CreateColorBrushWithColor(BODY.ui()).unwrap()).unwrap();
            }
            _ => {
                vis.pud_geo.SetSize(v2(0.0, 0.0)).unwrap();
            }
        }
        vis.goo.SetOpacity(self.goo_op.clamp(0.0, 1.0)).unwrap();
        let mp = if self.mag.is_empty() { None } else { liquid::to_path(&g.d2d_factory, &[&self.mag]) };
        match &mp {
            Some(pa) => {
                let _ = vis.mag_geo.SetPath(pa);
                let _ = vis.mag.SetIsVisible(true);
                let _ = vis.mag2.SetIsVisible(true);
            }
            None => {
                let _ = vis.mag.SetIsVisible(false); // never SetPath(null), see above
                let _ = vis.mag2.SetIsVisible(false);
            }
        }
    }

    /// The bar island's glow while the pointer is in the magnet zone (we cannot restyle the bar: draw it over it).
    pub fn set_magnet_glow(&mut self, g: &Gfx, on: bool) {
        if on == self.magnet_on {
            return;
        }
        self.magnet_on = on;
        let r = self.isl_rect();
        let dpi = self.mon.dpi;
        let Some(vis) = &self.vis else { return };
        let glow = vis.glow.clone();
        if on {
            let pad = 30.0;
            glow.SetSize(v2(r.width + 2.0 * pad, r.height + 2.0 * pad)).unwrap();
            let s = g.surface_at(r.width + 2.0 * pad, r.height + 2.0 * pad, dpi / g.scale.max(0.01), |pt| {
                pt.shadow(pad, pad, r.width, r.height, r.height / 2.0, 0.0, 0.0, 22.0, 0.0, Rgba::rgba(116, 132, 255, 0.55));
                pt.ring(pad - 1.5, pad - 1.5, r.width + 3.0, r.height + 3.0, r.height / 2.0 + 1.5, 1.5, Rgba::hex(0x8f9cff));
            });
            let b = g.comp.CreateSurfaceBrushWithSurface(&s).unwrap();
            glow.SetBrush(&b).unwrap();
            glow.SetOffset(v3(r.left - pad, r.top - pad, 0.0)).unwrap();
        }
        let a = g.comp.CreateScalarKeyFrameAnimation().unwrap();
        a.InsertKeyFrameWithEasingFunction(1.0, if on { 1.0 } else { 0.0 }, &g.easing).unwrap();
        a.SetDuration(windows::Foundation::TimeSpan::from(std::time::Duration::from_millis(if self.reduce_motion { 1 } else { 160 }))).unwrap();
        glow.StartAnimation(&windows::core::HSTRING::from("Opacity"), &a).unwrap();
    }

    /// The target under phone-local point (x, y).
    pub fn hit_local(&self, x: f32, y: f32) -> Option<FT> {
        let l = self.lay();
        if x < 0.0 || y < 0.0 || x > l.w || y > l.h {
            return None;
        }
        for (r, t) in self.hits.iter().rev() {
            if r.contains(x, y) && *t != FT::Ph(Ph::Stack) {
                return Some(t.clone());
            }
        }
        for (r, t) in &self.hits {
            if r.contains(x, y) {
                return Some(t.clone());
            }
        }
        Some(FT::Ph(Ph::Face))
    }
    /// ML point -> phone-local (at rest the phone is unscaled).
    pub fn local(&self, q: P) -> P {
        let v = &self.v;
        p((q.x - v.px - v.ox) / v.s + v.ox, (q.y - v.py - v.oy) / v.s + v.oy)
    }
    pub fn focusables(&self) -> Vec<FT> {
        let mut v: Vec<FT> = Vec::new();
        for (_, t) in &self.hits {
            if matches!(t, FT::Grip | FT::Surface | FT::Ph(Ph::Stack) | FT::Ph(Ph::Face)) || v.contains(t) {
                continue;
            }
            v.push(t.clone());
        }
        v
    }
}

// ------------------------------------------------------------ settings.json ("float" key, other keys preserved)

fn settings_path() -> std::path::PathBuf { crate::sys::paths::data_dir().join("settings.json") }

pub fn load() -> Saved {
    let mut s = Saved::default();
    let Ok(text) = std::fs::read_to_string(settings_path()) else { return s };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return s };
    let Some(f) = v.get("float") else { return s };
    let i = |k: &str| f.get(k).and_then(|x| x.as_i64());
    let b = |k: &str| f.get(k).and_then(|x| x.as_bool());
    if let Some(m) = f.get("mode").and_then(|x| x.as_str()) {
        s.mode = if m == "mirror" { Mode::Mirror } else { Mode::Hub };
    }
    if let (Some(x), Some(y)) = (i("x"), i("y")) {
        s.x = x as i32;
        s.y = y as i32;
    }
    s.land = b("land").unwrap_or(false);
    s.top = b("top").unwrap_or(true);
    s.size = i("size").unwrap_or(1).clamp(0, 2) as usize;
    s.hung = b("hung").unwrap_or(false);
    s.open = b("open").unwrap_or(false);
    s.ratio = f.get("ratio").and_then(|x| x.as_f64()).map(|r| (r as f32).clamp(1.6, 2.35)).unwrap_or(0.0);
    s
}

pub fn save(s: &Saved) {
    let path = settings_path();
    let mut v: serde_json::Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::json!({}));
    if !v.is_object() {
        v = serde_json::json!({});
    }
    let mut f = serde_json::json!({
        "mode": if s.mode == Mode::Mirror { "mirror" } else { "hub" },
        "land": s.land, "top": s.top, "size": s.size, "hung": s.hung, "open": s.open,
    });
    if s.ratio > 0.0 {
        f["ratio"] = serde_json::json!((s.ratio * 1000.0).round() / 1000.0);
    }
    if s.x != i32::MIN {
        f["x"] = s.x.into();
        f["y"] = s.y.into();
    }
    v["float"] = f;
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::to_string_pretty(&v).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}
