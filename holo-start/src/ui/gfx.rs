//! Graphics plumbing: D3D11 + D2D + DirectWrite devices, the Windows.UI.Composition compositor, and a small painter
//! that draws into CompositionDrawingSurfaces at device scale (crisp text at any DPI).
use std::cell::RefCell;
use std::collections::HashMap;

use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Foundation::Numerics::{Matrix4x4, Vector2, Vector3};
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::Color;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::WinRT::Composition::*;

pub struct Gfx {
    pub d3d: ID3D11Device,
    pub d3d_ctx: ID3D11DeviceContext,
    pub dxgi: IDXGIDevice,
    pub d2d_factory: ID2D1Factory1,
    pub d2d: ID2D1Device,
    pub dwrite: IDWriteFactory,
    pub comp: Compositor,
    pub gdev: CompositionGraphicsDevice,
    /// Device pixels per logical (CSS) pixel: DPI scale * the bloom's size class (0.86 / 1 / 1.14).
    pub scale: f32,
    formats: RefCell<HashMap<(String, u32, i32), IDWriteTextFormat>>,
    pub easing: CompositionEasingFunction,
    /// Grayscale text with more contrast (light text on the near-black reads like Chromium's).
    text_params: Option<IDWriteRenderingParams>,
    scratch: RefCell<Option<CompositionDrawingSurface>>,
    /// Polish (R2-6c): Windows "Text size" (Settings > Accessibility), 1.0 - 2.25; applied to every text (not icons).
    pub text_scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);
impl Rgba {
    pub const fn hex(h: u32) -> Rgba {
        Rgba(((h >> 16) & 255) as f32 / 255.0, ((h >> 8) & 255) as f32 / 255.0, (h & 255) as f32 / 255.0, 1.0)
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Rgba { Rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a) }
    pub const fn a(self, a: f32) -> Rgba { Rgba(self.0, self.1, self.2, a) }
    pub fn d2d(self) -> D2D1_COLOR_F { D2D1_COLOR_F { r: self.0, g: self.1, b: self.2, a: self.3 } }
    pub fn ui(self) -> Color {
        Color { A: (self.3 * 255.0).round() as u8, R: (self.0 * 255.0).round() as u8, G: (self.1 * 255.0).round() as u8, B: (self.2 * 255.0).round() as u8 }
    }
}

pub const FONT: &str = "Segoe UI Variable Text";
pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";
pub const FONT_ICONS: &str = "Segoe Fluent Icons";

impl Gfx {
    pub fn new(comp: Compositor) -> windows::core::Result<Gfx> {
        unsafe {
            let mut d3d = None;
            let mut ctx = None;
            // polish (memory): no driver worker thread; its command heaps cost ~20 MB private and Start draws little
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
            let r = D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d3d), None, Some(&mut ctx));
            if r.is_err() {
                D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d3d), None, Some(&mut ctx))?;
            }
            let d3d: ID3D11Device = d3d.unwrap();
            let dxgi: IDXGIDevice = d3d.cast()?;
            let opts = D2D1_FACTORY_OPTIONS::default();
            let d2d_factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, Some(&opts))?;
            let d2d = d2d_factory.CreateDevice(&dxgi)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let interop: ICompositorInterop = comp.cast()?;
            let gdev = interop.CreateGraphicsDevice(&d2d)?;
            let easing = comp.CreateCubicBezierEasingFunction(Vector2 { X: 0.23, Y: 1.0 }, Vector2 { X: 0.32, Y: 1.0 })?.cast()?;
            let text_params = dwrite.CreateCustomRenderingParams(1.2, 1.0, 0.0, DWRITE_PIXEL_GEOMETRY_FLAT, DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC).ok();
            Ok(Gfx { d3d, d3d_ctx: ctx.unwrap(), dxgi, d2d_factory, d2d, dwrite, comp, gdev, scale: 1.0, formats: RefCell::new(HashMap::new()), easing, text_params, scratch: RefCell::new(None), text_scale: text_scale() })
        }
    }

    /// The size text of `size` px is drawn at: Windows text scaling applies to text, not to icon glyphs.
    pub fn text_px(&self, family: &str, size: f32) -> f32 { if family == FONT_ICONS { size } else { size * self.text_scale } }

    pub fn format(&self, family: &str, size: f32, weight: i32) -> IDWriteTextFormat {
        let key = (family.to_string(), (size * 100.0) as u32, weight);
        if let Some(f) = self.formats.borrow().get(&key) {
            return f.clone();
        }
        let f = unsafe {
            self.dwrite
                .CreateTextFormat(&HSTRING::from(family), None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, &HSTRING::from("en-us"))
                .unwrap()
        };
        self.formats.borrow_mut().insert(key, f.clone());
        f
    }

    /// A sprite whose content is drawn by `draw` in logical units (w x h), rasterised at `self.scale`.
    pub fn sprite(&self, w: f32, h: f32, draw: impl FnOnce(&Painter)) -> SpriteVisual {
        let v = self.comp.CreateSpriteVisual().unwrap();
        v.SetSize(Vector2 { X: w, Y: h }).unwrap();
        let s = self.surface(w, h, draw);
        let b = self.comp.CreateSurfaceBrushWithSurface(&s).unwrap();
        b.SetStretch(CompositionStretch::Fill).unwrap();
        v.SetBrush(&b).unwrap();
        v
    }

    /// Re-draw a sprite created by `sprite` (same logical size or a new one).
    /// Polish (memory): the sprite's surface is drawn again in place (resized if needed) instead of allocating a new
    /// one per redraw; a new surface per hover/clock/phone redraw grew private bytes by ~45 MB in a minute of use.
    pub fn redraw(&self, v: &SpriteVisual, w: f32, h: f32, draw: impl FnOnce(&Painter)) {
        v.SetSize(Vector2 { X: w, Y: h }).unwrap();
        if let Ok(b) = v.Brush().and_then(|b| b.cast::<CompositionSurfaceBrush>()) {
            self.redraw_brush(&b, w, h, 1.0, draw);
        }
    }
    /// Draw into a surface brush's own drawing surface (created on first use).
    pub fn redraw_brush(&self, b: &CompositionSurfaceBrush, w: f32, h: f32, over: f32, draw: impl FnOnce(&Painter)) {
        match b.Surface().ok().and_then(|s| s.cast::<CompositionDrawingSurface>().ok()) {
            Some(s) => self.draw_into(&s, w, h, over, draw),
            None => {
                let s = self.surface_at(w, h, over, draw);
                b.SetSurface(&s).unwrap();
            }
        }
    }
    /// Redraw an existing drawing surface at (w, h) logical, resizing it when the pixel size changed.
    pub fn draw_into(&self, s: &CompositionDrawingSurface, w: f32, h: f32, over: f32, draw: impl FnOnce(&Painter)) {
        let sc = self.scale * over;
        let pw = (w * sc).ceil().max(1.0);
        let ph = (h * sc).ceil().max(1.0);
        let cur = s.SizeInt32().map(|z| (z.Width, z.Height)).unwrap_or((0, 0));
        if cur != (pw as i32, ph as i32) {
            let _ = s.Resize(windows::Graphics::SizeInt32 { Width: pw as i32, Height: ph as i32 });
        }
        self.paint(s, w, h, pw, ph, draw);
    }
    /// A painter for measuring text only (one cached 1x1 surface, nothing visible).
    pub fn measure_with(&self, f: impl FnOnce(&Painter)) {
        let s = self.scratch.borrow_mut().get_or_insert_with(|| self.surface(1.0, 1.0, |_| {})).clone();
        self.draw_into(&s, 1.0, 1.0, 1.0 / self.scale.max(0.01), f);
    }

    pub fn surface(&self, w: f32, h: f32, draw: impl FnOnce(&Painter)) -> CompositionDrawingSurface { self.surface_at(w, h, 1.0, draw) }

    /// A sprite rasterised `over` times the device scale (polish: smooth gradients at 1/4 scale look the same and
    /// cost 1/16 of the memory).
    pub fn sprite_at(&self, w: f32, h: f32, over: f32, draw: impl FnOnce(&Painter)) -> SpriteVisual {
        let v = self.comp.CreateSpriteVisual().unwrap();
        v.SetSize(Vector2 { X: w, Y: h }).unwrap();
        let s = self.surface_at(w, h, over, draw);
        let b = self.comp.CreateSurfaceBrushWithSurface(&s).unwrap();
        b.SetStretch(CompositionStretch::Fill).unwrap();
        v.SetBrush(&b).unwrap();
        v
    }

    /// Polish (memory): hand the driver's and D2D's cached allocations back (called while Start is hidden).
    /// DXGI wants ClearState + Flush before Trim.
    pub fn trim(&self) {
        unsafe {
            self.d3d_ctx.ClearState();
            self.d3d_ctx.Flush();
            if let Ok(d3) = self.dxgi.cast::<IDXGIDevice3>() {
                d3.Trim();
            }
            self.d2d.ClearResources(0);
        }
        let _ = self.gdev.Trim();
        self.formats.borrow_mut().clear();
    }

    /// Like `surface` but rasterised `over` times finer (tiles that perspective magnifies stay crisp).
    pub fn surface_at(&self, w: f32, h: f32, over: f32, draw: impl FnOnce(&Painter)) -> CompositionDrawingSurface {
        let sc = self.scale * over;
        let pw = (w * sc).ceil().max(1.0);
        let ph = (h * sc).ceil().max(1.0);
        let s = self
            .gdev
            .CreateDrawingSurface(Size { Width: pw, Height: ph }, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)
            .unwrap();
        self.paint(&s, w, h, pw, ph, draw);
        s
    }

    fn paint(&self, s: &CompositionDrawingSurface, w: f32, h: f32, pw: f32, ph: f32, draw: impl FnOnce(&Painter)) {
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = s.cast().unwrap();
            let mut off = POINT::default();
            let dc: ID2D1DeviceContext = match interop.BeginDraw(None, &mut off) {
                Ok(dc) => dc,
                Err(_) => return,
            };
            dc.SetDpi(96.0, 96.0);
            dc.SetUnitMode(D2D1_UNIT_MODE_DIPS);
            dc.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            let base = Matrix3x2::scale(pw / w.max(0.001), ph / h.max(0.001)) * Matrix3x2::translation(off.x as f32, off.y as f32);
            dc.SetTransform(&base.0);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            if let Some(rp) = &self.text_params {
                dc.SetTextRenderingParams(rp);
            }
            let p = Painter { dc: dc.clone(), g: self, base, solid: RefCell::new(HashMap::new()), stops: RefCell::new(HashMap::new()) };
            draw(&p);
            let _ = interop.EndDraw();
        }
    }

    pub fn container(&self) -> ContainerVisual { self.comp.CreateContainerVisual().unwrap() }

    pub fn color_sprite(&self, c: Rgba, w: f32, h: f32) -> SpriteVisual {
        let v = self.comp.CreateSpriteVisual().unwrap();
        v.SetSize(Vector2 { X: w, Y: h }).unwrap();
        v.SetBrush(&self.comp.CreateColorBrushWithColor(c.ui()).unwrap()).unwrap();
        v
    }
}

/// Row-major 3x2 matrix wrapper (D2D convention: p' = p * M).
#[derive(Clone, Copy)]
pub struct Matrix3x2(pub windows_numerics_compat::M32);
pub mod windows_numerics_compat {
    pub type M32 = windows::Foundation::Numerics::Matrix3x2;
}
impl Matrix3x2 {
    pub fn translation(x: f32, y: f32) -> Self {
        Self(windows::Foundation::Numerics::Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: x, M32: y })
    }
    pub fn scale(x: f32, y: f32) -> Self {
        Self(windows::Foundation::Numerics::Matrix3x2 { M11: x, M12: 0.0, M21: 0.0, M22: y, M31: 0.0, M32: 0.0 })
    }
}
impl std::ops::Mul for Matrix3x2 {
    type Output = Matrix3x2;
    fn mul(self, b: Matrix3x2) -> Matrix3x2 {
        let a = self.0;
        let b = b.0;
        Matrix3x2(windows::Foundation::Numerics::Matrix3x2 {
            M11: a.M11 * b.M11 + a.M12 * b.M21,
            M12: a.M11 * b.M12 + a.M12 * b.M22,
            M21: a.M21 * b.M11 + a.M22 * b.M21,
            M22: a.M21 * b.M12 + a.M22 * b.M22,
            M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
            M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align { Left, Center, Right }

pub struct Text<'a> {
    pub s: &'a str,
    pub family: &'a str,
    pub size: f32,
    pub weight: i32,
    pub color: Rgba,
    pub align: Align,
    pub lines: u32,
    pub line_h: f32, // 0 = font default
    pub tabular: bool,
}
impl<'a> Text<'a> {
    pub fn new(s: &'a str, size: f32, color: Rgba) -> Self {
        Text { s, family: FONT, size, weight: 400, color, align: Align::Left, lines: 1, line_h: 0.0, tabular: false }
    }
    pub fn w(mut self, w: i32) -> Self { self.weight = w; self }
    pub fn display(mut self) -> Self { self.family = FONT_DISPLAY; self }
    pub fn icons(mut self) -> Self { self.family = FONT_ICONS; self }
    pub fn center(mut self) -> Self { self.align = Align::Center; self }
    pub fn right(mut self) -> Self { self.align = Align::Right; self }
    pub fn lines(mut self, n: u32, lh: f32) -> Self { self.lines = n; self.line_h = lh; self }
    pub fn tab(mut self) -> Self { self.tabular = true; self }
}

pub struct Painter<'a> {
    pub dc: ID2D1DeviceContext,
    pub g: &'a Gfx,
    base: Matrix3x2,
    // per-draw resource caches: every D2D resource is a driver allocation, and an atlas draw makes thousands
    solid: RefCell<HashMap<[u32; 4], ID2D1SolidColorBrush>>,
    stops: RefCell<HashMap<Vec<u32>, ID2D1GradientStopCollection>>,
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F { D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h } }

impl<'a> Painter<'a> {
    pub fn brush(&self, c: Rgba) -> ID2D1SolidColorBrush {
        let key = [c.0.to_bits(), c.1.to_bits(), c.2.to_bits(), c.3.to_bits()];
        if let Some(b) = self.solid.borrow().get(&key) {
            unsafe { b.SetOpacity(1.0) };
            return b.clone();
        }
        let b = unsafe { self.dc.CreateSolidColorBrush(&c.d2d(), None).unwrap() };
        self.solid.borrow_mut().insert(key, b.clone());
        b
    }
    fn stop_collection(&self, stops: &[(f32, Rgba)]) -> ID2D1GradientStopCollection {
        let key: Vec<u32> = stops.iter().flat_map(|(o, c)| [o.to_bits(), c.0.to_bits(), c.1.to_bits(), c.2.to_bits(), c.3.to_bits()]).collect();
        if let Some(c) = self.stops.borrow().get(&key) {
            return c.clone();
        }
        let st: Vec<D2D1_GRADIENT_STOP> = stops.iter().map(|(o, c)| D2D1_GRADIENT_STOP { position: *o, color: c.d2d() }).collect();
        let rt: &ID2D1RenderTarget = &self.dc;
        let coll = unsafe { rt.CreateGradientStopCollection(&st, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).unwrap() };
        self.stops.borrow_mut().insert(key, coll.clone());
        coll
    }

    /// Linear gradient from (x0,y0) to (x1,y1) with stops (offset, colour).
    pub fn linear(&self, x0: f32, y0: f32, x1: f32, y1: f32, stops: &[(f32, Rgba)]) -> ID2D1Brush {
        unsafe {
            let coll = self.stop_collection(stops);
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D_POINT_2F { x: x0, y: y0 }, endPoint: D2D_POINT_2F { x: x1, y: y1 } };
            self.dc.CreateLinearGradientBrush(&props, None, &coll).unwrap().cast().unwrap()
        }
    }
    /// CSS-like linear-gradient(angle) over a box: angle in degrees (0 = to top, 90 = to right, 180 = to bottom).
    pub fn css_linear(&self, x: f32, y: f32, w: f32, h: f32, deg: f32, stops: &[(f32, Rgba)]) -> ID2D1Brush {
        let a = deg.to_radians();
        let (dx, dy) = (a.sin(), -a.cos());
        let len = (w * dx.abs() + h * dy.abs()) / 2.0;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        self.linear(cx - dx * len, cy - dy * len, cx + dx * len, cy + dy * len, stops)
    }
    /// Elliptical radial gradient centred at (cx,cy) with radii (rx,ry).
    pub fn radial(&self, cx: f32, cy: f32, rx: f32, ry: f32, stops: &[(f32, Rgba)]) -> ID2D1Brush {
        unsafe {
            let coll = self.stop_collection(stops);
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F { x: cx, y: cy },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: rx,
                radiusY: ry,
            };
            self.dc.CreateRadialGradientBrush(&props, None, &coll).unwrap().cast().unwrap()
        }
    }

    pub fn rrect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, b: &ID2D1Brush) {
        unsafe {
            let rr = D2D1_ROUNDED_RECT { rect: rect(x, y, w, h), radiusX: r, radiusY: r };
            self.dc.FillRoundedRectangle(&rr, b);
        }
    }
    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) {
        let b: ID2D1Brush = self.brush(c).cast().unwrap();
        self.rrect(x, y, w, h, r, &b);
    }
    /// Stroke inside the box (CSS inset ring): width `t`.
    pub fn ring(&self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: Rgba) {
        unsafe {
            let rr = D2D1_ROUNDED_RECT { rect: rect(x + t / 2.0, y + t / 2.0, w - t, h - t), radiusX: (r - t / 2.0).max(0.0), radiusY: (r - t / 2.0).max(0.0) };
            self.dc.DrawRoundedRectangle(&rr, &self.brush(c), t, None);
        }
    }
    /// CSS box-shadow (outer only: the box itself is left clear) approximated with stacked soft rings.
    #[allow(clippy::too_many_arguments)]
    pub fn shadow(&self, x: f32, y: f32, w: f32, h: f32, r: f32, dx: f32, dy: f32, blur: f32, spread: f32, c: Rgba) {
        unsafe {
            let f = &self.g.d2d_factory;
            let big = f.CreateRectangleGeometry(&rect(x - 400.0, y - 400.0, w + 800.0, h + 800.0)).unwrap();
            let hole = f.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: rect(x, y, w, h), radiusX: r, radiusY: r }).unwrap();
            let pg = f.CreatePathGeometry().unwrap();
            let sink = pg.Open().unwrap();
            big.CombineWithGeometry(&hole, D2D1_COMBINE_MODE_EXCLUDE, None, 0.25, &sink).unwrap();
            let _ = sink.Close();
            let params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: rect(x + dx + spread - blur, y + dy + spread - blur, w + 2.0 * (blur - spread).abs() + 2.0 * blur, h + 2.0 * blur + 2.0 * (blur - spread).abs()),
                geometricMask: std::mem::ManuallyDrop::new(Some(pg.cast().unwrap())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: M32_I,
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&params, None);
            // polish (memory): release our references (D2D holds its own); leaked masks kept every draw's target alive
            drop((std::mem::ManuallyDrop::into_inner(params.geometricMask), std::mem::ManuallyDrop::into_inner(params.opacityBrush)));
            let n = 14;
            let br = self.brush(c.a(c.3 / n as f32 * 2.2));
            for i in 0..n {
                // inflate from spread - blur/2 (dense) to spread + blur/2 (faint)
                let t = i as f32 / (n - 1) as f32;
                let e = spread - blur * 0.5 + blur * t;
                let rr = D2D1_ROUNDED_RECT { rect: rect(x + dx - e, y + dy - e, w + 2.0 * e, h + 2.0 * e), radiusX: (r + e).max(0.0), radiusY: (r + e).max(0.0) };
                if rr.rect.right > rr.rect.left && rr.rect.bottom > rr.rect.top {
                    let fade = 1.0 - t;
                    br.SetOpacity(fade * fade);
                    self.dc.FillRoundedRectangle(&rr, &br);
                }
            }
            self.dc.PopLayer();
        }
    }
    pub fn circle(&self, cx: f32, cy: f32, r: f32, c: Rgba) {
        unsafe {
            let e = D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: r, radiusY: r };
            self.dc.FillEllipse(&e, &self.brush(c));
        }
    }
    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, t: f32, b: &ID2D1Brush) {
        unsafe { self.dc.DrawLine(D2D_POINT_2F { x: x0, y: y0 }, D2D_POINT_2F { x: x1, y: y1 }, b, t, None) }
    }

    pub fn layout(&self, t: &Text, w: f32, h: f32) -> IDWriteTextLayout { self.layout_px(t, self.g.text_px(t.family, t.size), w, h) }

    /// Polish (R2-6c): with Windows text scaling, text in a fixed box grows only as far as the box holds its lines
    /// (never below its 100% size): no glyph is cut and nothing spills into the next element. At 100% = `layout`.
    pub fn fit_layout(&self, t: &Text, w: f32, h: f32) -> IDWriteTextLayout {
        let base = t.size;
        let full = self.g.text_px(t.family, t.size);
        if full <= base + 0.01 {
            return self.layout(t, w, h);
        }
        let mut px = full;
        loop {
            let probe = self.layout_px(t, px, w, 4000.0);
            let mut m = DWRITE_TEXT_METRICS::default();
            unsafe {
                let _ = probe.GetMetrics(&mut m);
            }
            let lines = m.lineCount.max(1) as f32;
            let need = lines.min(t.lines.max(1) as f32) * (m.height / lines);
            if need <= h - 0.5 || px <= base {
                return self.layout_px(t, px, w, h);
            }
            px = (px - ((full - base) / 6.0).max(0.25)).max(base);
        }
    }

    /// The size (at 100%) a single-line label should use so that, scaled, it is at most `max_w` wide (never smaller
    /// than its 100% size): rows of measured pills keep fitting their card under text scaling.
    pub fn fit_size(&self, t: &Text, max_w: f32) -> f32 {
        let w = self.measure(t);
        if w <= max_w || self.g.text_scale <= 1.0 {
            return t.size;
        }
        (t.size * max_w / w).max(t.size / self.g.text_scale)
    }

    pub fn layout_px(&self, t: &Text, px: f32, w: f32, h: f32) -> IDWriteTextLayout {
        unsafe {
            let f = self.g.format(t.family, px, t.weight);
            let wide: Vec<u16> = t.s.encode_utf16().collect();
            let l = self.g.dwrite.CreateTextLayout(&wide, &f, w.max(1.0), h.max(1.0)).unwrap();
            let _ = l.SetTextAlignment(match t.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            if t.line_h > 0.0 {
                let lh = t.line_h * px / t.size.max(0.01);
                let _ = l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, lh, lh * 0.8);
            }
            let _ = l.SetWordWrapping(if t.lines > 1 { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
            let sign = self.g.dwrite.CreateEllipsisTrimmingSign(&f).ok();
            let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
            let _ = l.SetTrimming(&trim, sign.as_ref());
            if t.tabular {
                if let Ok(typo) = self.g.dwrite.CreateTypography() {
                    let _ = typo.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 });
                    let _ = l.SetTypography(&typo, DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 });
                }
            }
            l
        }
    }
    /// Draw text in the box; for `lines` > 1 the box height clamps the line count (ellipsis on the last line).
    pub fn text(&self, t: &Text, x: f32, y: f32, w: f32, h: f32) {
        let l = self.fit_layout(t, w, h);
        unsafe {
            self.dc.DrawTextLayout(D2D_POINT_2F { x, y }, &l, &self.brush(t.color), D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }
    /// Width of single-line text.
    pub fn measure(&self, t: &Text) -> f32 {
        let l = self.layout(t, 4000.0, 200.0);
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = l.GetMetrics(&mut m);
            m.widthIncludingTrailingWhitespace
        }
    }
    pub fn text_height(&self, t: &Text, w: f32) -> f32 {
        let l = self.layout(t, w, 4000.0);
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = l.GetMetrics(&mut m);
            m.height
        }
    }
    /// Draw text vertically centred on `cy`.
    pub fn text_mid(&self, t: &Text, x: f32, cy: f32, w: f32) {
        let h = self.g.text_px(t.family, t.size) * 1.6;
        let l = self.layout(t, w, h);
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = l.GetMetrics(&mut m);
            self.dc.DrawTextLayout(D2D_POINT_2F { x, y: cy - m.height / 2.0 }, &l, &self.brush(t.color), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        }
    }
    /// A Segoe Fluent Icons glyph centred on (cx, cy).
    pub fn icon(&self, glyph: char, cx: f32, cy: f32, size: f32, c: Rgba) {
        let s = glyph.to_string();
        let t = Text::new(&s, size, c).icons().center();
        let l = self.layout(&t, size * 2.0, size * 2.0);
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = l.GetMetrics(&mut m);
            self.dc.DrawTextLayout(D2D_POINT_2F { x: cx - size, y: cy - m.height / 2.0 }, &l, &self.brush(c), D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
    }
    /// Upload a BGRA bitmap once (draw parts of it with `bitmap_part`).
    pub fn make_bitmap(&self, bmp: &crate::sys::apps::Bitmap) -> Option<ID2D1Bitmap1> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            if bmp.width == 0 || bmp.bgra.len() < (bmp.width * bmp.height * 4) as usize {
                return None;
            }
            self.dc.CreateBitmap(D2D_SIZE_U { width: bmp.width, height: bmp.height }, Some(bmp.bgra.as_ptr() as _), bmp.width * 4, &props).ok()
        }
    }
    pub fn bitmap_part(&self, b: &ID2D1Bitmap1, src: D2D_RECT_F, x: f32, y: f32, w: f32, h: f32) {
        unsafe { self.dc.DrawBitmap(b, Some(&rect(x, y, w, h)), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, Some(&src), None) }
    }
    /// Draw a premultiplied BGRA bitmap at (x, y) with logical size (w, h).
    pub fn bitmap(&self, bmp: &crate::sys::apps::Bitmap, x: f32, y: f32, w: f32, h: f32, opacity: f32) {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            if bmp.bgra.len() < (bmp.width * bmp.height * 4) as usize {
                return;
            }
            if let Ok(b) = self.dc.CreateBitmap(D2D_SIZE_U { width: bmp.width, height: bmp.height }, Some(bmp.bgra.as_ptr() as _), bmp.width * 4, &props) {
                self.dc.DrawBitmap(&b, Some(&rect(x, y, w, h)), opacity, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
            }
        }
    }
    /// Push a rounded-rect clip (layer) for the closure.
    pub fn clipped(&self, x: f32, y: f32, w: f32, h: f32, r: f32, f: impl FnOnce()) {
        unsafe {
            let geo = self.g.d2d_factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: rect(x, y, w, h), radiusX: r, radiusY: r }).unwrap();
            let params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: rect(x, y, w, h),
                geometricMask: std::mem::ManuallyDrop::new(Some(geo.cast().unwrap())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: M32_I,
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&params, None);
            // polish (memory): release our references (D2D holds its own); leaked masks kept every draw's target alive
            drop((std::mem::ManuallyDrop::into_inner(params.geometricMask), std::mem::ManuallyDrop::into_inner(params.opacityBrush)));
            f();
            self.dc.PopLayer();
        }
    }
    /// Push an opacity-mask layer (vertical fade at the bottom of a box) for the closure.
    pub fn faded(&self, x: f32, y: f32, w: f32, h: f32, fade: f32, f: impl FnOnce()) {
        unsafe {
            let mask = self.linear(0.0, y + h - fade, 0.0, y + h, &[(0.0, Rgba(0.0, 0.0, 0.0, 1.0)), (1.0, Rgba(0.0, 0.0, 0.0, 0.0))]);
            let geo = self.g.d2d_factory.CreateRectangleGeometry(&rect(x, y, w, h)).unwrap();
            let params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: rect(x, y, w, h),
                geometricMask: std::mem::ManuallyDrop::new(Some(geo.cast().unwrap())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: M32_I,
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(Some(mask)),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&params, None);
            // polish (memory): release our references (D2D holds its own); leaked masks kept every draw's target alive
            drop((std::mem::ManuallyDrop::into_inner(params.geometricMask), std::mem::ManuallyDrop::into_inner(params.opacityBrush)));
            f();
            self.dc.PopLayer();
        }
    }
    /// Fill an arbitrary path built by `build` (begin/end figures yourself).
    pub fn path(&self, b: &ID2D1Brush, build: impl FnOnce(&ID2D1GeometrySink)) {
        unsafe {
            let pg = self.g.d2d_factory.CreatePathGeometry().unwrap();
            let sink = pg.Open().unwrap();
            build(&sink);
            let _ = sink.Close();
            self.dc.FillGeometry(&pg, b, None);
        }
    }
    pub fn path_geo(&self, build: impl FnOnce(&ID2D1GeometrySink)) -> ID2D1PathGeometry {
        unsafe {
            let pg = self.g.d2d_factory.CreatePathGeometry().unwrap();
            let sink = pg.Open().unwrap();
            build(&sink);
            let _ = sink.Close();
            pg.cast().unwrap()
        }
    }
    pub fn translate(&self, x: f32, y: f32) {
        unsafe { self.dc.SetTransform(&(Matrix3x2::translation(x, y) * self.base).0) }
    }
    pub fn reset(&self) {
        unsafe { self.dc.SetTransform(&self.base.0) }
    }
}

pub fn pt(x: f32, y: f32) -> D2D_POINT_2F { D2D_POINT_2F { x, y } }
pub fn arc(s: &ID2D1GeometrySink, x: f32, y: f32, r: f32, cw: bool) {
    unsafe {
        s.AddArc(&D2D1_ARC_SEGMENT {
            point: pt(x, y),
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: if cw { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
            arcSize: D2D1_ARC_SIZE_SMALL,
        })
    }
}

pub fn v2(x: f32, y: f32) -> Vector2 { Vector2 { X: x, Y: y } }
pub fn v3(x: f32, y: f32, z: f32) -> Vector3 { Vector3 { X: x, Y: y, Z: z } }
pub const IDENT: Matrix4x4 = Matrix4x4 {
    M11: 1.0, M12: 0.0, M13: 0.0, M14: 0.0, M21: 0.0, M22: 1.0, M23: 0.0, M24: 0.0,
    M31: 0.0, M32: 0.0, M33: 1.0, M34: 0.0, M41: 0.0, M42: 0.0, M43: 0.0, M44: 1.0,
};
#[allow(dead_code)]
pub fn _unused(_: PCWSTR) {}
pub const M32_I: windows::Foundation::Numerics::Matrix3x2 = windows::Foundation::Numerics::Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 };
/// A rectangle with only the bottom corners rounded (the phone and the bloom hang from the top edge).
pub fn bottom_rounded(s: &ID2D1GeometrySink, x: f32, y: f32, w: f32, h: f32, r: f32) {
    unsafe {
        s.BeginFigure(pt(x, y), D2D1_FIGURE_BEGIN_FILLED);
        s.AddLine(pt(x + w, y));
        s.AddLine(pt(x + w, y + h - r));
        arc(s, x + w - r, y + h, r, true);
        s.AddLine(pt(x + r, y + h));
        arc(s, x, y + h - r, r, true);
        s.EndFigure(D2D1_FIGURE_END_CLOSED);
    }
}

/// Windows text scaling (UISettings.TextScaleFactor). QA: HOLO_TEXT_SCALE overrides it (e.g. 1.5).
pub fn text_scale() -> f32 {
    if let Some(v) = std::env::var("HOLO_TEXT_SCALE").ok().and_then(|v| v.parse::<f32>().ok()) {
        return v.clamp(1.0, 2.25);
    }
    windows::UI::ViewManagement::UISettings::new().and_then(|u| u.TextScaleFactor()).map(|f| f as f32).unwrap_or(1.0).clamp(1.0, 2.25)
}
