//! CSS-convention 4x4 transforms (column vectors, p' = M * p, `a * b` applies b first) so the prototype's
//! transform strings translate 1:1. `.comp()` converts to the Composition (row-vector) Matrix4x4.
use windows::Foundation::Numerics::Matrix4x4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M4(pub [[f32; 4]; 4]); // m[row][col]

impl M4 {
    pub const I: M4 = M4([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
    pub fn t(x: f32, y: f32, z: f32) -> M4 {
        let mut m = M4::I;
        m.0[0][3] = x;
        m.0[1][3] = y;
        m.0[2][3] = z;
        m
    }
    pub fn s(x: f32, y: f32, z: f32) -> M4 {
        let mut m = M4::I;
        m.0[0][0] = x;
        m.0[1][1] = y;
        m.0[2][2] = z;
        m
    }
    /// CSS rotateX(deg)
    pub fn rx(deg: f32) -> M4 {
        let (s, c) = deg.to_radians().sin_cos();
        M4([[1.0, 0.0, 0.0, 0.0], [0.0, c, -s, 0.0], [0.0, s, c, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }
    /// CSS rotateY(deg)
    pub fn ry(deg: f32) -> M4 {
        let (s, c) = deg.to_radians().sin_cos();
        M4([[c, 0.0, s, 0.0], [0.0, 1.0, 0.0, 0.0], [-s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }
    /// CSS perspective(d)
    pub fn persp(d: f32) -> M4 {
        let mut m = M4::I;
        m.0[3][2] = -1.0 / d;
        m
    }
    /// Apply `self` around an origin (CSS transform-origin).
    pub fn about(self, ox: f32, oy: f32, oz: f32) -> M4 { M4::t(ox, oy, oz) * self * M4::t(-ox, -oy, -oz) }

    pub fn comp(&self) -> Matrix4x4 {
        let m = &self.0;
        // row-vector form = transpose
        Matrix4x4 {
            M11: m[0][0], M12: m[1][0], M13: m[2][0], M14: m[3][0],
            M21: m[0][1], M22: m[1][1], M23: m[2][1], M24: m[3][1],
            M31: m[0][2], M32: m[1][2], M33: m[2][2], M34: m[3][2],
            M41: m[0][3], M42: m[1][3], M43: m[2][3], M44: m[3][3],
        }
    }
    /// Project a local point (z = 0 plane) to 2D.
    pub fn project(&self, x: f32, y: f32) -> (f32, f32) {
        let m = &self.0;
        let px = m[0][0] * x + m[0][1] * y + m[0][3];
        let py = m[1][0] * x + m[1][1] * y + m[1][3];
        let pw = m[3][0] * x + m[3][1] * y + m[3][3];
        (px / pw, py / pw)
    }
    /// Inverse of `project` for the element's z = 0 plane: screen point -> local (x, y). None if degenerate.
    pub fn unproject(&self, sx: f32, sy: f32) -> Option<(f32, f32)> {
        let m = &self.0;
        // homography H = [[a b c],[d e f],[g h i]] with columns x, y, 1
        let (a, b, c) = (m[0][0] as f64, m[0][1] as f64, m[0][3] as f64);
        let (d, e, f) = (m[1][0] as f64, m[1][1] as f64, m[1][3] as f64);
        let (g, h, i) = (m[3][0] as f64, m[3][1] as f64, m[3][3] as f64);
        let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
        if det.abs() < 1e-12 {
            return None;
        }
        let inv = [
            [(e * i - f * h), -(b * i - c * h), (b * f - c * e)],
            [-(d * i - f * g), (a * i - c * g), -(a * f - c * d)],
            [(d * h - e * g), -(a * h - b * g), (a * e - b * d)],
        ];
        let (x, y) = (sx as f64, sy as f64);
        let u = inv[0][0] * x + inv[0][1] * y + inv[0][2];
        let v = inv[1][0] * x + inv[1][1] * y + inv[1][2];
        let w = inv[2][0] * x + inv[2][1] * y + inv[2][2];
        if w.abs() < 1e-12 {
            return None;
        }
        Some(((u / w) as f32, (v / w) as f32))
    }
}

impl std::ops::Mul for M4 {
    type Output = M4;
    fn mul(self, b: M4) -> M4 {
        let mut r = [[0f32; 4]; 4];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = (0..4).map(|k| self.0[i][k] * b.0[k][j]).sum();
            }
        }
        M4(r)
    }
}

/// CSS cubic-bezier(0.23, 1, 0.32, 1) evaluated at t in [0, 1].
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let (x1, y1, x2, y2) = (0.23f32, 1.0f32, 0.32f32, 1.0f32);
    let bez = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s) * (1.0 - s) + 3.0 * b * s * s * (1.0 - s) + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(x1, x2, mid) < t { lo = mid } else { hi = mid }
    }
    bez(y1, y2, (lo + hi) / 2.0)
}
