//! The liquid: tapered necks with concave fillets, recoiling tongues and the hung silhouette, ported 1:1 from
//! `_overlay.js` (neck / tongue / silhouette / edge / edgeR). Pure geometry in monitor logical px; `to_path` turns a
//! shape into a CompositionPath (a D2D path geometry handed to Composition through IGeometrySource2DInterop).
use windows::core::{implement, Interface};
use windows::Graphics::IGeometrySource2D;
use windows::UI::Composition::CompositionPath;
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::{IGeometrySource2DInterop, IGeometrySource2DInterop_Impl};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P { pub x: f32, pub y: f32 }
pub const fn p(x: f32, y: f32) -> P { P { x, y } }

#[derive(Clone, Copy, Debug, Default)]
pub struct R { pub left: f32, pub top: f32, pub width: f32, pub height: f32 }
impl R {
    pub fn right(&self) -> f32 { self.left + self.width }
    pub fn bottom(&self) -> f32 { self.top + self.height }
    pub fn contains(&self, x: f32, y: f32) -> bool { x >= self.left && x <= self.right() && y >= self.top && y <= self.bottom() }
}

#[derive(Clone, Copy, Debug)]
pub enum Seg { M(P), L(P), C(P, P, P), Q(P, P), Z }
pub type Shape = Vec<Seg>;

pub fn clamp01(v: f32) -> f32 { v.clamp(0.0, 1.0) }
pub fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
pub fn ease_out(t: f32) -> f32 { 1.0 - (1.0 - t).powi(3) }

/// A tapered neck from A to B: ends of half-width ha / hb meet their bodies with concave fillets, the waist hm thins
/// toward the middle. tA / tB: the body surface direction at each end, so the fillets land flush on it.
pub fn neck(a: P, b: P, ha: f32, hm: f32, hb: f32, ta: Option<P>, tb: Option<P>) -> Shape {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let d = dx.hypot(dy);
    if d < 4.0 {
        return Vec::new();
    }
    let (ux, uy) = (dx / d, dy / d);
    let (nx, ny) = (-uy, ux);
    let h2 = d / 2.0;
    let hw = hm * 0.85;
    let fa = (d * 0.3).min((ha - hm).max(8.0));
    let fb = (d * 0.3).min((hb - hm).abs().max(8.0));
    let surf = |t: Option<P>| -> P {
        let Some(t) = t else { return p(nx, ny) };
        let k = t.x * nx + t.y * ny;
        if k.abs() < 0.45 { p(nx, ny) } else { p(t.x * k.signum(), t.y * k.signum()) }
    };
    let (sa, sb) = (surf(ta), surf(tb));
    let on = |o: P, s: P, w: f32, sg: f32| p(o.x + s.x * w * sg, o.y + s.y * w * sg);
    let pp = |u: f32, n: f32, sg: f32| p(a.x + ux * u + nx * n * sg, a.y + uy * u + ny * n * sg);
    let side = |sg: f32| -> [P; 13] {
        [
            on(a, sa, ha, sg), on(a, sa, lerp(ha, hm, 0.55), sg), pp(fa * 0.45, hm, sg), pp(fa, hm, sg),
            pp(fa + (h2 - fa) * 0.5, hm, sg), pp(h2 - (h2 - fa) * 0.3, hw, sg), pp(h2, hw, sg),
            pp(h2 + (h2 - fb) * 0.3, hw, sg), pp(d - fb - (h2 - fb) * 0.5, hm, sg), pp(d - fb, hm, sg),
            pp(d - fb * 0.45, hm, sg), on(b, sb, lerp(hb, hm, 0.55), sg), on(b, sb, hb, sg),
        ]
    };
    let r = side(1.0);
    let mut l = side(-1.0);
    l.reverse();
    let mut out = vec![Seg::M(r[0])];
    for i in (1..13).step_by(3) {
        out.push(Seg::C(r[i], r[i + 1], r[i + 2]));
    }
    out.push(Seg::L(l[0]));
    for i in (1..13).step_by(3) {
        out.push(Seg::C(l[i], l[i + 1], l[i + 2]));
    }
    out.push(Seg::Z);
    out
}

/// A retracting drop: base half-width hb at P, pointing along (ux, uy) for len px, rounded tip.
pub fn tongue(at: P, ux: f32, uy: f32, len: f32, hb: f32) -> Shape {
    if len < 3.0 {
        return Vec::new();
    }
    neck(at, p(at.x + ux * len, at.y + uy * len), hb, (hb * 0.34).max(2.0), 2.5, None, None)
}

/// The hung outline: fused to the top edge with concave fillets (radius `fil`), bottom corners 40.
pub fn silhouette(x: f32, w: f32, h: f32, fil: f32) -> Shape {
    let r = 40.0;
    vec![
        Seg::M(p(x - fil, 0.0)),
        Seg::Q(p(x, 0.0), p(x, fil)),
        Seg::L(p(x, h - r)),
        Seg::Q(p(x, h), p(x + r, h)),
        Seg::L(p(x + w - r, h)),
        Seg::Q(p(x + w, h), p(x + w, h - r)),
        Seg::L(p(x + w, fil)),
        Seg::Q(p(x + w, 0.0), p(x + w + fil, 0.0)),
        Seg::Z,
    ]
}

/// Where the ray from the rect's centre toward (tx, ty) leaves the rect, inset by `ins`.
pub fn edge(r: &R, tx: f32, ty: f32, ins: f32) -> P {
    let (cx, cy) = (r.left + r.width / 2.0, r.top + r.height / 2.0);
    let (dx, dy) = (tx - cx, ty - cy);
    let hw = (r.width / 2.0 - ins).max(1.0);
    let hh = (r.height / 2.0 - ins).max(1.0);
    let k = (hw / dx.abs().max(1e-6)).min(hh / dy.abs().max(1e-6)).min(1.0);
    p(cx + dx * k, cy + dy * k)
}

/// edge(), kept off the rounded corners; also returns the body surface direction there.
pub fn edge_r(r: &R, tx: f32, ty: f32, ins: f32, rad: f32) -> (P, P) {
    let mut e = edge(r, tx, ty, ins);
    if (e.x - r.left).abs() <= ins + 0.5 || (e.x - r.left - r.width).abs() <= ins + 0.5 {
        e.y = e.y.max(r.top + rad).min(r.top + r.height - rad);
        (e, p(0.0, 1.0))
    } else {
        e.x = e.x.max(r.left + rad).min(r.left + r.width - rad);
        (e, p(1.0, 0.0))
    }
}

// ---------------------------------------------------------------- Composition interop

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct GeoSource(ID2D1Geometry);
impl windows::Graphics::IGeometrySource2D_Impl for GeoSource_Impl {}
impl IGeometrySource2DInterop_Impl for GeoSource_Impl {
    fn GetGeometry(&self) -> windows::core::Result<ID2D1Geometry> { Ok(self.0.clone()) }
    fn TryGetGeometryUsingFactory(&self, _f: Option<&ID2D1Factory>) -> windows::core::Result<ID2D1Geometry> { Err(E_NOTIMPL.into()) }
}

fn d(p: P) -> D2D_POINT_2F { D2D_POINT_2F { x: p.x, y: p.y } }

/// Several shapes (figures) into one D2D path geometry (winding fill), then a CompositionPath.
pub fn to_path(f: &ID2D1Factory1, shapes: &[&Shape]) -> Option<CompositionPath> {
    unsafe {
        let pg = f.CreatePathGeometry().ok()?;
        let sink = pg.Open().ok()?;
        sink.SetFillMode(D2D1_FILL_MODE_WINDING);
        let mut any = false;
        for s in shapes {
            let mut open = false;
            for seg in s.iter() {
                match *seg {
                    Seg::M(a) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(d(a), D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                        any = true;
                    }
                    Seg::L(a) => sink.AddLine(d(a)),
                    Seg::C(a, b, c) => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: d(a), point2: d(b), point3: d(c) }),
                    Seg::Q(a, b) => sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: d(a), point2: d(b) }),
                    Seg::Z => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            open = false;
                        }
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
        }
        sink.Close().ok()?;
        if !any {
            return None;
        }
        let geo: ID2D1Geometry = pg.cast().ok()?;
        let src: IGeometrySource2D = GeoSource(geo).into();
        CompositionPath::Create(&src).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn neck_is_closed_and_symmetric() {
        let s = neck(p(0.0, 0.0), p(200.0, 0.0), 40.0, 10.0, 50.0, None, None);
        assert_eq!(s.len(), 11);
        if let (Seg::M(a), Seg::L(b)) = (s[0], s[5]) {
            assert!((a.y + 40.0).abs() < 0.01 || (a.y - 40.0).abs() < 0.01);
            assert!((b.x - 200.0).abs() < 0.01);
        } else {
            panic!("shape");
        }
        assert!(neck(p(0.0, 0.0), p(2.0, 0.0), 1.0, 1.0, 1.0, None, None).is_empty());
    }
    #[test]
    fn edge_hits_the_side_facing_the_target() {
        let r = R { left: 0.0, top: 0.0, width: 100.0, height: 200.0 };
        let (e, t) = edge_r(&r, 500.0, 100.0, 2.0, 20.0);
        assert!((e.x - 98.0).abs() < 0.01 && t == p(0.0, 1.0));
    }
}
