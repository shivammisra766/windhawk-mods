//! The wings: one drum of glass tiles (pinned first, then A-Z with letter tiles). Geometry ported 1:1 from
//! the prototype (mixa.js layout/paintFlow/railSync) so the native drum lands where the CSS one did.
use std::collections::HashMap;

use super::gfx::*;
use super::math::M4;
use super::model::Model;

pub const R: f32 = 640.0; // wing cylinder radius
pub const CY: f32 = 312.0; // drum centre from the shape's top (the phone's middle)
pub const F: f32 = 160.0;
pub const FE: f32 = 262.0;
pub const FB: f32 = 178.0;
pub const FEB: f32 = 338.0;
pub const TOPV: f32 = -F + 44.0;
pub const BOTV: f32 = F - 44.0;
pub const GAP: f32 = 8.0;
pub const PAD: f32 = 22.0; // tile surfaces are padded so hover glow / focus ring fit

#[derive(Clone, Copy)]
pub struct TileSpec { pub w: f32, pub h: f32, pub phi: f32, pub step: f32 }
pub const PIN: TileSpec = TileSpec { w: 104.0, h: 100.0, phi: 19.6, step: 10.2 };
pub const LIB: TileSpec = TileSpec { w: 84.0, h: 92.0, phi: 17.8, step: 8.1 };
const LIB_PER: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub enum CellKind { App(usize), Chip(char, usize) }
#[derive(Clone, Debug)]
pub struct Cell { pub kind: CellKind, pub k: usize, pub phi: f32 }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowKind { Pin, Head, Lib }
#[derive(Clone, Debug)]
pub struct Row { pub kind: RowKind, pub h: f32, pub cells: Vec<Cell>, pub pos: f32, pub l: char }

pub struct Layout {
    pub rows: Vec<Row>,
    pub chip_row: HashMap<char, usize>,
    pub lib_top: usize,
    pub max: f32,
    pub lib_y: f32,
    pub letters: Vec<char>, // letters present
}

impl Layout {
    /// Whether the rail's first button reads "All N" (at the pinned top) or "Top" (inside the library).
    pub fn at_top(&self, ty: f32) -> bool { if self.lib_y <= 0.0 { ty < 1.0 } else { ty < self.lib_y - 40.0 } }
}

impl Row {
    pub fn spec(&self) -> TileSpec { if self.kind == RowKind::Pin { PIN } else { LIB } }
}

pub fn layout(m: &Model) -> Layout {
    let mut rows: Vec<Row> = Vec::new();
    let pinned: Vec<usize> = m.pinned.iter().filter_map(|id| m.by_id(id)).collect();
    let half = pinned.len().div_ceil(2);
    let sides = [&pinned[..half], &pinned[half..]];
    // no pins (first run): no empty "pinned" rows, the drum starts with the library
    let pr = sides[0].len().max(sides[1].len()).div_ceil(3);
    for r in 0..pr {
        let mut cells = Vec::new();
        for (s, names) in sides.iter().enumerate() {
            let cols = names.len().div_ceil(pr);
            for c in 0..cols {
                let Some(&a) = names.get(c * pr + r) else { continue };
                let k = if s == 0 { cols - 1 - c } else { c };
                let sign = if s == 0 { -1.0 } else { 1.0 };
                cells.push(Cell { kind: CellKind::App(a), k, phi: (PIN.phi + k as f32 * PIN.step) * sign });
            }
        }
        rows.push(Row { kind: RowKind::Pin, h: PIN.h, cells, pos: 0.0, l: ' ' });
    }
    rows.push(Row { kind: RowKind::Head, h: 40.0, cells: vec![], pos: 0.0, l: ' ' });
    let mut seq: Vec<(CellKind, char)> = Vec::new();
    let groups = m.groups();
    for (l, v) in &groups {
        seq.push((CellKind::Chip(*l, v.len()), *l));
        for &a in v {
            seq.push((CellKind::App(a), *l));
        }
    }
    let mut i = 0;
    while i < seq.len() {
        let chunk = &seq[i..(i + LIB_PER * 2).min(seq.len())];
        let cells = chunk
            .iter()
            .enumerate()
            .map(|(j, (kind, _))| {
                let left = j < LIB_PER;
                let k = if left { LIB_PER - 1 - j } else { j - LIB_PER };
                Cell { kind: kind.clone(), k, phi: (LIB.phi + k as f32 * LIB.step) * if left { -1.0 } else { 1.0 } }
            })
            .collect();
        rows.push(Row { kind: RowKind::Lib, h: LIB.h, cells, pos: 0.0, l: seq[i].1 });
        i += LIB_PER * 2;
    }
    let mut p = 0.0;
    for i in 1..rows.len() {
        let head = rows[i].kind == RowKind::Head || rows[i - 1].kind == RowKind::Head;
        p += (rows[i - 1].h + rows[i].h) / 2.0 + if head { 14.0 } else { GAP };
        rows[i].pos = p;
    }
    let mid = if pr == 0 {
        rows[0].pos - (TOPV - 10.0) // the "All apps" header sits near the top of the flat band
    } else {
        rows[(pr - 1) / 2].pos + if pr % 2 == 1 { 0.0 } else { (PIN.h + GAP) / 2.0 }
    };
    for r in rows.iter_mut() {
        r.pos -= mid;
    }
    let mut chip_row = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        for c in &r.cells {
            if let CellKind::Chip(l, _) = c.kind {
                chip_row.insert(l, i);
            }
        }
    }
    let lib_top = rows.iter().position(|r| r.kind == RowKind::Head).unwrap();
    let max = (rows.last().unwrap().pos - BOTV).max(0.0);
    let lib_y = if pr == 0 { 0.0 } else { rows[lib_top].pos - TOPV + 20.0 };
    Layout { letters: groups.iter().map(|g| g.0).collect(), rows, chip_row, lib_top, max, lib_y }
}

/// CSS `translate3d(R sin, 0, R(1-cos)) rotateY(-phi)` for a tile on the cylinder.
pub fn place(phi: f32) -> M4 {
    let r = phi.to_radians();
    M4::t(R * r.sin(), 0.0, R * (1.0 - r.cos())) * M4::ry(-phi)
}

/// A row's transform and opacity at drum scroll `y` (None = hidden).
pub fn row_paint(pos: f32, y: f32) -> Option<(M4, f32)> {
    let v = pos - y;
    let a = v.abs();
    if a > (if v > 0.0 { FEB } else { FE }) + 40.0 {
        return None;
    }
    let (mut yy, mut z, mut rot, mut o) = (v, 0.0, 0.0, 1.0);
    let f = if v > 0.0 { FB } else { F };
    let fe = if v > 0.0 { FEB } else { FE };
    if a > f {
        let d = a - f;
        let s = v.signum();
        yy = s * (f + d * 0.98);
        z = -d * 0.9;
        rot = -s * (d * 0.18).min(24.0);
        let t = ((a - f) / (fe - f)).min(1.0);
        o = 1.0 - t * t * (3.0 - 2.0 * t);
    }
    Some(((M4::t(0.0, yy, z) * M4::rx(rot)).about(0.0, 0.0, -40.0), o))
}

/// Rows the pointer and the arrow keys may use (judged at the scroll target, like the prototype's gate()).
pub fn row_live(pos: f32, ty: f32) -> bool {
    let dv = pos - ty;
    dv > -F - 30.0 && dv < FB + 20.0
}

/// The letter the rail lights (prototype railSync).
pub fn rail_letter(l: &Layout, y: f32, jump: Option<char>) -> Option<char> {
    if jump.is_some() {
        return jump;
    }
    if y <= 1.0 {
        return None;
    }
    let at_end = y >= l.max - 1.0;
    let mut cur: Option<char> = None;
    for r in &l.rows[l.lib_top + 1..] {
        let v = r.pos - y;
        if at_end {
            if v < F {
                let mut c = cur.unwrap_or(r.l);
                for cell in &r.cells {
                    if let CellKind::Chip(ch, _) = cell.kind {
                        c = ch;
                    }
                }
                cur = Some(c);
            }
        } else if v >= TOPV - (r.h + GAP) / 2.0 {
            cur = Some(r.l);
            break;
        }
    }
    cur
}

// ---------- drawing ----------

pub fn draw_glass(p: &Painter, w: f32, h: f32, r: f32, top: (f32, f32, f32, f32), bot: (f32, f32, f32, f32), hi: f32, ring: Rgba) {
    let b = p.css_linear(PAD, PAD, w, h, 165.0, &[(0.0, Rgba(top.0, top.1, top.2, top.3)), (1.0, Rgba(bot.0, bot.1, bot.2, bot.3))]);
    p.rrect(PAD, PAD, w, h, r, &b);
    // inset 0 1px 0 highlight without a layer: a hairline ring lit only along its top
    let lit = p.linear(0.0, PAD, 0.0, PAD + 2.0, &[(0.0, Rgba(1.0, 1.0, 1.0, hi)), (0.5, Rgba(1.0, 1.0, 1.0, hi * 0.6)), (1.0, Rgba(1.0, 1.0, 1.0, 0.0))]);
    unsafe {
        let rr = windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT { rect: rect(PAD + 0.5, PAD + 0.5, w - 1.0, h - 1.0), radiusX: r - 0.5, radiusY: r - 0.5 };
        p.dc.DrawRoundedRectangle(&rr, &lit, 1.0, None);
    }
    p.ring(PAD, PAD, w, h, r, 1.0, ring);
}

fn c(r: u8, g: u8, b: u8, a: f32) -> (f32, f32, f32, f32) { (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a) }

pub type IconRef<'a> = Option<(&'a windows::Win32::Graphics::Direct2D::ID2D1Bitmap1, windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F)>;
pub fn draw_tile(p: &Painter, pin: bool, name: &str, icon: IconRef, icon_px: f32) {
    let s = if pin { PIN } else { LIB };
    let r = if pin { 16.0 } else { 14.0 };
    draw_glass(p, s.w, s.h, r, c(150, 166, 255, 0.13), c(90, 106, 226, 0.045), 0.14, Rgba::rgba(170, 184, 255, 0.11));
    let (isz, top, gap, fs, lh) = if pin { (40.0, 13.0, 8.0, 12.5, 1.25) } else { (32.0, 12.0, 6.0, 12.0, 1.22) };
    let ix = PAD + (s.w - isz) / 2.0;
    let iy = PAD + top;
    match icon {
        Some((b, src)) => {
            // whole device pixels: draw the bitmap at its native size centred in the icon box
            let d = icon_px.min(isz);
            p.bitmap_part(b, src, ix + (isz - d) / 2.0, iy + (isz - d) / 2.0, d, d);
        }
        None => {
            let bg = p.css_linear(ix, iy, isz, isz, 135.0, &[(0.0, Rgba::hex(0x7d8cff)), (1.0, Rgba::hex(0x4a3fb6))]);
            p.rrect(ix, iy, isz, isz, isz * 0.28, &bg);
            let ch: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            p.text_mid(&Text::new(&ch, isz * 0.45, Rgba::hex(0xffffff)).w(700).center(), ix, iy + isz / 2.0, isz);
        }
    }
    let side = if pin { 6.0 } else { 4.0 };
    let ly = iy + isz + gap;
    let bh = if p.g.text_scale > 1.0 { PAD + s.h - ly - 3.0 } else { fs * lh * 2.0 + 2.0 };
    p.text(&Text::new(name, fs, Rgba::hex(0xe6e9fb)).center().lines(2, fs * lh), PAD + side, ly, s.w - side * 2.0, bh);
}

pub fn draw_chip(p: &Painter, l: char, n: usize) {
    draw_glass(p, LIB.w, LIB.h, 14.0, c(120, 136, 255, 0.3), c(80, 96, 230, 0.12), 0.24, Rgba::rgba(170, 184, 255, 0.28));
    let ls = l.to_string();
    let sub = format!("{n} app{}", if n > 1 { "s" } else { "" });
    let cy = PAD + LIB.h / 2.0;
    p.text_mid(&Text::new(&ls, 34.0, Rgba::hex(0xffffff)).display().w(600).center(), PAD, cy - 9.0, LIB.w);
    p.text_mid(&Text::new(&sub, 12.0, Rgba::hex(0xd6dbf5)).center(), PAD, cy + 18.0, LIB.w);
}

/// Hover layer drawn over a tile (the difference between the rest and hover looks) plus its outer glow.
pub fn draw_hover(p: &Painter, w: f32, h: f32, r: f32) {
    p.shadow(PAD, PAD, w, h, r, 0.0, 14.0, 26.0, -10.0, Rgba::rgba(84, 104, 255, 0.55));
    draw_glass(p, w, h, r, c(150, 168, 255, 0.14), c(100, 120, 240, 0.08), 0.12, Rgba::rgba(190, 202, 255, 0.34));
}
pub fn draw_focus(p: &Painter, w: f32, h: f32, r: f32) {
    p.shadow(PAD, PAD, w, h, r, 0.0, 14.0, 26.0, -10.0, Rgba::rgba(84, 104, 255, 0.6));
    p.ring(PAD, PAD, w, h, r, 2.0, Rgba::hex(0xdfe5ff));
}
/// The chip's "hit" flash after a rail jump (white ring + glow, fades out).
pub fn draw_hit(p: &Painter) {
    p.shadow(PAD, PAD, LIB.w, LIB.h, 14.0, 0.0, 16.0, 34.0, -6.0, Rgba::rgba(120, 138, 255, 0.7));
    p.ring(PAD, PAD, LIB.w, LIB.h, 14.0, 2.0, Rgba::hex(0xffffff));
}

/// "All apps" / "111 apps, A to Z" header (300 x 40).
pub fn draw_head(p: &Painter, text: &str, big: bool) {
    let t = if big { Text::new(text, 17.0, Rgba::hex(0xffffff)).display().w(600) } else { Text::new(text, 13.0, Rgba::hex(0xc7cdee)) };
    let tw = p.measure(&t);
    let x0 = (300.0 - tw) / 2.0;
    p.text_mid(&t, x0, 20.0, tw + 2.0);
    let line = |a: f32, b: f32| {
        let br = p.linear(a, 0.0, b, 0.0, &[(0.0, Rgba::rgba(170, 184, 255, 0.0)), (0.5, Rgba::rgba(170, 184, 255, 0.3)), (1.0, Rgba::rgba(170, 184, 255, 0.0))]);
        p.rrect(a, 19.5, b - a, 1.0, 0.0, &br);
    };
    line(0.0, x0 - 12.0);
    line(x0 + tw + 12.0, 300.0);
}
