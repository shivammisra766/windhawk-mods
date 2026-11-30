//! Painting the floating phone (Island bloom look, `_overlay.css` .po-*): body, top row, controls row, nav row,
//! the hub screen (Start's face via phone::draw_face_h) and the mirror placeholder screen.
use windows::Win32::Graphics::Direct2D::ID2D1Brush;

use super::super::gfx::*;
use super::super::model::*;
use super::super::phone;
use super::liquid::R;
use super::{Lay, Mode, Saved, BODY, FIL, FT, NAV_H};

const SIDE_TXT: Rgba = Rgba::hex(0xc9cde0);
const DIM: Rgba = Rgba::hex(0xa2a7c0);
const ACCENT: Rgba = Rgba::hex(0x8f9cff);

pub struct ChromeState { pub hover: Option<FT>, pub focus: Option<FT>, pub s: Saved, pub pressed: Option<FT>, pub mirror_ok: bool }

fn r(x: f32, y: f32, w: f32, h: f32) -> R { R { left: x, top: y, width: w, height: h } }
fn focus_ring(p: &Painter, x: f32, y: f32, w: f32, h: f32, rad: f32) { p.ring(x - 2.0, y - 2.0, w + 4.0, h + 4.0, rad + 2.0, 2.0, Rgba::hex(0x7484ff)); }

/// The device body: rounded 44, or (hung) fused to the top edge with concave fillets. Drawn FIL px wider each side.
pub fn body(p: &Painter, w: f32, h: f32, hung: bool) {
    let b: ID2D1Brush = p.brush(BODY).into();
    let x = FIL;
    if hung {
        p.path(&b, |s| unsafe {
            use windows::Win32::Graphics::Direct2D::Common::*;
            s.BeginFigure(pt(x - FIL, 0.0), D2D1_FIGURE_BEGIN_FILLED);
            arc(s, x, FIL, FIL, true);
            s.AddLine(pt(x, h - 44.0));
            arc(s, x + 44.0, h, 44.0, false);
            s.AddLine(pt(x + w - 44.0, h));
            arc(s, x + w, h - 44.0, 44.0, false);
            s.AddLine(pt(x + w, FIL));
            arc(s, x + w + FIL, 0.0, FIL, true);
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
        });
        // rim on the sides and the bottom only (inset 1px, white .08 / .1)
        let geo = p.path_geo(|s| unsafe {
            use windows::Win32::Graphics::Direct2D::Common::*;
            let i = 0.5;
            s.BeginFigure(pt(x + i, FIL), D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddLine(pt(x + i, h - 44.0));
            arc(s, x + 44.0, h - i, 44.0 - i, false);
            s.AddLine(pt(x + w - 44.0, h - i));
            arc(s, x + w - i, h - 44.0, 44.0 - i, false);
            s.AddLine(pt(x + w - i, FIL));
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        });
        unsafe { p.dc.DrawGeometry(&geo, &p.brush(Rgba::rgba(255, 255, 255, 0.09)), 1.0, None) };
    } else {
        p.fill(x, 0.0, w, h, 44.0, BODY);
        p.ring(x + 0.5, 0.5, w - 1.0, h - 1.0, 43.5, 1.0, Rgba::rgba(255, 255, 255, 0.08));
    }
}

/// Width of the battery read-out (text + bolt) at 12 px.
fn battery_w(p: &Painter, m: &Model) -> f32 {
    let Some(b) = m.phone.battery else { return 0.0 };
    p.measure(&Text::new(&format!("{b}%"), 12.0, SIDE_TXT).tab()) + if m.phone.charging { 16.0 } else { 0.0 }
}

/// The floating phone's island width. Round 3: the phone's name must stay readable, so the pill gives up its
/// decorative minimum (150, the bar's pill) first and shrinks toward its content (clock, icons, live dot); calls keep
/// their own width (the sides are hidden then).
pub fn float_island_w(p: &Painter, m: &Model, w: f32, live_dot: bool) -> f32 {
    if m.call_ringing() || m.call_live() {
        return phone::island_width(p, m);
    }
    let mut content = p.measure(&Text::new(&m.clock, 13.0, SIDE_TXT).w(600).tab()) + 26.0;
    if m.phone.dnd { content += 22.0; }
    if m.ringing { content += 22.0; }
    if live_dot { content += 16.0; }
    let full = content.max(150.0);
    let nw = p.measure(&Text::new(&m.phone.name, 12.0, SIDE_TXT));
    let need = (13.0 + nw).max(battery_w(p, m));
    (w - 2.0 * 16.0 - 2.0 * need).clamp(content.max(64.0), full)
}

fn battery(p: &Painter, m: &Model, right: f32, cy: f32, size: f32, bolt: bool) -> f32 {
    let Some(b) = m.phone.battery else { return 0.0 };
    let t = format!("{b}%");
    let tt = Text::new(&t, size, SIDE_TXT).tab();
    let tw = p.measure(&tt);
    p.text_mid(&tt, right - tw, cy, tw + 2.0);
    let mut w = tw;
    if m.phone.charging && bolt {
        p.icon('\u{E945}', right - tw - 8.0, cy, 12.0, Rgba::hex(0x8ee6b8));
        w += 16.0;
    }
    w
}

/// Top row sides, the controls row and (mirror) the nav row. Returns the hit list (phone-local).
pub fn chrome(p: &Painter, m: &Model, l: &Lay, st: &ChromeState, iw: f32) -> Vec<(R, FT)> {
    let mut hits = Vec::new();
    let w = l.w;
    let is = |t: &FT| st.hover.as_ref() == Some(t);
    let fo = |t: &FT| st.focus.as_ref() == Some(t);
    let pr = |t: &FT| st.pressed.as_ref() == Some(t);
    // ---- top row (grip): name | island | battery
    hits.push((r(0.0, 0.0, w, 46.0), FT::Grip));
    let call = m.call_ringing() || m.call_live();
    if !call {
        let side_w = (w - iw) / 2.0 - 10.0 - 6.0;
        let ld = match m.phone.link {
            crate::sys::phone::Link::Connected => Rgba::hex(0x7484ff),
            crate::sys::phone::Link::Reconnecting => phone::WARN,
            _ => Rgba::hex(0x6c7088),
        };
        // the name first: the link dot goes, then the size steps down, and only then does it ellipsize
        let mut nm = Text::new(&m.phone.name, 12.0, SIDE_TXT);
        let nw = p.measure(&nm);
        let dot = 13.0 + nw <= side_w;
        if dot {
            p.circle(10.0 + 3.5, 25.0, 3.5, ld);
        } else if nw > side_w {
            nm = Text::new(&m.phone.name, 11.0, SIDE_TXT);
        }
        let nx = if dot { 23.0 } else { 10.0 };
        let nwid = (side_w - (nx - 10.0)).max(0.0);
        p.clipped(nx, 14.0, nwid, 22.0, 0.0, || p.text_mid(&nm, nx, 25.0, nwid));
        p.clipped(w - 10.0 - side_w, 14.0, side_w.max(0.0), 22.0, 0.0, || {
            battery(p, m, w - 10.0, 25.0, 12.0, side_w >= 48.0);
        });
    }
    // ---- controls row
    let by = 50.0;
    hits.push((r(0.0, by - 4.0, w, 40.0), FT::Grip));
    let x0 = 10.0;
    let hub_t = Text::new("Hub", 12.5, Rgba::hex(0xffffff)).w(if st.s.mode == Mode::Hub { 600 } else { 400 });
    let mir_t = Text::new("Mirror", 12.5, Rgba::hex(0xffffff)).w(if st.s.mode == Mode::Mirror { 600 } else { 400 });
    let hw = p.measure(&hub_t) + 24.0;
    let mw = p.measure(&mir_t) + 24.0;
    let segs = if st.mirror_ok { 2 } else { 1 };
    p.fill(x0, by, hw + if segs == 2 { mw + 2.0 } else { 0.0 } + 6.0, 32.0, 16.0, Rgba::rgba(255, 255, 255, 0.05));
    for (t, txt, bx, bw, md) in [(FT::Mode(Mode::Hub), hub_t, x0 + 3.0, hw, Mode::Hub), (FT::Mode(Mode::Mirror), mir_t, x0 + 5.0 + hw, mw, Mode::Mirror)].into_iter().take(segs) {
        let on = st.s.mode == md;
        if on {
            p.fill(bx, by + 3.0, bw, 26.0, 13.0, Rgba::rgba(255, 255, 255, 0.13));
        }
        let col = if on || is(&t) { Rgba::hex(0xffffff) } else { DIM };
        p.text_mid(&Text { color: col, ..txt.center() }, bx, by + 16.0, bw);
        if fo(&t) { focus_ring(p, bx, by + 3.0, bw, 26.0, 13.0); }
        hits.push((r(bx, by + 3.0, bw, 26.0), t));
    }
    let mut bx = w - 10.0 - 32.0;
    let size_l = ["S", "M", "L"][st.s.size.min(2)];
    let btns: [(FT, Option<char>, &str); 3] = [(FT::Back, Some('\u{E711}'), ""), (FT::Size, None, size_l), (FT::Top, Some('\u{E718}'), "")];
    for (t, glyph, label) in btns {
        let bg = if pr(&t) { 0.14 } else if is(&t) { 0.1 } else { 0.05 };
        p.circle(bx + 16.0, by + 16.0, 16.0, Rgba::rgba(255, 255, 255, bg));
        let fg = if t == FT::Top && st.s.top { ACCENT } else if is(&t) { Rgba::hex(0xffffff) } else { Rgba::hex(0xc9cee4) };
        match glyph {
            Some(gc) => p.icon(gc, bx + 16.0, by + 16.0, if t == FT::Back { 11.0 } else { 14.0 }, fg),
            None => p.text_mid(&Text::new(label, 12.0, fg).w(600).center(), bx, by + 16.0, 32.0),
        }
        if fo(&t) { focus_ring(p, bx, by, 32.0, 32.0, 16.0); }
        hits.push((r(bx, by, 32.0, 32.0), t));
        bx -= 36.0;
    }
    // ---- nav row (mirror)
    if let Some(ny) = l.nav_y {
        let keys: [(FT, char); 7] = [
            (FT::Key("back"), '\u{E72B}'), (FT::Key("home"), '\0'), (FT::Key("recents"), '\u{1}'),
            (FT::Key("vol_down"), '\u{E993}'), (FT::Key("vol_up"), '\u{E995}'), (FT::Rotate, '\u{E7AD}'), (FT::Shot, '\u{E722}'),
        ];
        let avail = w - 16.0;
        let bw = ((avail - 6.0 - 6.0 * 2.0 - 9.0) / 7.0).min(34.0);
        let total = 6.0 + 7.0 * bw + 6.0 * 2.0 + 9.0;
        let mut x = (w - total) / 2.0;
        let y = ny + (NAV_H - 36.0) / 2.0;
        p.fill(x, y, total, 36.0, 18.0, Rgba::rgba(255, 255, 255, 0.05));
        x += 3.0;
        for (i, (t, gch)) in keys.iter().enumerate() {
            if i == 3 {
                p.fill(x + 3.0, y + 9.0, 1.0, 18.0, 0.0, Rgba::rgba(255, 255, 255, 0.15));
                x += 9.0;
            }
            let hov = is(t) || pr(t);
            if hov {
                p.fill(x, y + 3.0, bw, 30.0, 15.0, Rgba::rgba(255, 255, 255, if pr(t) { 0.14 } else { 0.1 }));
            }
            let fg = if hov { Rgba::hex(0xffffff) } else { Rgba::hex(0xd3d7ea) };
            let (cx, cy) = (x + bw / 2.0, y + 18.0);
            match gch {
                '\0' => p.ring(cx - 5.5, cy - 5.5, 11.0, 11.0, 5.5, 1.6, fg),
                '\u{1}' => p.ring(cx - 6.0, cy - 6.0, 12.0, 12.0, 2.0, 1.6, fg),
                g => p.icon(*g, cx, cy, 14.0, fg),
            }
            if fo(t) { focus_ring(p, x, y + 3.0, bw, 30.0, 15.0); }
            hits.push((r(x, y + 3.0, bw, 30.0), t.clone()));
            x += bw + 2.0;
        }
    }
    hits
}

/// Hub = Start's phone face, its content area (face y 36..) mapped onto a w x h screen. Returns face hits mapped to
/// screen-local coordinates and the stack's scroll range.
pub fn hub_screen(p: &Painter, m: &Model, ui: &phone::FaceUi, w: f32, h: f32) -> (Vec<(R, FT)>, f32) {
    // background: radial(130% 55% at 15% 8%, rgba(70,88,255,.24)), radial(100% 45% at 100% 100%, rgba(140,92,255,.2)), #0a0b13
    p.fill(0.0, 0.0, w, h, 0.0, Rgba::hex(0x0a0b13));
    let b = p.radial(w * 0.15, h * 0.08, w * 1.3, h * 0.55, &[(0.0, Rgba::rgba(70, 88, 255, 0.24)), (0.62, Rgba::rgba(70, 88, 255, 0.0))]);
    p.rrect(0.0, 0.0, w, h, 0.0, &b);
    let b = p.radial(w, h, w, h * 0.45, &[(0.0, Rgba::rgba(140, 92, 255, 0.2)), (0.62, Rgba::rgba(140, 92, 255, 0.0))]);
    p.rrect(0.0, 0.0, w, h, 0.0, &b);
    let dy = 36.0;
    let dx = phone::SX + (phone::SW - w) / 2.0;
    p.translate(-dx, -dy);
    let (hits, mx) = phone::draw_face_h(p, m, ui, h + dy);
    p.reset();
    let out = hits
        .into_iter()
        .map(|h| (R { left: h.r.left - dx, top: h.r.top - dy, width: h.r.right - h.r.left, height: h.r.bottom - h.r.top }, FT::Ph(h.t)))
        .collect();
    (out, mx)
}

/// Where the state screen's spinner / glyph sits (screen-local, unzoomed): its centre.
pub fn state_anchor(w: f32, h: f32) -> (f32, f32) { (w / 2.0, (h * 0.42).min(h / 2.0 - 30.0).max(56.0)) }

/// The mirror's native state screen (never fake phone content): black, a glyph (or the spinner, a separate animated
/// visual drawn by `spinner`), title, subtitle and, when it helps, "Try again" (the whole screen retries).
pub fn state_screen(p: &Painter, w: f32, h: f32, scr: &super::mirror::Screen, hover: bool) {
    p.fill(0.0, 0.0, w, h, 0.0, Rgba::hex(0x000000));
    let (cx, cy) = state_anchor(w, h);
    if !scr.spin && scr.glyph != '\0' {
        p.circle(cx, cy, 28.0, Rgba::rgba(255, 255, 255, 0.07));
        p.icon(scr.glyph, cx, cy, 22.0, Rgba::hex(0xc9cee4));
    }
    let tw = (w - 40.0).max(60.0);
    let mut y = cy + 44.0;
    let title = Text::new(&scr.title, 15.0, Rgba::hex(0xf2f3fa)).w(600).center().lines(2, 20.0);
    let th = p.text_height(&title, tw).min(40.0);
    p.text(&title, (w - tw) / 2.0, y, tw, th + 2.0);
    y += th + 6.0;
    let sw = (w - 56.0).max(60.0);
    let sub = Text::new(&scr.sub, 12.5, DIM).center().lines(3, 17.0);
    let sh = p.text_height(&sub, sw).min(51.0);
    p.text(&sub, (w - sw) / 2.0, y, sw, sh + 2.0);
    y += sh + 18.0;
    if scr.retry {
        let t = Text::new("Try again", 12.5, Rgba::hex(0xffffff)).w(600);
        let bw = p.measure(&t) + 46.0;
        let bx = (w - bw) / 2.0;
        p.fill(bx, y, bw, 32.0, 16.0, Rgba::rgba(255, 255, 255, if hover { 0.17 } else { 0.1 }));
        p.icon('\u{E72C}', bx + 18.0, y + 16.0, 12.0, Rgba::hex(0xffffff));
        p.text_mid(&t, bx + 30.0, y + 16.0, bw - 30.0);
    }
}

/// The connecting spinner (36x36): a faint track and a quarter arc; the compositor turns it (no CPU per frame).
pub fn spinner(p: &Painter) {
    use windows::Win32::Graphics::Direct2D::Common::*;
    use windows::Win32::Graphics::Direct2D::*;
    p.ring(4.0, 4.0, 28.0, 28.0, 14.0, 2.5, Rgba::rgba(255, 255, 255, 0.12));
    let b: ID2D1Brush = p.brush(ACCENT).into();
    let geo = p.path_geo(|s| unsafe {
        s.BeginFigure(pt(18.0, 4.0), D2D1_FIGURE_BEGIN_HOLLOW);
        s.AddArc(&D2D1_ARC_SEGMENT {
            point: pt(32.0, 18.0),
            size: D2D_SIZE_F { width: 14.0, height: 14.0 },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        s.EndFigure(D2D1_FIGURE_END_OPEN);
    });
    unsafe {
        let props = D2D1_STROKE_STYLE_PROPERTIES1 { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, ..Default::default() };
        let style = p.g.d2d_factory.CreateStrokeStyle(&props, None).ok().and_then(|s| windows::core::Interface::cast::<ID2D1StrokeStyle>(&s).ok());
        p.dc.DrawGeometry(&geo, &b, 2.5, style.as_ref());
    }
}
