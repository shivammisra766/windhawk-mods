//! The drag engine, ported 1:1 from `_overlay.js` (one frame loop that only runs while something moves):
//!   1. drag the phone out of Start: a liquid neck from the socket to the phone, snaps (spring recoil) when far / out
//!      of Start / reaching the island; dropping back on Start cancels (the neck pulls the phone home);
//!   2. the floating or hung phone by its grip: a short pull springs back into the island, a long one tears free;
//!      a floating phone dropped in the magnet zone docks (hangs from the top edge).
//! Everything is in ML (monitor logical px). Side effects for the App are queued in `Float::events`.
use super::liquid::{self, clamp01, ease_out, lerp, p, Shape, P, R};
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { Press, Out, Pull, Move, Settle }

#[derive(Clone, Copy, Debug)]
pub struct Blob { pub r: R, pub rad: f32 }

#[derive(Clone, Copy, Debug)]
pub struct Neck { pub a: P, pub b: P, pub ta: Option<P>, pub tb: Option<P>, pub d: f32, pub pull: f32, pub blob: Option<Blob>, pub ha: f32, pub hm: f32, pub hb: f32 }

#[derive(Clone, Copy, Debug)]
pub struct Snap { pub t0: f64, pub n: Neck, pub bo: P }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Each { None, CancelOut, Dock, PullBack(f32) }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Done { Cancel, Settle }

#[derive(Clone, Copy, Debug)]
pub struct Tween { pub from: [f32; 4], pub to: [f32; 4], pub t0: f64, pub dur: f64, pub each: Each, pub done: Done }

#[derive(Clone, Debug)]
pub struct Drag {
    pub kind: Kind,
    pub sx: f32,
    pub sy: f32,
    pub last: f64,
    pub ox: f32,
    pub oy: f32,
    pub magnet: bool,
    pub unhung: bool,
    pub src: R,
    pub panel: R,
    pub full: bool,
    pub prev: Option<(bool, i32, i32)>,
    pub attached: bool,
    pub ever: bool,
    pub snap: Option<Snap>,
    pub tw: Option<Tween>,
}

fn new_drag(kind: Kind, sx: f32, sy: f32) -> Drag {
    Drag {
        kind, sx, sy, last: 0.0, ox: 0.0, oy: 0.0, magnet: false, unhung: false, src: R::default(), panel: R::default(), full: false, prev: None,
        attached: false, ever: false, snap: None, tw: None,
    }
}

impl Float {
    // ------------------------------------------------------------ 1. out of Start

    /// The pointer went down on Start's phone body at (sx, sy) and moved > 10 px: the phone leaves Start.
    /// `src` = the phone's rect on screen, `panel` = Start's shape (both ML).
    pub fn begin_out(&mut self, src: R, panel: R, sx: f32, sy: f32) {
        let prev = self.open.then_some((self.s.hung, self.s.x, self.s.y));
        self.s.hung = false;
        self.hung_vis = false;
        self.open = true;
        let mut d = new_drag(Kind::Out, sx, sy);
        d.src = src;
        d.panel = panel;
        d.prev = prev;
        d.attached = true;
        self.d = Some(d);
        let l = self.lay();
        let (w, h) = (l.w, l.h);
        // hold the phone at the same relative spot it was grabbed on the source
        let rx = clamp01((sx - src.left) / src.width);
        let ry = clamp01((sy - src.top) / src.height);
        self.v.ox = w * lerp(0.2, 0.8, rx);
        self.v.oy = (h * lerp(0.05, 0.5, ry)).min(140.0);
        self.v.op = 1.0;
        self.v.wob = 0.0;
        if self.liquid() {
            self.v.s = (src.width / w).max(src.height / h).clamp(0.3, 1.0);
            self.v.px = sx - self.v.ox;
            self.v.py = sy - self.v.oy;
        } else {
            self.v.s = 1.0;
            self.v.px = self.ptr.x - self.v.ox;
            self.v.py = self.ptr.y - self.v.oy;
        }
        self.goo_op = 1.0;
    }

    fn near_source(&self, x: f32, y: f32) -> bool {
        let Some(d) = &self.d else { return false };
        let r = d.src;
        x > r.left - 40.0 && x < r.right() + 40.0 && y > r.top - 40.0 && y < r.bottom() + 40.0
    }
    /// Where dropping cancels.
    fn inside_start(&self, x: f32, y: f32) -> bool {
        if self.near_source(x, y) {
            return true;
        }
        let Some(d) = &self.d else { return false };
        !d.full && d.panel.contains(x, y)
    }

    /// The vacated socket drains toward the phone and stretches into a neck that thins with distance.
    pub fn out_neck(&self, back: f32) -> Neck {
        let d = self.d.as_ref().unwrap();
        let r = d.src;
        let v = self.vrect();
        let pc = p(v.left + v.width / 2.0, v.top + v.height / 2.0);
        let gx = (r.left - v.right()).max(v.left - r.right()).max(0.0);
        let gy = (r.top - v.bottom()).max(v.top - r.bottom()).max(0.0);
        let pull = clamp01(gx.hypot(gy) / SNAP) * (1.0 - back);
        let e = ease_out(clamp01(0.65 * pull + 0.35 * (self.ptr.x - d.sx).hypot(self.ptr.y - d.sy) / 420.0) * (1.0 - back));
        let a0 = liquid::edge(&r, pc.x, pc.y, 18.0);
        let ha = lerp(44.0, 20.0, pull).min(r.width / 2.0).min(r.height / 2.0);
        let blob = Blob {
            r: R { left: lerp(r.left, a0.x - ha, e), top: lerp(r.top, a0.y - ha, e), width: lerp(r.width, 2.0 * ha, e), height: lerp(r.height, 2.0 * ha, e) },
            rad: r.width.min(r.height) / 2.0 * lerp(0.2, 1.0, e),
        };
        let br = blob.r;
        let (a, ta) = liquid::edge_r(&br, pc.x, pc.y, 2.0, blob.rad.min(br.width / 2.0 - 1.0).min(br.height / 2.0 - 1.0));
        let (b, tb) = liquid::edge_r(&v, a.x, a.y, 4.0, 46.0 * self.v.s);
        let dd = (b.x - a.x).hypot(b.y - a.y);
        let t = pull;
        Neck { a, b, ta: Some(ta), tb: Some(tb), d: dd, pull, blob: Some(blob), ha, hm: lerp(26.0, 4.5, t.powf(0.8)), hb: lerp(54.0, 30.0, t) }
    }
    fn neck_shape(n: &Neck) -> Shape { liquid::neck(n.a, n.b, n.ha, n.hm, n.hb, n.ta, n.tb) }

    fn frame_out(&mut self, now: f64, k: f32) {
        let (ox, oy) = (self.v.ox, self.v.oy);
        let (mut gx, mut gy) = (self.ptr.x - ox, self.ptr.y - oy);
        if self.d.as_ref().unwrap().magnet {
            let dp = self.dock_pos();
            gx = lerp(gx, dp.x, 0.6);
            gy = lerp(gy, dp.y, 0.6);
        }
        if self.liquid() {
            self.v.px += (gx - self.v.px) * k;
            self.v.py += (gy - self.v.py) * k;
            self.v.s += (1.0 - self.v.s) * (k * 1.4).min(1.0);
        } else {
            self.v.px = gx;
            self.v.py = gy;
        }
        let n = self.out_neck(0.0);
        let (px, py) = (self.ptr.x, self.ptr.y);
        let zone = self.in_zone(px, py);
        let near = self.near_source(px, py);
        let inside = self.inside_start(px, py);
        let d = self.d.as_ref().unwrap();
        let (attached, full) = (d.attached, d.full);
        // the neck snaps and the phone flies free: far from its socket, out of Start, or reaching the island
        if attached && (n.pull >= 1.0 || (!full && !inside) || (zone && !near)) {
            self.snap_now(now, n);
        } else if !attached && !zone && near && n.pull < 0.5 {
            let d = self.d.as_mut().unwrap();
            d.attached = true; // brought home: it re-attaches
            d.snap = None;
        }
        let d = self.d.as_mut().unwrap();
        d.magnet = d.ever && !d.attached && zone;
        let (magnet, attached) = (d.magnet, d.attached);
        self.magnet_preview(magnet);
        if !self.liquid() {
            return;
        }
        if attached {
            self.n[0] = Self::neck_shape(&n);
            self.pud_r = n.blob.map(|b| (b.r, b.rad));
        } else if magnet {
            self.n[0] = self.top_neck(0.4);
        } else {
            self.n[0].clear();
        }
        self.draw_snap(now);
    }

    fn snap_now(&mut self, now: f64, n: Neck) {
        let liquid = self.liquid();
        let v = self.vrect();
        let d = self.d.as_mut().unwrap();
        d.attached = false;
        d.ever = true;
        if liquid {
            d.snap = Some(Snap { t0: now, n, bo: p(n.b.x - v.left, n.b.y - v.top) });
            self.v.wob = now;
        }
        self.n[0].clear();
    }

    /// Both halves of a snapped neck recoil into their bodies with a small spring.
    fn draw_snap(&mut self, now: f64) {
        let Some(d) = self.d.as_ref() else { return };
        let Some(s) = d.snap else {
            self.n[1].clear();
            self.n[2].clear();
            if !d.attached {
                self.pud_r = None;
            }
            return;
        };
        let e = clamp01(((now - s.t0) / 300.0) as f32);
        let q = 1.0 - ease_out(e);
        let n = s.n;
        let nd = if n.d == 0.0 { 1.0 } else { n.d };
        let (ux, uy) = ((n.b.x - n.a.x) / nd, (n.b.y - n.a.y) / nd);
        let v = self.vrect();
        let b = p(v.left + s.bo.x, v.top + s.bo.y);
        let spring = 1.0 + 0.18 * (e * std::f32::consts::PI).sin() * (1.0 - e); // a short overshoot as each half recoils
        self.n[1] = liquid::tongue(n.a, ux, uy, n.d * 0.45 * q * spring, n.ha * (0.5 + 0.5 * q));
        self.n[2] = liquid::tongue(b, -ux, -uy, n.d * 0.32 * q * spring, n.hb * (0.55 + 0.45 * q));
        self.pud_r = n.blob.map(|bl| {
            let (w, h) = (bl.r.width * q, bl.r.height * q);
            (R { left: bl.r.left + (bl.r.width - w) / 2.0, top: bl.r.top + (bl.r.height - h) / 2.0, width: w, height: h }, bl.rad * q)
        });
        if q <= 0.01 {
            self.pud_r = None;
        }
        if e >= 1.0 {
            self.d.as_mut().unwrap().snap = None;
            self.n[1].clear();
            self.n[2].clear();
            self.pud_r = None;
        }
    }

    fn end_out(&mut self) {
        self.magnet_preview(false);
        let now = self.now();
        let d = self.d.as_ref().unwrap();
        if d.magnet {
            self.events.push(Ev::Unvacate);
            self.events.push(Ev::CloseStart);
            self.settle_to(true);
            return;
        }
        let (px, py) = (self.ptr.x, self.ptr.y);
        if !d.attached || !self.inside_start(px, py) {
            // free: it stays where it was dropped (a still-attached neck snaps now)
            if self.d.as_ref().unwrap().attached {
                let n = self.out_neck(0.0);
                self.snap_now(now, n);
            }
            self.events.push(Ev::Unvacate);
            self.events.push(Ev::CloseStart);
            let v = self.vrect();
            let l = self.lay();
            self.s.hung = false;
            let q = self.clamp_xy(v.left + (v.width - l.w) / 2.0, v.top);
            self.set_pos(q);
            self.settle_to(false);
            return;
        }
        // dropped back on Start: the neck pulls the phone home and the socket fills again
        if !self.liquid() {
            return self.finish_cancel();
        }
        let r = d.src;
        let l = self.lay();
        let s1 = (r.width / l.w).min(r.height / l.h).max(0.2);
        let to = [r.left + r.width / 2.0 - self.v.ox, r.top + r.height * 0.4 - self.v.oy, s1, self.v.op];
        self.tween(to, 280.0, Each::CancelOut, Done::Cancel);
    }

    fn finish_cancel(&mut self) {
        let prev = self.d.as_ref().and_then(|d| d.prev);
        self.events.push(Ev::Unvacate);
        self.d = None;
        self.clear_goo();
        match prev {
            Some((hung, x, y)) => {
                self.s.hung = hung;
                self.s.x = x;
                self.s.y = y;
                self.hung_vis = hung;
                self.rest();
                self.events.push(Ev::Settled);
            }
            None => self.events.push(Ev::Close),
        }
    }

    // ------------------------------------------------------------ settle

    fn tween(&mut self, to: [f32; 4], dur: f64, each: Each, done: Done) {
        let from = [self.v.px, self.v.py, self.v.s, self.v.op];
        let now = self.now();
        let d = self.d.get_or_insert_with(|| new_drag(Kind::Settle, 0.0, 0.0));
        d.kind = Kind::Settle;
        d.tw = Some(Tween { from, to, t0: now, dur, each, done });
    }
    fn frame_settle(&mut self, now: f64) {
        let t = self.d.as_ref().unwrap().tw.unwrap();
        let e = clamp01(((now - t.t0) / t.dur) as f32);
        let q = ease_out(e);
        self.v.px = lerp(t.from[0], t.to[0], q);
        self.v.py = lerp(t.from[1], t.to[1], q);
        self.v.s = lerp(t.from[2], t.to[2], q);
        self.v.op = lerp(t.from[3], t.to[3], q);
        match t.each {
            Each::None => {}
            Each::CancelOut => {
                let n = self.out_neck(e);
                self.n[0] = Self::neck_shape(&n);
                self.pud_r = n.blob.map(|b| (b.r, b.rad));
                self.v.op = if e < 0.55 { 1.0 } else { (1.0 - (e - 0.55) / 0.45).max(0.0) };
                self.goo_op = if e < 0.7 { 1.0 } else { (1.0 - (e - 0.7) / 0.3).max(0.0) };
            }
            Each::Dock => {
                self.n[0] = self.top_neck(clamp01(0.8 - e));
                if e > 0.85 {
                    self.hung_vis = true;
                }
            }
            Each::PullBack(dy) => {
                let tt = clamp01((self.v.py - dy) / PULL);
                self.n[0] = self.top_neck(tt);
                if e > 0.9 {
                    self.hung_vis = true;
                }
            }
        }
        if self.d.as_ref().map(|d| d.snap.is_some()).unwrap_or(false) {
            self.draw_snap(now);
        }
        if e >= 1.0 {
            match t.done {
                Done::Cancel => self.finish_cancel(),
                Done::Settle => self.finish_settle(),
            }
        }
    }
    fn reorigin(&mut self) {
        let v = self.vrect();
        let l = self.lay();
        self.v.ox = l.w / 2.0;
        self.v.oy = 0.0;
        self.v.px = v.left + v.width / 2.0 - self.v.ox;
        self.v.py = v.top;
    }
    fn settle_to(&mut self, dock: bool) {
        self.reorigin();
        if dock {
            self.s.hung = true;
            let dp = self.dock_pos();
            if !self.liquid() {
                return self.finish_settle();
            }
            self.tween([dp.x, dp.y, 1.0, 1.0], 300.0, Each::Dock, Done::Settle);
        } else {
            if !self.liquid() {
                return self.finish_settle();
            }
            let q = self.rest_pos();
            self.tween([q.x, q.y, 1.0, 1.0], 300.0, Each::None, Done::Settle);
        }
    }
    fn finish_settle(&mut self) {
        self.d = None;
        self.clear_goo();
        self.v.wob = 0.0;
        self.hung_vis = self.s.hung;
        self.rest();
        self.events.push(Ev::Save);
        self.events.push(Ev::Settled);
    }
    /// At rest: unscaled, opaque, hung at the dock or where it was left.
    pub fn rest(&mut self) {
        let l = self.lay();
        self.v.s = 1.0;
        self.v.op = 1.0;
        self.v.ox = l.w / 2.0;
        self.v.oy = 0.0;
        let q = self.rest_pos();
        if !self.s.hung {
            self.set_pos(q);
        }
        self.v.px = q.x;
        self.v.py = q.y;
    }
    pub fn clear_goo(&mut self) {
        for n in self.n.iter_mut() {
            n.clear();
        }
        self.mag.clear();
        self.pud_r = None;
        self.goo_op = 1.0;
        self.magnet_want = Some(false);
    }

    // ------------------------------------------------------------ the island reaching down

    fn magnet_preview(&mut self, on: bool) {
        self.magnet_want = Some(on);
        if !on {
            self.mag.clear();
            return;
        }
        let dp = self.dock_pos();
        let l = self.lay();
        self.mag = liquid::silhouette(dp.x, l.w, l.h, FIL);
    }
    /// A neck from the top edge (under the island) to the phone's top.
    fn top_neck(&mut self, t: f32) -> Shape {
        let r = self.isl_rect();
        let v = self.vrect();
        let w = v.width / 2.0;
        let a = p(r.left + r.width / 2.0, -6.0);
        let b = p(v.left + w, v.top + 26.0 * self.v.s);
        let hh = Some(p(1.0, 0.0));
        liquid::neck(a, b, lerp(w + FIL, 34.0, t), lerp(w * 0.98, 7.0, t.powf(0.7)), lerp(w, 38.0, t), hh, hh)
    }

    // ------------------------------------------------------------ 2. by the grip

    /// Pointer down on the grip at ML point q.
    pub fn grip_down(&mut self, q: P) {
        if self.d.is_some() {
            return;
        }
        self.ptr = q;
        let mut d = new_drag(if self.s.hung { Kind::Pull } else { Kind::Move }, q.x, q.y);
        d.ox = q.x - self.v.px;
        d.oy = q.y - self.v.py;
        self.d = Some(d);
    }
    fn frame_pull(&mut self, now: f64) {
        let d0 = self.dock_pos();
        let d = self.d.as_ref().unwrap();
        let dy = (self.ptr.y - d.sy).max(0.0);
        let dx = self.ptr.x - d.sx;
        let t = clamp01(dy / PULL);
        let liquid = self.liquid();
        if dy > 3.0 {
            self.d.as_mut().unwrap().unhung = true; // the liquid neck takes over from the fillets
            self.hung_vis = false;
        }
        self.v.px = d0.x + dx * if liquid { 0.2 + 0.6 * t } else { 1.0 };
        self.v.py = d0.y + dy * if liquid { 0.92 } else { 1.0 };
        if liquid && dy > 3.0 {
            self.n[0] = self.top_neck(t);
        } else {
            self.n[0].clear();
        }
        if dy >= PULL {
            // tears free: the bar's island comes back and the phone floats under the pointer
            self.s.hung = false;
            self.hung_vis = false;
            if liquid {
                let r = self.isl_rect();
                let v = self.vrect();
                let a = p(r.left + r.width / 2.0, -6.0);
                let b = p(v.left + v.width / 2.0, v.top + 26.0);
                let n = Neck { a, b, ta: None, tb: None, d: (b.x - a.x).hypot(b.y - a.y), pull: 1.0, blob: None, ha: 34.0, hm: 7.0, hb: 38.0 };
                self.d.as_mut().unwrap().snap = Some(Snap { t0: now, n, bo: p(v.width / 2.0, 26.0) });
                self.v.wob = now;
            }
            self.n[0].clear();
            let (px, py) = (self.v.px, self.v.py);
            let d = self.d.as_mut().unwrap();
            d.kind = Kind::Move;
            d.ox = self.ptr.x - px;
            d.oy = self.ptr.y - py;
            self.events.push(Ev::BarChanged);
        }
    }
    fn frame_move(&mut self, now: f64, k: f32) {
        let d = self.d.as_ref().unwrap();
        let (mut tx, mut ty) = (self.ptr.x - d.ox, self.ptr.y - d.oy);
        let moved = (self.ptr.x - d.sx).hypot(self.ptr.y - d.sy) > 6.0;
        let magnet = self.in_zone(self.ptr.x, self.ptr.y) && moved;
        self.d.as_mut().unwrap().magnet = magnet;
        if magnet {
            let dp = self.dock_pos();
            tx = lerp(tx, dp.x, 0.6);
            ty = lerp(ty, dp.y, 0.6);
        }
        if self.liquid() && magnet {
            self.v.px += (tx - self.v.px) * k;
            self.v.py += (ty - self.v.py) * k;
        } else {
            self.v.px = tx;
            self.v.py = ty;
        }
        self.magnet_preview(magnet);
        if self.liquid() {
            if magnet {
                self.n[0] = self.top_neck(0.4);
            } else {
                self.n[0].clear();
            }
            self.draw_snap(now);
        }
    }
    fn end_grip(&mut self) {
        self.magnet_preview(false);
        let d = self.d.as_ref().unwrap();
        if d.kind == Kind::Pull {
            // released before tearing free: springs back into the island
            if !self.liquid() {
                return self.finish_settle();
            }
            let dp = self.dock_pos();
            self.tween([dp.x, dp.y, 1.0, 1.0], 240.0, Each::PullBack(dp.y), Done::Settle);
            return;
        }
        if d.magnet {
            return self.settle_to(true);
        }
        let had_snap = d.snap.is_some();
        self.s.hung = false;
        let q = self.clamp_xy(self.v.px, self.v.py);
        self.set_pos(q);
        if !self.liquid() || ((q.x - self.v.px).abs() < 1.0 && (q.y - self.v.py).abs() < 1.0 && !had_snap) {
            return self.finish_settle();
        }
        self.tween([q.x, q.y, 1.0, 1.0], 200.0, Each::None, Done::Settle);
    }

    // ------------------------------------------------------------ pointer + frame

    /// One animation frame. Returns true while something still moves.
    pub fn frame(&mut self, now: f64) -> bool {
        let Some(d) = self.d.as_mut() else { return self.v.wob != 0.0 && now - self.v.wob < 700.0 };
        if d.kind == Kind::Press {
            return false;
        }
        let dt = if d.last > 0.0 { (now - d.last).min(48.0) } else { 16.0 };
        d.last = now;
        let k = 1.0 - (-(dt as f32) / 45.0).exp(); // pointer-follow smoothing
        match d.kind {
            Kind::Out => self.frame_out(now, k),
            Kind::Pull => self.frame_pull(now),
            Kind::Move => self.frame_move(now, k),
            Kind::Settle => self.frame_settle(now),
            Kind::Press => {}
        }
        self.d.is_some() || (self.v.wob != 0.0 && now - self.v.wob < 700.0)
    }

    pub fn pointer_move(&mut self, q: P) { self.ptr = q; }

    /// Pointer up (or cancelled): take the last position, then end the drag.
    pub fn release(&mut self, q: Option<P>) {
        let Some(d) = &self.d else { return };
        if d.kind == Kind::Settle {
            return;
        }
        if let Some(q) = q {
            self.ptr = q;
        }
        let now = self.now();
        self.frame(now);
        let Some(d) = &self.d else { return };
        match d.kind {
            Kind::Settle | Kind::Press => {}
            Kind::Out => self.end_out(),
            _ => self.end_grip(),
        }
    }
    pub fn dragging(&self) -> bool { self.d.as_ref().map(|d| d.kind != Kind::Press).unwrap_or(false) }
}
