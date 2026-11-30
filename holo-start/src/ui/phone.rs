//! The phone's face (bezel, rim, screen content) and its island pill, drawn with Direct2D.
//! Every interactive bit records a hit rectangle in face coordinates (280 x 604).
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

use super::gfx::*;
use super::model::*;
use crate::sys::apps::Bitmap;

pub const W: f32 = 280.0;
pub const H: f32 = 604.0;
pub const SX: f32 = 8.0; // screen inset in the face
pub const SW: f32 = 264.0;
pub const SH: f32 = 596.0;
const CX: f32 = SX + 12.0; // content left (screen padding 12)
const CW: f32 = SW - 24.0; // content width

pub const OK: Rgba = Rgba::hex(0x46d19a);
pub const WARN: Rgba = Rgba::hex(0xffb547);
pub const BAD: Rgba = Rgba::hex(0xff5a6a);
const TEXT: Rgba = Rgba::hex(0xeef0f8);
const TEXT2: Rgba = Rgba::hex(0xd6dbf5);
const DIM: Rgba = Rgba::hex(0xa9b1d8);
const CARD: Rgba = Rgba::rgba(255, 255, 255, 0.10);
const CARD_HI: Rgba = Rgba::rgba(255, 255, 255, 0.16);
const COBALT: Rgba = Rgba::hex(0x7484ff);
const VIOLET: Rgba = Rgba::hex(0xa184ff);

pub struct Hit { pub r: D2D_RECT_F, pub t: Ph }

pub struct FaceUi<'a> {
    pub hover: Option<&'a Ph>,
    pub focus: Option<&'a Ph>,
    pub phone_icons: &'a dyn Fn(&str) -> Option<Bitmap>,
    pub caret: bool,
}

fn hit(hits: &mut Vec<Hit>, x: f32, y: f32, w: f32, h: f32, t: Ph) { hits.push(Hit { r: rect(x, y, w, h), t }) }

/// Focus ring that reads on every surface.
fn focus_ring(p: &Painter, x: f32, y: f32, w: f32, h: f32, r: f32) { p.ring(x - 3.0, y - 3.0, w + 6.0, h + 6.0, r + 3.0, 2.0, Rgba::hex(0xc9d3ff)); }

/// The body and the screen's background (wallpaper under a deep shade). Drawn once per scale.
pub fn draw_face_bg(p: &Painter, wallpaper: Option<&Bitmap>) {
    let body: windows::Win32::Graphics::Direct2D::ID2D1Brush = p.brush(Rgba::hex(0x040509)).into();
    p.path(&body, |s| bottom_rounded(s, 0.0, 0.0, W, H, 44.0));
    let screen = p.path_geo(|s| bottom_rounded(s, SX, 0.0, SW, SH, 37.0));
    unsafe {
        use windows::Win32::Graphics::Direct2D::*;
        use windows::core::Interface;
        let params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: rect(0.0, 0.0, W, H),
            geometricMask: std::mem::ManuallyDrop::new(Some(screen.cast().unwrap())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: M32_I,
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        p.dc.PushLayer(&params, None);
        // polish (memory): release our references (D2D holds its own); leaked masks kept every draw's target alive
        drop((std::mem::ManuallyDrop::into_inner(params.geometricMask), std::mem::ManuallyDrop::into_inner(params.opacityBrush)));
    }
    p.fill(SX, 0.0, SW, SH, 0.0, Rgba::hex(0x0b0f2e));
    if let Some(wp) = wallpaper {
        // background: url(wallpaper) 66% 40% / 980px auto
        let bw = 980.0;
        let bh = bw * wp.height as f32 / wp.width as f32;
        p.bitmap(wp, SX + (SW - bw) * 0.66, (SH - bh) * 0.4, bw, bh, 1.0);
    } else {
        let b = p.radial(SX + SW * 0.7, SH * 0.3, 300.0, 380.0, &[(0.0, Rgba::hex(0x3346c8)), (1.0, Rgba::hex(0x0b0f2e))]);
        p.rrect(SX, 0.0, SW, SH, 0.0, &b);
    }
    let shade = p.linear(0.0, 0.0, 0.0, SH, &[(0.0, Rgba::rgba(6, 8, 30, 0.72)), (0.5, Rgba::rgba(6, 8, 30, 0.9)), (1.0, Rgba::rgba(6, 8, 30, 0.9))]);
    p.rrect(SX, 0.0, SW, SH, 0.0, &shade);
    unsafe { p.dc.PopLayer() };
}

/// Draws the whole face; returns the hit list (and the content height of the stack for scrolling).
pub fn draw_face(p: &Painter, m: &Model, ui: &FaceUi) -> (Vec<Hit>, f32) { draw_face_h(p, m, ui, SH) }

/// draw_face with another screen height (the floating phone, round 2): the stack and the footer follow `sh`.
pub fn draw_face_h(p: &Painter, m: &Model, ui: &FaceUi, sh: f32) -> (Vec<Hit>, f32) {
    let mut hits = Vec::new();
    let is = |t: &Ph| ui.hover == Some(t);
    let fo = |t: &Ph| ui.focus == Some(t);
    let ringing = m.call_ringing();
    let live = m.call_live();

    // the screen content is clipped to the screen (the background lives in its own sprite, drawn once)
    let screen = p.path_geo(|s| bottom_rounded(s, SX, 0.0, SW, sh, 37.0));
    unsafe {
        use windows::Win32::Graphics::Direct2D::*;
        use windows::core::Interface;
        let params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: rect(0.0, 0.0, W, H),
            geometricMask: std::mem::ManuallyDrop::new(Some(screen.cast().unwrap())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: M32_I,
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        p.dc.PushLayer(&params, None);
        // polish (memory): release our references (D2D holds its own); leaked masks kept every draw's target alive
        drop((std::mem::ManuallyDrop::into_inner(params.geometricMask), std::mem::ManuallyDrop::into_inner(params.opacityBrush)));
    }

    // header: name + battery
    let mut y = 52.0;
    let name = Text::new(&m.phone.name, 22.0, TEXT).display().w(600);
    p.text(&name, CX + 6.0, y + 4.0, CW - 70.0, 30.0);
    if let Some(b) = m.phone.battery {
        let bt = format!("{b}%");
        let t = Text::new(&bt, 13.0, if b <= 15 && !m.phone.charging { WARN } else { TEXT2 }).tab();
        let tw = p.measure(&t);
        let bx = CX + CW - 6.0 - tw;
        p.text(&t, bx, y + 12.0, tw + 2.0, 20.0);
        if m.phone.charging {
            p.icon('\u{E945}', bx - 9.0, y + 21.0, 12.0, Rgba::hex(0x8ee6b8));
        }
    }
    y = 86.0;
    // link row
    let ld = match m.phone.link { crate::sys::phone::Link::Connected => OK, crate::sys::phone::Link::Reconnecting => WARN, _ => Rgba::hex(0x6c7088) };
    p.circle(CX + 6.0 + 3.5, y + 9.0, 3.5, ld);
    let lw = m.link_word();
    p.text(&Text::new(&lw, 12.5, TEXT2), CX + 6.0 + 14.0, y, 150.0, 18.0);
    if !m.offline() {
        // the date starts after the link word (they would collide under Windows text scaling)
        let dx = (CX + 6.0 + 14.0 + p.measure(&Text::new(&lw, 12.5, TEXT2)) + 10.0).max(CX + 90.0);
        p.text(&Text::new(&m.date, 12.5, DIM).right(), dx, y, CX + CW - 6.0 - dx, 18.0);
    }
    y = 113.0;

    // call card
    if ringing || live {
        let ch = 60.0;
        p.fill(CX, y, CW, ch, 22.0, Rgba::rgba(116, 132, 255, 0.2));
        p.ring(CX, y, CW, ch, 22.0, 1.0, Rgba::rgba(150, 160, 255, 0.36));
        p.text(&Text::new(&m.phone.caller, 14.5, TEXT).w(600), CX + 14.0, y + 11.0, CW - 120.0, 20.0);
        let sub = if ringing { "Incoming call".to_string() } else { "On call, audio on the phone".to_string() };
        p.text(&Text::new(&sub, 12.0, TEXT2), CX + 14.0, y + 31.0, CW - 110.0, 18.0);
        let mut bx = CX + CW - 10.0 - 40.0;
        let btns: Vec<(Ph, Rgba, char, Rgba)> = if ringing {
            vec![(Ph::Answer, OK, '\u{E717}', Rgba::hex(0x06140d)), (Ph::Reject, BAD, '\u{E778}', Rgba::hex(0xffffff))]
        } else {
            vec![(Ph::End, BAD, '\u{E778}', Rgba::hex(0xffffff))]
        };
        for (t, bg, g, fg) in btns {
            let c = if is(&t) { Rgba(bg.0 * 0.9, bg.1 * 0.9, bg.2 * 0.9, 1.0) } else { bg };
            p.circle(bx + 20.0, y + 30.0, 20.0, c);
            p.icon(g, bx + 20.0, y + 30.0, 16.0, fg);
            if fo(&t) { focus_ring(p, bx, y + 10.0, 40.0, 40.0, 20.0); }
            hit(&mut hits, bx, y + 10.0, 40.0, 40.0, t);
            bx -= 48.0;
        }
        y += ch + 10.0;
    } else if m.call.unknown {
        // call guard: a live call with no caller and no status change for 2 min while the phone keeps updating
        let ch = 70.0;
        p.fill(CX, y, CW, ch, 22.0, Rgba::rgba(255, 255, 255, 0.08));
        p.ring(CX, y, CW, ch, 22.0, 1.0, Rgba::rgba(255, 255, 255, 0.16));
        let t = Ph::CallDismiss;
        let lbl = Text::new("Dismiss", 12.5, TEXT).w(600).center();
        let bw = p.measure(&lbl) + 24.0;
        let bx = CX + CW - 10.0 - bw;
        p.text(&Text::new("Call status unknown", 14.5, TEXT).w(600), CX + 14.0, y + 10.0, CW - 28.0, 20.0);
        p.text(&Text::new("The phone stopped reporting it", 12.0, TEXT2).lines(2, 15.0), CX + 14.0, y + 32.0, bx - CX - 22.0, 32.0);
        p.fill(bx, y + 32.0, bw, 28.0, 14.0, if is(&t) { CARD_HI } else { CARD });
        p.text_mid(&lbl, bx, y + 46.0, bw);
        if fo(&t) { focus_ring(p, bx, y + 32.0, bw, 28.0, 14.0); }
        hit(&mut hits, bx, y + 32.0, bw, 28.0, t);
        y += ch + 10.0;
    }

    // controls: DND / Ring / Mirror
    let colw = (CW - 8.0) / 3.0;
    let ctl = [
        (Ph::Dnd, '\u{E708}', "Do not disturb".to_string(), Some(m.phone.dnd)),
        (Ph::Ring, '\u{EA8F}', if m.ringing { "Stop ringing".into() } else { "Ring phone".into() }, Some(m.ringing)),
        (Ph::Mirror, '\u{E7F4}', "Mirror".into(), None),
    ];
    for (i, (t, g, label, on)) in ctl.iter().enumerate() {
        let x = CX + i as f32 * (colw + 4.0);
        let cx = x + colw / 2.0;
        let on = on.unwrap_or(false);
        if on {
            p.shadow(cx - 21.0, y + 2.0, 42.0, 42.0, 21.0, 0.0, 4.0, 14.0, -2.0, Rgba::rgba(161, 132, 255, 0.55));
        }
        p.circle(cx, y + 23.0, 21.0, if on { VIOLET } else if is(t) { CARD_HI } else { CARD });
        p.icon(*g, cx, y + 23.0, 16.0, if on { Rgba::hex(0x140b33) } else { Rgba::hex(0xe3e6f6) });
        p.text(&Text::new(label, 12.0, if on { Rgba::hex(0xffffff) } else { TEXT2 }).center(), x - 4.0, y + 49.0, colw + 8.0, 16.0);
        if fo(t) { focus_ring(p, x, y, colw, 66.0, 12.0); }
        hit(&mut hits, x, y, colw, 66.0, t.clone());
    }
    y += 66.0 + 9.0;

    // tabs
    let n = m.phone.notifs.len();
    let seg_h = 34.0;
    let a_lbl = Text::new("Alerts", 12.5, TEXT).w(if m.tab == Tab::Alerts { 600 } else { 400 });
    let aw = p.measure(&a_lbl) + 24.0 + if n > 0 { 24.0 } else { 0.0 };
    let p_lbl = Text::new("Apps", 12.5, TEXT).w(if m.tab == Tab::Apps { 600 } else { 400 });
    let pw = p.measure(&p_lbl) + 24.0;
    p.fill(CX, y, aw + pw + 8.0, seg_h, 17.0, Rgba::rgba(0, 0, 0, 0.36));
    let tabs = [(Ph::TabAlerts, Tab::Alerts, a_lbl, aw, CX + 3.0), (Ph::TabApps, Tab::Apps, p_lbl, pw, CX + 5.0 + aw)];
    for (t, tab, lbl, w, x) in tabs {
        let sel = m.tab == tab;
        if sel { p.fill(x, y + 3.0, w, 28.0, 14.0, Rgba::rgba(255, 255, 255, 0.16)); }
        let col = if sel || is(&t) { Rgba::hex(0xffffff) } else { TEXT2 };
        let lbl = Text { color: col, ..lbl };
        p.text_mid(&lbl, x + 12.0, y + 17.0, w);
        if tab == Tab::Alerts && n > 0 {
            let ns = n.to_string();
            let nt = Text::new(&ns, 12.0, Rgba::hex(0x0b0e2a)).w(700).center();
            let bw = (p.measure(&nt) + 10.0).max(18.0);
            let bx = x + w - 12.0 - bw + 6.0;
            p.fill(bx, y + 8.0, bw, 18.0, 9.0, COBALT);
            p.text_mid(&nt, bx, y + 17.0, bw);
        }
        if fo(&t) { focus_ring(p, x, y + 3.0, w, 28.0, 14.0); }
        hit(&mut hits, x, y + 3.0, w, 28.0, t);
    }
    if m.tab == Tab::Alerts && n > 0 {
        let ct = Text::new("Clear all", 12.5, Rgba::hex(0xc4cbff));
        let cw = p.measure(&ct) + 16.0;
        let x = CX + CW - cw;
        if is(&Ph::Clear) { p.fill(x, y + 3.0, cw, 28.0, 14.0, CARD); }
        p.text_mid(&ct, x + 8.0, y + 17.0, cw);
        if fo(&Ph::Clear) { focus_ring(p, x, y + 3.0, cw, 28.0, 14.0); }
        hit(&mut hits, x, y + 3.0, cw, 28.0, Ph::Clear);
    }
    y += seg_h + 10.0;

    if m.offline() {
        let t = Text::new("Phone is out of reach. Actions wait until it is back.", 12.0, Rgba::hex(0xecdcb4)).lines(3, 16.8);
        let th = p.text_height(&t, CW - 24.0);
        p.fill(CX, y, CW, th + 16.0, 14.0, Rgba::rgba(255, 181, 71, 0.12));
        p.text(&t, CX + 12.0, y + 8.0, CW - 24.0, th + 2.0);
        y += th + 16.0 + 10.0;
    }

    // footer
    let foot_h = if m.sample { 26.0 } else { 4.0 };
    let foot_y = sh - 8.0 - foot_h;
    if m.sample {
        p.text(&Text::new("Sample phone data", 12.0, Rgba::hex(0x9aa1c6)).center(), SX, foot_y - 1.0, SW, 17.0);
    }
    p.fill(SX + SW / 2.0 - 48.0, sh - 12.0, 96.0, 4.0, 2.0, Rgba::rgba(255, 255, 255, 0.4));

    // the stack (notifications or phone apps), scrollable, fading out at the bottom
    let st_y = y;
    let st_h = foot_y - 10.0 - st_y;
    hit(&mut hits, CX - 4.0, st_y, CW + 8.0, st_h, Ph::Stack);
    let mut content_h = 0.0;
    let mut stack_hits: Vec<Hit> = Vec::new();
    let off = m.offline();
    let draw_stack = |hits: &mut Vec<Hit>| -> f32 {
        let mut yy = st_y - m.stack_scroll;
        if m.tab == Tab::Alerts {
            if m.phone.notifs.is_empty() {
                p.text(&Text::new("No phone notifications.", 12.5, TEXT2).center(), CX, yy + 18.0, CW, 20.0);
                return 56.0;
            }
            for nt in &m.phone.notifs {
                let h = notif(p, m, nt, CX, yy, CW, hits, &is, &fo, ui.caret);
                yy += h + 6.0;
            }
            yy - (st_y - m.stack_scroll) + 10.0
        } else {
            let cols = 4.0;
            let cw = (CW + 2.0) / cols - 2.0;
            let apps = &m.phone_apps;
            if apps.is_empty() {
                p.text(&Text::new("No phone apps yet. Open the phone once to load them.", 12.5, TEXT2).center().lines(3, 17.0), CX, yy + 18.0, CW, 54.0);
                return 80.0;
            }
            for (i, a) in apps.iter().enumerate() {
                let c = (i % 4) as f32;
                let r = (i / 4) as f32;
                let x = CX + c * (cw + 2.0);
                let y0 = yy + 4.0 + r * (44.0 + 5.0 + 16.0 + 14.0);
                let t = Ph::App(a.pkg.clone());
                let mx = x + cw / 2.0 - 22.0;
                match (ui.phone_icons)(&a.pkg) {
                    Some(b) => p.bitmap(&b, mx, y0, 44.0, 44.0, 1.0),
                    None => {
                        p.circle(mx + 22.0, y0 + 22.0, 22.0, Rgba::hex(app_color(&a.label)));
                        let ch: String = a.label.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                        p.text_mid(&Text::new(&ch, 16.0, Rgba::hex(0xffffff)).w(700).center(), mx, y0 + 22.0, 44.0);
                    }
                }
                if is(&t) { p.circle(mx + 22.0, y0 + 22.0, 22.0, Rgba::rgba(255, 255, 255, 0.1)); }
                p.text(&Text::new(&a.label, 12.0, TEXT2).center(), x - 1.0, y0 + 49.0, cw + 2.0, 16.0);
                if fo(&t) { focus_ring(p, x, y0, cw, 66.0, 12.0); }
                hits.push(Hit { r: rect(x, y0, cw, 66.0), t });
            }
            let rows = apps.len().div_ceil(4) as f32;
            4.0 + rows * 79.0
        }
    };
    p.clipped(CX - 4.0, st_y, CW + 8.0, st_h, 0.0, || {
        p.faded(CX - 6.0, st_y, CW + 12.0, st_h, 22.0, || {
            if off {
                unsafe {
                    use windows::Win32::Graphics::Direct2D::*;
                    let params = D2D1_LAYER_PARAMETERS1 {
                        contentBounds: rect(-1e5, -1e5, 2e5, 2e5),
                        geometricMask: std::mem::ManuallyDrop::new(None),
                        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                        maskTransform: M32_I,
                        opacity: 0.5,
                        opacityBrush: std::mem::ManuallyDrop::new(None),
                        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                    };
                    p.dc.PushLayer(&params, None);
                    // polish (memory): release our references (D2D holds its own); leaked masks kept every draw's target alive
                    drop((std::mem::ManuallyDrop::into_inner(params.geometricMask), std::mem::ManuallyDrop::into_inner(params.opacityBrush)));
                    content_h = draw_stack(&mut stack_hits);
                    p.dc.PopLayer();
                }
            } else {
                content_h = draw_stack(&mut stack_hits);
            }
        });
    });
    // only hits that are visible inside the stack window count
    for h in stack_hits {
        if h.r.bottom > st_y && h.r.top < st_y + st_h {
            let r = D2D_RECT_F { top: h.r.top.max(st_y), bottom: h.r.bottom.min(st_y + st_h), ..h.r };
            hits.push(Hit { r, t: h.t });
        }
    }
    // scrollbar hint when the list overflows
    if content_h > st_h + 1.0 {
        let frac = st_h / content_h;
        let th = (st_h * frac).max(24.0);
        let ty = st_y + (st_h - th) * (m.stack_scroll / (content_h - st_h)).clamp(0.0, 1.0);
        p.fill(SX + SW - 7.0, ty, 3.0, th, 1.5, Rgba::rgba(200, 210, 255, 0.25));
    }
    unsafe { p.dc.PopLayer() };

    // rim: inset 1.5px on left, right and bottom
    let rim = if ringing || live { Rgba::rgba(160, 172, 255, 0.85) } else { Rgba::rgba(205, 215, 255, 0.42) };
    let geo = p.path_geo(|s| unsafe {
        use windows::Win32::Graphics::Direct2D::Common::*;
        let i = 0.75;
        s.BeginFigure(pt(i, 0.0), D2D1_FIGURE_BEGIN_HOLLOW);
        s.AddLine(pt(i, H - 44.0));
        arc(s, 44.0, H - i, 44.0 - i, false);
        s.AddLine(pt(W - 44.0, H - i));
        arc(s, W - i, H - 44.0, 44.0 - i, false);
        s.AddLine(pt(W - i, 0.0));
        s.EndFigure(D2D1_FIGURE_END_OPEN);
    });
    unsafe { p.dc.DrawGeometry(&geo, &p.brush(rim), 1.5, None) };
    let _ = st_h;
    (hits, content_h.max(0.0) - st_h)
}

#[allow(clippy::too_many_arguments)]
fn notif(p: &Painter, m: &Model, n: &crate::sys::phone::Notif, x: f32, y: f32, w: f32, hits: &mut Vec<Hit>, is: &dyn Fn(&Ph) -> bool, fo: &dyn Fn(&Ph) -> bool, caret: bool) -> f32 {
    let tx = x + 50.0;
    let tw = w - 60.0;
    let title = Text::new(&n.title, 13.0, TEXT).w(600);
    let body = Text::new(&n.text, 12.5, TEXT2).lines(2, 17.5);
    let bh = if n.text.is_empty() { 0.0 } else { p.text_height(&body, tw).min(35.0) };
    let sent = m.sent.get(&n.key);
    let replying = m.replying.as_deref() == Some(n.key.as_str());
    let acts = if replying || sent.is_some() { 0 } else if n.can_reply { 2 } else { 1 };
    let mut h = 10.0 + 24.0 + 2.0 + 17.5 + if bh > 0.0 { 2.0 + bh } else { 0.0 };
    if sent.is_some() { h += 4.0 + 16.0; }
    if acts > 0 { h += 6.0 + 26.0; }
    if replying { h += 6.0 + 32.0; }
    h += 10.0;
    p.fill(x, y, w, h, 16.0, CARD);
    // monogram
    p.fill(x + 10.0, y + 10.0, 30.0, 30.0, 8.0, Rgba::hex(app_color(&n.app)));
    let ch: String = n.app.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    p.text_mid(&Text::new(&ch, 13.0, Rgba::hex(0xffffff)).w(700).center(), x + 10.0, y + 25.0, 30.0);
    // meta
    let app = Text::new(&n.app, 12.0, DIM);
    let aw = p.measure(&app).min(tw - 60.0);
    p.text(&app, tx, y + 10.0, aw + 1.0, 17.0);
    let t_ago = if n.ts_ms > 0 && m.now_ms > n.ts_ms { ago((m.now_ms - n.ts_ms) / 60000) } else { "now".into() };
    p.text(&Text::new(&t_ago, 12.0, DIM), tx + aw + 8.0, y + 10.0, 60.0, 17.0);
    // dismiss
    let xt = Ph::Dismiss(n.key.clone());
    let xx = x + w - 10.0 - 24.0;
    if is(&xt) { p.fill(xx, y + 10.0, 24.0, 24.0, 6.0, Rgba::rgba(255, 255, 255, 0.08)); }
    p.icon('\u{E711}', xx + 12.0, y + 22.0, 10.0, if is(&xt) { Rgba::hex(0xffffff) } else { DIM });
    if fo(&xt) { focus_ring(p, xx, y + 10.0, 24.0, 24.0, 6.0); }
    hits.push(Hit { r: rect(xx, y + 10.0, 24.0, 24.0), t: xt });
    let mut yy = y + 36.0;
    p.text(&title, tx, yy, w - 60.0, 18.0);
    yy += 17.5;
    if bh > 0.0 {
        yy += 2.0;
        p.text(&body, tx, yy, w - 60.0, bh + 1.0);
        yy += bh;
    }
    if let Some(s) = sent {
        yy += 4.0;
        let st = format!("Sent: {s}");
        p.text(&Text::new(&st, 12.0, OK), tx, yy, w - 60.0, 17.0);
        yy += 16.0;
    }
    if acts > 0 {
        yy += 6.0;
        let mut bx = tx;
        let mut items = Vec::new();
        if n.can_reply { items.push((Ph::Reply(n.key.clone()), "Reply")); }
        items.push((Ph::Open(n.key.clone()), "Open on phone"));
        // text scaling: the row of pills shrinks its labels to stay inside the card
        let all: String = items.iter().map(|i| i.1).collect::<Vec<_>>().join("");
        let room = w - 60.0 - 6.0 * (items.len() as f32 - 1.0) - 20.0 * items.len() as f32;
        let fs = p.fit_size(&Text::new(&all, 12.0, TEXT), room);
        for (t, l) in items {
            let lt = Text::new(l, fs, TEXT);
            let bw = p.measure(&lt) + 20.0;
            p.fill(bx, yy, bw, 26.0, 12.0, if is(&t) { Rgba::rgba(255, 255, 255, 0.14) } else { Rgba::rgba(255, 255, 255, 0.08) });
            p.text_mid(&lt, bx + 10.0, yy + 13.0, bw);
            if fo(&t) { focus_ring(p, bx, yy, bw, 26.0, 12.0); }
            hits.push(Hit { r: rect(bx, yy, bw, 26.0), t });
            bx += bw + 6.0;
        }
        yy += 26.0;
    }
    if replying {
        yy += 6.0;
        let send = Text::new("Send", 12.0, Rgba::hex(0x0d1030)).w(600);
        let sw = p.measure(&send) + 24.0;
        let iw = w - 60.0 - sw - 6.0;
        p.fill(tx, yy, iw, 32.0, 8.0, Rgba::rgba(0, 0, 0, 0.25));
        p.ring(tx, yy, iw, 32.0, 8.0, 1.0, Rgba::hex(0xb9c6ff));
        let box_t = Ph::ReplyBox(n.key.clone());
        hits.push(Hit { r: rect(tx, yy, iw, 32.0), t: box_t });
        let (s, col) = if m.reply_text.is_empty() { (format!("Reply to {}", n.title), DIM) } else { (m.reply_text.clone(), TEXT) };
        let t = Text::new(&s, 12.5, col);
        // keep the end of long text visible
        let full = p.measure(&Text::new(&m.reply_text, 12.5, TEXT));
        let shift = (full - (iw - 22.0)).max(0.0);
        p.clipped(tx + 6.0, yy, iw - 12.0, 32.0, 0.0, || {
            p.text_mid(&t, tx + 10.0 - shift, yy + 16.0, iw + shift);
            if caret {
                let cx = tx + 10.0 - shift + if m.reply_text.is_empty() { 0.0 } else { full };
                p.fill(cx, yy + 8.0, 1.2, 16.0, 0.0, TEXT);
            }
        });
        let st = Ph::Send(n.key.clone());
        p.fill(tx + iw + 6.0, yy, sw, 32.0, 8.0, if is(&st) { Rgba::hex(0xd0dbff) } else { Rgba::hex(0xb9c6ff) });
        p.text_mid(&send.center(), tx + iw + 6.0, yy + 16.0, sw);
        if fo(&st) { focus_ring(p, tx + iw + 6.0, yy, sw, 32.0, 8.0); }
        hits.push(Hit { r: rect(tx + iw + 6.0, yy, sw, 32.0), t: st });
    }
    h
}

/// The phone's island pill. Returns its width (height is 34).
pub fn island_width(p: &Painter, m: &Model) -> f32 {
    if m.call_ringing() || m.call_live() {
        let n = p.measure(&Text::new(&m.phone.caller, 13.0, TEXT).w(600));
        let sub = if m.call_ringing() { "calling".to_string() } else { m.elapsed() };
        let s = p.measure(&Text::new(&sub, 13.0, TEXT).w(500).tab());
        (32.0 + 8.0 + 8.0 + n + 8.0 + s).max(200.0)
    } else {
        let mut w = p.measure(&Text::new(&m.clock, 13.0, TEXT).w(600).tab()) + 32.0;
        if m.phone.dnd { w += 22.0; }
        if m.ringing { w += 22.0; }
        w.max(150.0)
    }
}

pub fn draw_island(p: &Painter, m: &Model, w: f32, pad: f32) {
    let x = pad;
    let y = pad;
    if m.call_live() {
        p.shadow(x, y, w, 34.0, 17.0, 0.0, 6.0, 18.0, -4.0, Rgba::rgba(116, 132, 255, 0.55));
    }
    p.fill(x, y, w, 34.0, 17.0, Rgba::hex(0x000000));
    let fg = Rgba::hex(0xe8e8e8);
    if m.call_ringing() || m.call_live() {
        let name = Text::new(&m.phone.caller, 13.0, fg).w(600);
        let sub_s = if m.call_ringing() { "calling".to_string() } else { m.elapsed() };
        let sub = Text::new(&sub_s, 13.0, Rgba::hex(0xb9c1ff)).w(500).tab();
        let total = 8.0 + 8.0 + p.measure(&name) + 8.0 + p.measure(&sub);
        let mut cx = x + (w - total) / 2.0;
        p.circle(cx + 4.0, y + 17.0, 4.0, if m.call_ringing() { OK } else { COBALT });
        cx += 16.0;
        let nw = p.measure(&name);
        p.text_mid(&name, cx, y + 17.0, nw + 2.0);
        cx += nw + 8.0;
        p.text_mid(&sub, cx, y + 17.0, 80.0);
    } else {
        let t = Text::new(&m.clock, 13.0, fg).w(600).tab();
        let tw = p.measure(&t);
        let icons = (m.phone.dnd as i32 + m.ringing as i32) as f32;
        let total = tw + icons * 22.0;
        let mut cx = x + (w - total) / 2.0;
        if m.phone.dnd { p.icon('\u{E708}', cx + 7.0, y + 17.0, 13.0, VIOLET); cx += 22.0; }
        if m.ringing { p.icon('\u{EA8F}', cx + 7.0, y + 17.0, 13.0, VIOLET); cx += 22.0; }
        p.text_mid(&t, cx, y + 17.0, tw + 2.0);
    }
}

/// One of the seven thickness slices behind the face (slice 0 is the lit one next to the face).
pub fn draw_slice(p: &Painter, i: usize) {
    let stops: Vec<(f32, Rgba)> = if i == 0 {
        vec![(0.0, Rgba::hex(0xaab4e4)), (0.3, Rgba::hex(0x454d70)), (0.6, Rgba::hex(0x181a2a)), (1.0, Rgba::hex(0x6f7aab))]
    } else {
        vec![(0.0, Rgba::hex(0x4b5276)), (0.4, Rgba::hex(0x1d2033)), (0.64, Rgba::hex(0x12141f)), (1.0, Rgba::hex(0x3d4463))]
    };
    let b = p.css_linear(0.0, 0.0, W, H, 135.0, &stops);
    p.path(&b, |s| bottom_rounded(s, 0.0, 0.0, W, H, 44.0));
}

/// The moving gloss band (drawn 2x the face so it can slide with the tilt).
pub fn draw_gloss(p: &Painter) {
    let b = p.css_linear(0.0, 0.0, W * 2.0, H * 2.0, 115.0, &[
        (0.32, Rgba::rgba(220, 228, 255, 0.0)),
        (0.44, Rgba::rgba(220, 228, 255, 0.06)),
        (0.52, Rgba::rgba(220, 228, 255, 0.015)),
        (0.60, Rgba::rgba(220, 228, 255, 0.0)),
    ]);
    p.rrect(0.0, 0.0, W * 2.0, H * 2.0, 0.0, &b);
}
