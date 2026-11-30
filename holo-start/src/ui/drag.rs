//! Polish (R2-6b): drag to reorder the pinned tiles, and drag a library tile onto the pinned area to pin it there.
//! The pressed tile lifts out of the drum as a flat 2D "ghost" (same atlas brush, scaled up, with a shadow) that follows
//! the pointer; the pinned tiles slide (frame-stepped, eased) to the slots of the previewed order so a gap opens where
//! the tile would land. Dropping returns the new order; the caller saves it (sys::pins::save) and rebuilds the drum.
use std::time::Duration;

use windows::Foundation::TimeSpan;
use windows::UI::Composition::*;

use super::gfx::*;
use super::math::M4;
use super::model::Target;
use super::scene::{Scene, SIDE, STW};
use super::wings::{self, CellKind, RowKind, TileSpec};

/// Pointer distance (bloom px) within which a slot takes the dragged tile.
const SNAP: f32 = 96.0;
const LIFT: f32 = 1.06;

pub struct PinDrag {
    pub app: usize,
    /// Index in `m.pinned` (None = a library tile of an app that is not pinned yet).
    pub from: Option<usize>,
    /// Previewed landing index (None = not over the pinned area: nothing moves).
    pub to: Option<usize>,
    hidden: Vec<(usize, usize)>,
    ghost: SpriteVisual,
    grab: (f32, f32),
    /// Slot geometry of the previewed pinned area, by pinned index: (row pos, phi, spec).
    geo: Vec<(f32, f32, TileSpec)>,
    /// The pinned list without the dragged app.
    rest: Vec<String>,
}

/// One pinned cell sliding toward its previewed slot: [dy, phi, target dy, target phi].
pub type Slide = [f32; 4];

fn ts(ms: u64) -> TimeSpan { TimeSpan::from(Duration::from_millis(ms)) }

impl PinDrag {
    pub fn remove(&self, bloom: &ContainerVisual) {
        let _ = bloom.Children().unwrap().Remove(&self.ghost);
    }
}

impl Scene {
    /// The pinned order the drag currently previews.
    pub fn drag_order(&self) -> Option<Vec<String>> {
        let d = self.drag.as_ref()?;
        let to = d.to?;
        let mut p = d.rest.clone();
        p.insert(to.min(p.len()), self.m.apps[d.app].id.clone());
        Some(p)
    }

    /// Lift the tile `t` (pointer at bloom (x, y)). False = not draggable (chip, or a library tile while nothing is
    /// pinned: the favourites area does not exist yet).
    pub fn drag_begin(&mut self, t: &Target, x: f32, y: f32) -> bool {
        let Target::Tile(r, c) = *t else { return false };
        let Some(app) = self.app_of(t) else { return false };
        let pin_row = self.lay.rows[r].kind == RowKind::Pin;
        if !pin_row && self.m.pinned.is_empty() {
            return false;
        }
        let id = self.m.apps[app].id.clone();
        let from = self.m.pinned.iter().position(|p| *p == id);
        let rest: Vec<String> = self.m.pinned.iter().filter(|p| **p != id).cloned().collect();
        // slot geometry for rest + 1 tiles (positions depend only on the count)
        let mut full = rest.clone();
        full.push(id.clone());
        let saved = std::mem::replace(&mut self.m.pinned, full.clone());
        let lay2 = wings::layout(&self.m);
        self.m.pinned = saved;
        let mut geo = vec![(0.0, 0.0, wings::PIN); full.len()];
        for row in lay2.rows.iter().filter(|r| r.kind == RowKind::Pin) {
            for cell in &row.cells {
                if let CellKind::App(a) = cell.kind {
                    if let Some(j) = full.iter().position(|p| *p == self.m.apps[a].id) {
                        geo[j] = (row.pos, cell.phi, wings::PIN);
                    }
                }
            }
        }
        // the ghost: the tile's own atlas brush, flat, lifted
        let Some(cv) = self.rows.get(r).and_then(|rv| rv.cells.get(c)) else { return false };
        let size = cv.vis.Size().unwrap_or_default();
        let Some((cx, cy)) = self.center_of(t) else { return false };
        let g = &self.g;
        let ghost = g.comp.CreateSpriteVisual().unwrap();
        ghost.SetSize(size).unwrap();
        if let Ok(b) = cv.vis.Brush() {
            ghost.SetBrush(&b).unwrap();
            let sh = g.comp.CreateDropShadow().unwrap();
            sh.SetBlurRadius(30.0).unwrap();
            sh.SetOffset(v3(0.0, 16.0, 0.0)).unwrap();
            sh.SetColor(Rgba::rgba(6, 8, 30, 1.0).ui()).unwrap();
            sh.SetOpacity(0.7).unwrap();
            sh.SetMask(&b).unwrap();
            ghost.SetShadow(&sh).unwrap();
        }
        ghost.SetCenterPoint(v3(size.X / 2.0, size.Y / 2.0, 0.0)).unwrap();
        let (gx, gy) = (cx - size.X / 2.0, cy - size.Y / 2.0);
        ghost.SetOffset(v3(gx, gy, 0.0)).unwrap();
        if self.reduce_motion {
            ghost.SetScale(v3(LIFT, LIFT, 1.0)).unwrap();
        } else {
            let a = g.comp.CreateVector3KeyFrameAnimation().unwrap();
            a.InsertKeyFrame(0.0, v3(0.97, 0.97, 1.0)).unwrap();
            a.InsertKeyFrameWithEasingFunction(1.0, v3(LIFT, LIFT, 1.0), &g.easing).unwrap();
            a.SetDuration(ts(160)).unwrap();
            ghost.StartAnimation(&windows::core::HSTRING::from("Scale"), &a).unwrap();
        }
        self.bloom.Children().unwrap().InsertAtTop(&ghost).unwrap();
        // hide the lifted tile (and its pinned twin when a library tile of a pinned app is dragged)
        let mut hidden = vec![(r, c)];
        if !pin_row {
            for (ri, row) in self.lay.rows.iter().enumerate().filter(|(_, r)| r.kind == RowKind::Pin) {
                for (ci, cell) in row.cells.iter().enumerate() {
                    if cell.kind == CellKind::App(app) {
                        hidden.push((ri, ci));
                    }
                }
            }
            // the favourites roll back into the band so the tile can be dropped among them
            self.jump = None;
            self.scroll_to(0.0, false);
        }
        for &(ri, ci) in &hidden {
            if let Some(cv) = self.rows.get(ri).and_then(|rv| rv.cells.get(ci)) {
                let _ = cv.vis.SetOpacity(0.0);
            }
        }
        self.drag = Some(PinDrag { app, from, to: from, hidden, ghost, grab: (x - gx, y - gy), geo, rest });
        self.drag_targets();
        true
    }

    /// Pointer moved during a drag. True = something animates (kick the frame loop).
    pub fn drag_move(&mut self, x: f32, y: f32) -> bool {
        let Some(d) = &self.drag else { return false };
        let _ = d.ghost.SetOffset(v3(x - d.grab.0, y - d.grab.1, 0.0));
        // the nearest slot of the previewed area (slot positions follow the drum's current scroll)
        let mut best: Option<(f32, usize)> = None;
        for (j, &(pos, phi, spec)) in d.geo.iter().enumerate() {
            if let Some((sx, sy)) = self.slot_center(pos, phi, spec) {
                let dd = ((sx - x).powi(2) + (sy - y).powi(2)).sqrt();
                if dd < SNAP && best.map(|b| dd < b.0).unwrap_or(true) {
                    best = Some((dd, j));
                }
            }
        }
        let to = match best { Some((_, j)) => Some(j), None => d.from };
        if to != d.to {
            self.drag.as_mut().unwrap().to = to;
            self.drag_targets();
        }
        !self.slides.is_empty()
    }

    fn slot_center(&self, pos: f32, phi: f32, s: TileSpec) -> Option<(f32, f32)> {
        let (rm, _) = wings::row_paint(pos, self.y)?;
        let m = M4::persp(1400.0).about(STW / 2.0, wings::CY, 0.0) * M4::t(STW / 2.0, wings::CY, 0.0) * rm * wings::place(phi) * M4::t(-s.w / 2.0, -s.h / 2.0, 0.0);
        let (x, y) = m.project(s.w / 2.0, s.h / 2.0);
        Some((x + SIDE, y))
    }

    /// Point every pinned cell at its slot in the previewed order (or back home when nothing is previewed).
    fn drag_targets(&mut self) {
        let order = self.drag_order();
        let geo = self.drag.as_ref().map(|d| d.geo.clone()).unwrap_or_default();
        for (ri, row) in self.lay.rows.iter().enumerate().filter(|(_, r)| r.kind == RowKind::Pin) {
            for (ci, cell) in row.cells.iter().enumerate() {
                let CellKind::App(a) = cell.kind else { continue };
                let (tdy, tphi) = match order.as_ref().and_then(|o| o.iter().position(|p| *p == self.m.apps[a].id)).and_then(|j| geo.get(j)) {
                    Some(&(pos, phi, _)) => (pos - row.pos, phi),
                    None => (0.0, cell.phi),
                };
                let e = self.slides.entry((ri, ci)).or_insert([0.0, cell.phi, 0.0, cell.phi]);
                e[2] = tdy;
                e[3] = tphi;
            }
        }
    }

    /// One frame of the sliding tiles. True while they move.
    pub fn drag_step(&mut self, k: f32) -> bool {
        if self.slides.is_empty() {
            return false;
        }
        let a = if self.reduce_motion { 1.0 } else { 1.0 - 0.72f32.powf(k) };
        let mut moving = false;
        let mut done = Vec::new();
        for (&(ri, ci), s) in self.slides.iter_mut() {
            s[0] += (s[2] - s[0]) * a;
            s[1] += (s[3] - s[1]) * a;
            if (s[2] - s[0]).abs() < 0.05 && (s[3] - s[1]).abs() < 0.005 {
                s[0] = s[2];
                s[1] = s[3];
            } else {
                moving = true;
            }
            let Some(cv) = self.rows.get(ri).and_then(|rv| rv.cells.get(ci)) else { continue };
            let sz = cv.vis.Size().unwrap_or_default();
            let _ = cv.vis.SetTransformMatrix((M4::t(0.0, s[0], 0.0) * wings::place(s[1]) * M4::t(-sz.X / 2.0, -sz.Y / 2.0, 0.0)).comp());
            if self.drag.is_none() && s[0] == s[2] && s[1] == s[3] {
                done.push((ri, ci));
            }
        }
        for k in done {
            self.slides.remove(&k);
        }
        moving
    }

    /// End the drag. `commit` = dropped: returns the new pinned order if it changed. A cancel slides everything home.
    pub fn drag_end(&mut self, commit: bool) -> Option<Vec<String>> {
        let order = if commit { self.drag_order() } else { None };
        let d = self.drag.take()?;
        d.remove(&self.bloom);
        let changed = order.filter(|o| *o != self.m.pinned);
        if changed.is_none() {
            for &(ri, ci) in &d.hidden {
                if let Some(cv) = self.rows.get(ri).and_then(|rv| rv.cells.get(ci)) {
                    let _ = cv.vis.SetOpacity(1.0);
                }
            }
            self.drag_targets(); // no drag: every target is home again
        }
        changed
    }
}
