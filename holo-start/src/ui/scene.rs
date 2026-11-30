//! The Composition scene: the bloom shape, its 3D stage (phone + wings), rail, console and menus.
//! All geometry is in the prototype's CSS pixels inside the 1300 x 700 bloom; `s` maps them to device pixels.
use std::collections::HashMap;
use std::time::Duration;

use windows::core::{Interface, HSTRING};
use windows::Foundation::TimeSpan;
use windows::UI::Composition::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

use super::gfx::*;
use super::math::M4;
use super::menu::{self, Menu};
use super::model::*;
use super::phone::{self, Hit};
use super::wings::{self, CellKind, Layout, RowKind, PAD};
use crate::sys::apps::Bitmap;

pub const BW: f32 = 1300.0;
pub const BH: f32 = 700.0;
pub const SIDE: f32 = 24.0; // the shape is inset 24px each side; the fillets live in that margin
pub const STW: f32 = BW - 2.0 * SIDE; // stage width 1252
pub const PHX: f32 = STW / 2.0 - 140.0; // phone left in stage coords
const REST: (f32, f32) = (-1.5, -4.0);
const MAXX: f32 = 4.0;
const MAXY: f32 = 8.0;
pub const BG: Rgba = Rgba::hex(0x0f1015);
const ISL_PAD: f32 = 20.0;

#[derive(Default, Clone, Copy)]
pub struct Tilt { pub x: f32, pub y: f32, pub vx: f32, pub vy: f32, pub tx: f32, pub ty: f32 }

pub(super) struct CellVis { pub(super) vis: SpriteVisual, pub(super) hover: SpriteVisual, focus: SpriteVisual }
pub(super) struct RowVis { vis: ContainerVisual, pub(super) cells: Vec<CellVis>, shown: bool }

pub struct Scene {
    pub g: Gfx,
    pub m: Model,
    pub lay: Layout,
    pub media: f32,
    /// bloom origin in window device pixels
    pub bx: f32,
    pub by: f32,
    pub root: ContainerVisual,
    pub bloom: ContainerVisual,
    pub stage: ContainerVisual,
    pub world: ContainerVisual,
    pub enter: ContainerVisual,
    rig: ContainerVisual,
    face: SpriteVisual,
    face_bg: SpriteVisual,
    island: SpriteVisual,
    isl_ring: SpriteVisual,
    isl_w: f32,
    gloss: SpriteVisual,
    glow2: SpriteVisual,
    pub rail: SpriteVisual,
    pub console: SpriteVisual,
    menu_v: SpriteVisual,
    /// Polish (R2-6c): the tooltip of icon-only controls.
    pub(super) tip_v: SpriteVisual,
    pub(super) rows: Vec<RowVis>,
    pub heads: Vec<SpriteVisual>,
    flow: ContainerVisual,
    pin_hover: CompositionSurfaceBrush,
    lib_hover: CompositionSurfaceBrush,
    pin_focus: CompositionSurfaceBrush,
    lib_focus: CompositionSurfaceBrush,
    hit_brush: CompositionSurfaceBrush,
    // state
    pub y: f32,
    pub ty: f32,
    pub jump: Option<char>,
    /// Round 3: the tile that is lifting toward the viewer after a launch (row, cell)
    pub launched: Option<(usize, usize)>,
    pub tilt: Tilt,
    pub hold: bool,
    pub hover: Option<Target>,
    pub focus: Option<Target>,
    pub focus_visible: bool,
    pub menu: Option<Menu>,
    pub menu_kbd: bool,
    pub caret: bool,
    pub(super) face_hits: Vec<Hit>,
    pub stack_max: f32,
    pub(super) console_hits: Vec<(D2D_RECT_F, Target)>,
    rail_on: Option<char>,
    rail_top: bool,
    pub icons: HashMap<(String, u32), Option<Bitmap>>,
    pub missing: Vec<(crate::sys::apps::AppEntry, u32)>,
    pub phone_icons: HashMap<String, Option<Bitmap>>,
    pub wallpaper: Option<Bitmap>,
    pub reduce_motion: bool,
    /// Polish (memory): the drum's atlas surface, kept for the scene's life and redrawn in place.
    atlas: Option<CompositionDrawingSurface>,
    /// Polish (R2-6b): a pinned-tile drag in progress, and the pinned cells sliding to their previewed slots.
    pub drag: Option<super::drag::PinDrag>,
    pub(super) slides: HashMap<(usize, usize), super::drag::Slide>,
}

pub fn console_layout(p: &Painter, user: &str) -> (f32, f32) {
    let nw = p.measure(&Text::new(user, 13.0, Rgba::hex(0xffffff)));
    let me_w = 4.0 + 32.0 + 9.0 + nw + 12.0;
    let w = 4.0 + me_w + 2.0 + 9.0 + 2.0 + 4.0 * 40.0 + 3.0 * 2.0 + 2.0 + 9.0 + 2.0 + 40.0 + 4.0;
    (w, me_w)
}

const RAIL_W: f32 = 40.0;
const RAIL_H: f32 = 12.0 + 44.0 + 26.0 * 18.0 + 26.0;
const RAIL_X: f32 = STW - 26.0 - RAIL_W;
const RAIL_Y: f32 = 340.0 - RAIL_H / 2.0;
const CON_H: f32 = 48.0;
const CON_Y: f32 = BH - 20.0 - CON_H;
const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";

fn ts(ms: u64) -> TimeSpan { TimeSpan::from(Duration::from_millis(ms)) }

impl Scene {
    /// Build the scene. `s` = device pixels per CSS pixel (DPI scale x media scale), `media` = the bloom's size class.
    pub fn new(mut g: Gfx, m: Model, s: f32, media: f32, wallpaper: Option<Bitmap>, icons: HashMap<(String, u32), Option<Bitmap>>) -> Scene {
        g.scale = s;
        let c = &g.comp;
        let root = g.container();
        let bloom = g.container();
        root.Children().unwrap().InsertAtTop(&bloom).unwrap();
        bloom.SetSize(v2(BW, BH)).unwrap();

        // the liquid shape: hangs from the top edge, concave fillets where it meets it
        // polish (memory): a nine-grid of a small shape (the corners/fillets are fixed, the rest is flat) instead of a
        // 1300 x 700 surface; same pixels
        let shape = c.CreateSpriteVisual().unwrap();
        shape.SetSize(v2(BW, BH)).unwrap();
        {
            let (nl, nt, nb) = (SIDE + 60.0, SIDE, 60.0);
            let (nw, nh) = (2.0 * nl + 8.0, nt + nb + 8.0);
            let ss = g.surface(nw, nh, |p| draw_shape_wh(p, nw, nh));
            let px = ss.SizeInt32().map(|z| (z.Width as f32, z.Height as f32)).unwrap_or((nw, nh));
            let (kx, ky) = (px.0 / nw, px.1 / nh);
            let sb = c.CreateSurfaceBrushWithSurface(&ss).unwrap();
            sb.SetStretch(CompositionStretch::Fill).unwrap();
            let ng = c.CreateNineGridBrush().unwrap();
            ng.SetSource(&sb).unwrap();
            ng.SetInsetsWithValues(nl * kx, nt * ky, nl * kx, nb * ky).unwrap();
            ng.SetLeftInsetScale(1.0 / kx).unwrap();
            ng.SetRightInsetScale(1.0 / kx).unwrap();
            ng.SetTopInsetScale(1.0 / ky).unwrap();
            ng.SetBottomInsetScale(1.0 / ky).unwrap();
            shape.SetBrush(&ng).unwrap();
        }
        let sh = c.CreateDropShadow().unwrap();
        sh.SetBlurRadius(60.0).unwrap();
        sh.SetOffset(v3(0.0, 30.0, 0.0)).unwrap();
        sh.SetColor(Rgba(0.0, 0.0, 0.0, 1.0).ui()).unwrap();
        sh.SetOpacity(0.62).unwrap();
        sh.SetMask(&shape.Brush().unwrap()).unwrap();
        shape.SetShadow(&sh).unwrap();
        bloom.Children().unwrap().InsertAtTop(&shape).unwrap();

        // the stage: perspective lives inside the shape and is clipped by it
        let stage = g.container();
        stage.SetOffset(v3(SIDE, 0.0, 0.0)).unwrap();
        stage.SetSize(v2(STW, BH)).unwrap();
        let clip = c
            .CreateRectangleClipWithSidesAndRadius(0.0, -100.0, STW, BH, v2(0.0, 0.0), v2(0.0, 0.0), v2(60.0, 60.0), v2(60.0, 60.0))
            .unwrap();
        stage.SetClip(&clip).unwrap();
        bloom.Children().unwrap().InsertAtTop(&stage).unwrap();
        let glow = g.sprite_at(STW, BH, 0.25, |p| {
            let b = p.radial(STW * 0.5, BH * 0.44, STW * 0.34, BH * 0.52, &[(0.0, Rgba::rgba(64, 84, 232, 0.22)), (0.7, Rgba::rgba(64, 84, 232, 0.0))]);
            p.rrect(0.0, 0.0, STW, BH, 0.0, &b);
            let b = p.radial(STW * 0.5, BH, STW * 0.56, BH * 0.26, &[(0.0, Rgba::rgba(110, 90, 255, 0.12)), (0.75, Rgba::rgba(110, 90, 255, 0.0))]);
            p.rrect(0.0, 0.0, STW, BH, 0.0, &b);
        });
        stage.Children().unwrap().InsertAtTop(&glow).unwrap();
        let glow2 = g.sprite_at(STW, BH, 0.25, |p| {
            let b = p.radial(STW * 0.5, BH * 0.4, STW * 0.3, BH * 0.5, &[(0.0, Rgba::rgba(110, 128, 255, 0.34)), (0.7, Rgba::rgba(110, 128, 255, 0.0))]);
            p.rrect(0.0, 0.0, STW, BH, 0.0, &b);
        });
        glow2.SetOpacity(0.0).unwrap();
        stage.Children().unwrap().InsertAtTop(&glow2).unwrap();

        let world = g.container();
        world.SetTransformMatrix(M4::persp(1400.0).about(STW / 2.0, wings::CY, 0.0).comp()).unwrap();
        stage.Children().unwrap().InsertAtTop(&world).unwrap();
        let flow = g.container();
        flow.SetTransformMatrix(M4::t(STW / 2.0, wings::CY, 0.0).comp()).unwrap();
        world.Children().unwrap().InsertAtTop(&flow).unwrap();

        // the phone
        let phonepos = g.container();
        phonepos.SetTransformMatrix(M4::t(PHX, 0.0, 0.0).comp()).unwrap();
        world.Children().unwrap().InsertAtTop(&phonepos).unwrap();
        let enter = g.container();
        enter.SetSize(v2(phone::W, phone::H)).unwrap();
        phonepos.Children().unwrap().InsertAtTop(&enter).unwrap();
        let rig = g.container();
        enter.Children().unwrap().InsertAtTop(&rig).unwrap();
        // polish (memory): slices 1-6 are identical, they share one surface
        let slice_s = [g.surface(phone::W, phone::H, |p| phone::draw_slice(p, 0)), g.surface(phone::W, phone::H, |p| phone::draw_slice(p, 1))];
        for i in (0..7).rev() {
            let sl = c.CreateSpriteVisual().unwrap();
            sl.SetSize(v2(phone::W, phone::H)).unwrap();
            let sb = c.CreateSurfaceBrushWithSurface(&slice_s[i.min(1)]).unwrap();
            sb.SetStretch(CompositionStretch::Fill).unwrap();
            sl.SetBrush(&sb).unwrap();
            sl.SetTransformMatrix(M4::t(0.0, 0.0, -((i + 1) as f32) * 2.0).comp()).unwrap();
            if i == 6 {
                let sh = c.CreateDropShadow().unwrap();
                sh.SetBlurRadius(56.0).unwrap();
                sh.SetOffset(v3(0.0, 36.0, 0.0)).unwrap();
                sh.SetColor(Rgba(0.0, 0.0, 0.0, 1.0).ui()).unwrap();
                sh.SetOpacity(0.85).unwrap();
                sh.SetMask(&sl.Brush().unwrap()).unwrap();
                sl.SetShadow(&sh).unwrap();
            }
            rig.Children().unwrap().InsertAtTop(&sl).unwrap();
        }
        let face_bg = g.sprite(phone::W, phone::H, |p| phone::draw_face_bg(p, wallpaper.as_ref()));
        rig.Children().unwrap().InsertAtTop(&face_bg).unwrap();
        let face = g.color_sprite(Rgba::hex(0x040509), phone::W, phone::H);
        let fb = c.CreateSurfaceBrush().unwrap();
        fb.SetStretch(CompositionStretch::Fill).unwrap();
        face.SetBrush(&fb).unwrap();
        rig.Children().unwrap().InsertAtTop(&face).unwrap();
        let gloss_clip = g.container();
        gloss_clip.SetSize(v2(phone::W, phone::H)).unwrap();
        gloss_clip
            .SetClip(&c.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, phone::W, phone::H, v2(0.0, 0.0), v2(0.0, 0.0), v2(44.0, 44.0), v2(44.0, 44.0)).unwrap())
            .unwrap();
        let gloss = g.sprite_at(phone::W * 2.0, phone::H * 2.0, 0.25, |p| phone::draw_gloss(p));
        gloss_clip.Children().unwrap().InsertAtTop(&gloss).unwrap();
        rig.Children().unwrap().InsertAtTop(&gloss_clip).unwrap();
        let isl_ring = g.sprite(240.0, 38.0, |_| {});
        isl_ring.SetOpacity(0.0).unwrap();
        rig.Children().unwrap().InsertAtTop(&isl_ring).unwrap();
        let island = g.sprite(10.0, 10.0, |_| {});
        rig.Children().unwrap().InsertAtTop(&island).unwrap();

        // rail + console (2D, inside the stage clip)
        let rail = g.sprite(RAIL_W, RAIL_H, |_| {});
        rail.SetOffset(v3(RAIL_X, RAIL_Y, 0.0)).unwrap();
        stage.Children().unwrap().InsertAtTop(&rail).unwrap();
        let console = g.sprite(10.0, CON_H, |_| {});
        stage.Children().unwrap().InsertAtTop(&console).unwrap();
        let menu_v = g.sprite(10.0, 10.0, |_| {});
        menu_v.SetIsVisible(false).unwrap();
        bloom.Children().unwrap().InsertAtTop(&menu_v).unwrap();
        let tip_v = g.sprite(10.0, 10.0, |_| {});
        tip_v.SetIsVisible(false).unwrap();
        bloom.Children().unwrap().InsertAtTop(&tip_v).unwrap();

        let brush = |w: f32, h: f32, r: f32, f: fn(&Painter, f32, f32, f32)| {
            let s = g.surface_at(w + 2.0 * PAD, h + 2.0 * PAD, 1.25, |p| f(p, w, h, r));
            let b = g.comp.CreateSurfaceBrushWithSurface(&s).unwrap();
            b.SetStretch(CompositionStretch::Fill).unwrap();
            b
        };
        let pin_hover = brush(wings::PIN.w, wings::PIN.h, 16.0, wings::draw_hover);
        let lib_hover = brush(wings::LIB.w, wings::LIB.h, 14.0, wings::draw_hover);
        let pin_focus = brush(wings::PIN.w, wings::PIN.h, 16.0, wings::draw_focus);
        let lib_focus = brush(wings::LIB.w, wings::LIB.h, 14.0, wings::draw_focus);
        let hit_brush = brush(wings::LIB.w, wings::LIB.h, 14.0, |p, _, _, _| wings::draw_hit(p));

        let lay = wings::layout(&m);
        let mut sc = Scene {
            g, m, lay, media, bx: 0.0, by: 0.0, root, bloom, stage, world, enter, rig, face, face_bg, island, isl_ring, isl_w: 150.0, gloss, glow2, rail, console, menu_v, tip_v,
            rows: Vec::new(), heads: Vec::new(), flow, pin_hover, lib_hover, pin_focus, lib_focus, hit_brush,
            y: 0.0, ty: 0.0, jump: None, launched: None, tilt: Tilt { x: REST.0, y: REST.1, tx: REST.0, ty: REST.1, ..Default::default() }, hold: false,
            hover: None, focus: None, focus_visible: false, menu: None, menu_kbd: false, caret: true, face_hits: Vec::new(), stack_max: 0.0,
            console_hits: Vec::new(), rail_on: None, rail_top: true, icons, missing: Vec::new(), phone_icons: HashMap::new(), wallpaper: None,
            reduce_motion: false, atlas: None, drag: None, slides: HashMap::new(),
        };
        sc.build_flow();
        sc.redraw_all();
        sc
    }

    pub fn set_reduce_motion(&mut self, r: bool) {
        self.reduce_motion = r;
        if r {
            self.tilt = Tilt::default();
        }
    }

    // ---------- the drum ----------
    fn icon_for(&mut self, i: usize, logical: f32) -> (Option<Bitmap>, f32) {
        // whole device pixels only: pick the supported size nearest to logical * scale
        let want = logical * self.g.scale;
        let px = [16u32, 20, 24, 32, 40, 48, 64, 96].iter().copied().min_by(|a, b| ((*a as f32) - want).abs().total_cmp(&((*b as f32) - want).abs())).unwrap();
        let a = &self.m.apps[i];
        let key = (a.id.clone(), px);
        // icons load off the UI thread (~16 ms each): a missing one is queued and the tile redrawn later
        let b = match self.icons.get(&key) {
            Some(b) => b.as_ref().map(|b| Bitmap { width: b.width, height: b.height, bgra: b.bgra.clone() }),
            None => {
                if !self.missing.iter().any(|(e, p)| e.id == a.id && *p == px) {
                    self.missing.push((a.clone(), px));
                }
                None
            }
        };
        (b, px as f32 / self.g.scale)
    }
    /// QA: load every queued icon now, then redraw the drum.
    pub fn load_icons_sync(&mut self) {
        let miss = std::mem::take(&mut self.missing);
        if miss.is_empty() {
            return;
        }
        for (a, px) in miss {
            let b = crate::sys::apps::icon(&a, px);
            self.icons.insert((a.id.clone(), px), b);
        }
        self.build_flow();
    }

    pub fn build_flow(&mut self) {
        if let Some(d) = self.drag.take() {
            d.remove(&self.bloom);
        }
        self.slides.clear();
        let _ = self.flow.Children().unwrap().RemoveAll();
        self.rows.clear();
        self.heads.clear();
        self.lay = wings::layout(&self.m);
        let rows = self.lay.rows.clone();
        let total = self.m.apps.len();
        // every tile is drawn into ONE atlas surface (a surface per tile costs ~0.7 MB of compositor memory each);
        // each sprite shows its cell through a surface brush offset
        let mut items = Vec::new();
        for row in rows.iter() {
            for cell in &row.cells {
                let pin = row.kind == RowKind::Pin;
                match cell.kind {
                    CellKind::App(i) => {
                        let (ic, d) = self.icon_for(i, if pin { 40.0 } else { 32.0 });
                        items.push((pin, cell.kind.clone(), self.m.apps[i].name.clone(), ic, d));
                    }
                    CellKind::Chip(..) => items.push((pin, cell.kind.clone(), String::new(), None, 0.0)),
                }
            }
        }
        // polish (memory): tiles are packed tight (their own size + a 2 px margin, ~40% of the old PAD-padded cells);
        // the hover/focus overlays are children placed back on the PAD frame
        let sizes: Vec<(f32, f32)> = items.iter().map(|it| if it.0 { (wings::PIN.w, wings::PIN.h) } else { (wings::LIB.w, wings::LIB.h) }).collect();
        let scale = self.g.scale;
        let pack = |over: f32| {
            let k = scale * over;
            // whole-pixel cell origins + a margin with PAD's sub-pixel phase: tiles rasterise exactly as before
            let mg = ((2.0 * k).ceil() + (PAD * k).fract()) / k;
            let limit = 2048.0 / k;
            let (mut x, mut y, mut rh, mut aw) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            let mut org = Vec::with_capacity(sizes.len());
            for &(w, h) in &sizes {
                let (cw, ch) = (((w + 2.0 * mg) * k).ceil() / k, ((h + 2.0 * mg) * k).ceil() / k);
                if x + cw > limit && x > 0.0 {
                    x = 0.0;
                    y += rh;
                    rh = 0.0;
                }
                org.push((x, y));
                x += cw;
                aw = aw.max(x);
                rh = rh.max(ch);
            }
            (org, aw.max(1.0), (y + rh).max(1.0), mg)
        };
        let mut over = 1.25f32;
        let mut pk = pack(over);
        while pk.2 * scale * over > 8000.0 && over > 0.75 {
            over -= 0.125;
            pk = pack(over);
        }
        let (org, aw, ah, mg) = pk;

        // all icons in one strip -> one D2D bitmap for the whole atlas draw
        let strip_w: u32 = items.iter().filter_map(|it| it.3.as_ref().map(|b| b.width)).sum::<u32>().max(1);
        let strip_h: u32 = items.iter().filter_map(|it| it.3.as_ref().map(|b| b.height)).max().unwrap_or(1);
        let mut strip = Bitmap { width: strip_w, height: strip_h, bgra: vec![0; (strip_w * strip_h * 4) as usize] };
        let mut srcs = Vec::with_capacity(items.len());
        let mut sx0 = 0u32;
        for it in &items {
            match &it.3 {
                Some(b) if b.bgra.len() >= (b.width * b.height * 4) as usize => {
                    for y in 0..b.height {
                        let d = ((y * strip_w + sx0) * 4) as usize;
                        let s0 = (y * b.width * 4) as usize;
                        strip.bgra[d..d + (b.width * 4) as usize].copy_from_slice(&b.bgra[s0..s0 + (b.width * 4) as usize]);
                    }
                    srcs.push(Some(rect(sx0 as f32, 0.0, b.width as f32, b.height as f32)));
                    sx0 += b.width;
                }
                _ => srcs.push(None),
            }
        }
        let draw = |p: &Painter| {

            let sb = p.make_bitmap(&strip);
            for (k, (pin, kind, name, _, d)) in items.iter().enumerate() {
                p.translate(org[k].0 + mg - PAD, org[k].1 + mg - PAD);
                let icon = match (&sb, srcs[k]) { (Some(b), Some(r)) => Some((b, r)), _ => None };
                // a tile never paints into its neighbour's cell
                unsafe { p.dc.PushAxisAlignedClip(&rect(PAD - mg, PAD - mg, sizes[k].0 + 2.0 * mg, sizes[k].1 + 2.0 * mg), windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED) };
                match kind {
                    CellKind::App(_) => wings::draw_tile(p, *pin, name, icon, *d),
                    CellKind::Chip(l, n) => wings::draw_chip(p, *l, *n),
                }
                unsafe { p.dc.PopAxisAlignedClip() };
            }
            p.reset();
        };
        // polish (memory): one atlas surface for the scene's life, redrawn in place
        let atlas = match &self.atlas {
            Some(s) => {
                self.g.draw_into(s, aw, ah, over, draw);
                s.clone()
            }
            None => {
                let s = self.g.surface_at(aw, ah, over, draw);
                self.atlas = Some(s.clone());
                s
            }
        };
        if std::env::var("HOLO_MEM").is_ok() {
            eprintln!("atlas {aw:.0}x{ah:.0} logical, over {over}, {:?} px", atlas.SizeInt32().map(|z| (z.Width, z.Height)));
        }
        let asz = atlas.SizeInt32().map(|z| (z.Width as f32, z.Height as f32)).unwrap_or((aw, ah));
        let (sx, sy) = (aw / asz.0, ah / asz.1); // logical units per surface pixel
        let mut k = 0usize;
        for row in rows.iter() {
            let rv = self.g.container();
            let mut cells = Vec::new();
            if row.kind == RowKind::Head {
                let heads = if self.m.pinned.is_empty() {
                    [(-30.0, true, "All apps".to_string()), (30.0, false, format!("{total} apps. Right-click one to pin it"))]
                } else {
                    [(-30.0, true, "All apps".to_string()), (30.0, false, format!("{total} apps, A to Z"))]
                };
                for (phi, big, txt) in heads {
                    let hd = self.g.surface_at(300.0, 40.0, 1.25, |p| wings::draw_head(p, &txt, big));
                    let v = self.g.comp.CreateSpriteVisual().unwrap();
                    v.SetSize(v2(300.0, 40.0)).unwrap();
                    let b = self.g.comp.CreateSurfaceBrushWithSurface(&hd).unwrap();
                    b.SetStretch(CompositionStretch::Fill).unwrap();
                    v.SetBrush(&b).unwrap();
                    v.SetTransformMatrix((wings::place(phi) * M4::t(-150.0, -20.0, 0.0)).comp()).unwrap();
                    rv.Children().unwrap().InsertAtTop(&v).unwrap();
                    self.heads.push(v);
                }
            }
            for cell in &row.cells {
                let pin = row.kind == RowKind::Pin;
                let spec = row.spec();
                let (w, h) = (spec.w + 2.0 * mg, spec.h + 2.0 * mg); // the packed cell
                let (ow, oh) = (spec.w + 2.0 * PAD, spec.h + 2.0 * PAD); // the overlays' padded frame
                let v = self.g.comp.CreateSpriteVisual().unwrap();
                v.SetSize(v2(w, h)).unwrap();
                let b = self.g.comp.CreateSurfaceBrushWithSurface(&atlas).unwrap();
                b.SetStretch(CompositionStretch::None).unwrap();
                b.SetHorizontalAlignmentRatio(0.0).unwrap();
                b.SetVerticalAlignmentRatio(0.0).unwrap();
                b.SetScale(v2(sx, sy)).unwrap();
                b.SetOffset(v2(-org[k].0, -org[k].1)).unwrap();
                k += 1;
                v.SetBrush(&b).unwrap();
                v.SetTransformMatrix((wings::place(cell.phi) * M4::t(-w / 2.0, -h / 2.0, 0.0)).comp()).unwrap();
                v.SetCenterPoint(v3(w / 2.0, h / 2.0, 0.0)).unwrap();
                let hover = self.g.comp.CreateSpriteVisual().unwrap();
                hover.SetSize(v2(ow, oh)).unwrap();
                hover.SetOffset(v3(mg - PAD, mg - PAD, 0.0)).unwrap();
                hover.SetBrush(if pin { &self.pin_hover } else { &self.lib_hover }).unwrap();
                hover.SetOpacity(0.0).unwrap();
                let focus = self.g.comp.CreateSpriteVisual().unwrap();
                focus.SetSize(v2(ow, oh)).unwrap();
                focus.SetOffset(v3(mg - PAD, mg - PAD, 0.0)).unwrap();
                focus.SetBrush(if pin { &self.pin_focus } else { &self.lib_focus }).unwrap();
                focus.SetOpacity(0.0).unwrap();
                if matches!(cell.kind, CellKind::Chip(..)) {
                    hover.SetBrush(&self.hit_brush).unwrap();
                }
                v.Children().unwrap().InsertAtTop(&hover).unwrap();
                v.Children().unwrap().InsertAtTop(&focus).unwrap();
                rv.Children().unwrap().InsertAtTop(&v).unwrap();
                cells.push(CellVis { vis: v, hover, focus });
            }
            self.flow.Children().unwrap().InsertAtTop(&rv).unwrap();
            self.rows.push(RowVis { vis: rv, cells, shown: true });
        }
        self.y = self.y.clamp(0.0, self.lay.max);
        self.ty = self.ty.clamp(0.0, self.lay.max);
        self.paint_flow();
    }

    pub fn paint_flow(&mut self) {
        for (i, r) in self.lay.rows.iter().enumerate() {
            let rv = &mut self.rows[i];
            match wings::row_paint(r.pos, self.y) {
                None => {
                    if rv.shown {
                        rv.vis.SetIsVisible(false).unwrap();
                        rv.shown = false;
                    }
                }
                Some((mtx, o)) => {
                    if !rv.shown {
                        rv.vis.SetIsVisible(true).unwrap();
                        rv.shown = true;
                    }
                    rv.vis.SetTransformMatrix(mtx.comp()).unwrap();
                    rv.vis.SetOpacity(o).unwrap();
                }
            }
        }
        self.redraw_rail(false);
    }

    pub fn scroll_to(&mut self, y: f32, instant: bool) {
        self.ty = y.clamp(0.0, self.lay.max);
        if instant || self.reduce_motion {
            self.y = self.ty;
            self.paint_flow();
        }
    }
    /// Scroll so row i is inside the flat band.
    pub fn reveal(&mut self, i: usize) {
        let pos = self.lay.rows[i].pos;
        let v = pos - self.ty;
        if v < wings::TOPV {
            self.scroll_to(pos - wings::TOPV, false);
        } else if v > wings::BOTV {
            self.scroll_to(pos - wings::BOTV, false);
        }
    }
    pub fn jump_to(&mut self, l: char) {
        let Some(&i) = self.lay.chip_row.get(&l) else { return };
        self.jump = Some(l);
        let pos = self.lay.rows[i].pos;
        self.scroll_to(pos - wings::TOPV, false);
        // flash the letter tile
        if let Some(ci) = self.lay.rows[i].cells.iter().position(|c| matches!(c.kind, CellKind::Chip(x, _) if x == l)) {
            let Some(hv) = self.rows.get(i).and_then(|r| r.cells.get(ci)).map(|c| &c.hover) else { return };
            if self.reduce_motion {
                return;
            }
            let a = self.g.comp.CreateScalarKeyFrameAnimation().unwrap();
            a.InsertKeyFrame(0.0, 1.0).unwrap();
            a.InsertKeyFrameWithEasingFunction(1.0, 0.0, &self.g.easing).unwrap();
            a.SetDuration(ts(900)).unwrap();
            hv.StartAnimation(&HSTRING::from("Opacity"), &a).unwrap();
        }
    }
    /// One animation frame (dt in ms). Returns true while something still moves.
    pub fn step(&mut self, dt: f32) -> bool {
        let k = (dt / 16.667).clamp(0.25, 4.0);
        let mut moving = false;
        let t = &mut self.tilt;
        if !self.reduce_motion {
            for _ in 0..(k.round().max(1.0) as i32) {
                t.vx = (t.vx + (t.tx - t.x) * 0.075) * 0.8;
                t.vy = (t.vy + (t.ty - t.y) * 0.075) * 0.8;
                t.x += t.vx;
                t.y += t.vy;
            }
            let done = (t.tx - t.x).abs() < 0.01 && (t.ty - t.y).abs() < 0.01 && t.vx.abs() < 0.01 && t.vy.abs() < 0.01;
            if done {
                t.x = t.tx;
                t.y = t.ty;
            } else {
                moving = true;
            }
        }
        let dy = self.ty - self.y;
        if dy != 0.0 {
            self.y = if dy.abs() < 0.4 { self.ty } else { self.y + dy * (1.0 - (0.8f32).powf(k)) };
            self.paint_flow();
            if self.y != self.ty {
                moving = true;
            }
        }
        self.paint_tilt();
        if self.drag_step(k) {
            moving = true;
        }
        moving
    }
    pub fn paint_tilt(&mut self) {
        let t = self.tilt;
        self.rig.SetTransformMatrix((M4::rx(t.x) * M4::ry(t.y)).about(phone::W / 2.0, 0.0, 0.0).comp()).unwrap();
        let (gx, gy) = (t.y / MAXY, t.x / MAXX);
        self.gloss.SetOffset(v3(-140.0 + 112.0 * gx, -302.0 - 181.2 * gy, 0.0)).unwrap();
    }
    /// Pointer moved to bloom coords (x, y): aim the phone.
    pub fn aim(&mut self, x: f32, y: f32, on_face: bool) {
        if self.hold || self.reduce_motion {
            return;
        }
        let t = &mut self.tilt;
        if on_face {
            t.tx = 0.0;
            t.ty = 0.0;
        } else {
            let dx = ((x - BW / 2.0) / (BW / 2.0)).clamp(-1.0, 1.0);
            let dy = ((y - wings::CY) / (BH / 2.0)).clamp(-1.0, 1.0);
            t.ty = dx * MAXY;
            t.tx = -dy * MAXX;
        }
    }
    pub fn rest(&mut self) {
        if self.reduce_motion {
            return;
        }
        self.tilt.tx = REST.0;
        self.tilt.ty = REST.1;
    }
    pub fn reset_view(&mut self) {
        self.y = 0.0;
        self.ty = 0.0;
        self.jump = None;
        self.hold = false;
        self.menu = None;
        self.menu_v.SetIsVisible(false).unwrap();
        self.m.replying = None;
        self.m.reply_text.clear();
        self.m.stack_scroll = 0.0;
        self.tilt = if self.reduce_motion { Tilt::default() } else { Tilt { x: REST.0, y: REST.1, tx: REST.0, ty: REST.1, ..Default::default() } };
        self.paint_flow();
        self.paint_tilt();
    }

    // ---------- entrance (pointer open): the bar's pill morphs into the shape ----------
    /// Set every entrance property for time `t` ms since the open. Returns true when finished.
    /// Driven by the frame loop (and by QA for a mid-morph still), so the exact CSS easing is kept.
    pub fn entrance_at(&mut self, t: f32) -> bool {
        use super::math::ease_out;
        let q = |delay: f32, dur: f32| ease_out(((t - delay) / dur).clamp(0.0, 1.0));
        if self.reduce_motion {
            let o = (t / 140.0).clamp(0.0, 1.0);
            self.bloom.SetOpacity(o).unwrap();
            if o >= 1.0 {
                self.entrance_clear();
                return true;
            }
            return false;
        }
        // the bloom clip: inset(8 575 658 575 round 17) -> inset(0 -40 -80 -40 round 0) over 300 ms
        let p = q(0.0, 300.0);
        let lerp = |a: f32, b: f32| a + (b - a) * p;
        let (l, tp, r, b) = (lerp(575.0, -40.0), lerp(8.0, 0.0), lerp(BW - 575.0, BW + 40.0), lerp(BH - 658.0, BH + 80.0));
        let rad = lerp(17.0, 0.0);
        let clip = self.g.comp.CreateRectangleClipWithSidesAndRadius(l, tp, r, b, v2(rad, rad), v2(rad, rad), v2(rad, rad), v2(rad, rad)).unwrap();
        self.bloom.SetClip(&clip).unwrap();
        // the phone drops in: opacity 0, translateY(-40px) rotateX(-6deg) -> rest, 280 ms after 30 ms
        let e = q(30.0, 280.0);
        self.enter.SetOpacity(e).unwrap();
        self.enter.SetTransformMatrix((M4::t(0.0, -40.0 * (1.0 - e), 0.0) * M4::rx(-6.0 * (1.0 - e))).about(phone::W / 2.0, phone::H / 2.0, 0.0).comp()).unwrap();
        // the wings: each tile rises from translateZ(-160px), staggered from the phone outwards
        for (ri, row) in self.lay.rows.iter().enumerate() {
            for (ci, cell) in row.cells.iter().enumerate() {
                let w = q(40.0 + cell.k as f32 * 16.0, 230.0);
                let Some(cv) = self.rows.get(ri).and_then(|r| r.cells.get(ci)) else { continue };
                cv.vis.SetOpacity(w).unwrap();
                cv.vis.SetOffset(v3(0.0, 0.0, -160.0 * (1.0 - w))).unwrap();
            }
        }
        let f = q(90.0, 220.0);
        self.rail.SetOpacity(f).unwrap();
        self.console.SetOpacity(f).unwrap();
        for h in &self.heads {
            h.SetOpacity(f).unwrap();
        }
        if t >= 320.0 {
            self.entrance_clear();
            return true;
        }
        false
    }
    /// Final state of every entrance property (also the keyboard open: no animation at all).
    pub fn entrance_clear(&mut self) {
        let _ = self.bloom.SetClip(None::<&CompositionClip>);
        self.bloom.SetOpacity(1.0).unwrap();
        self.enter.SetOpacity(1.0).unwrap();
        self.enter.SetTransformMatrix(IDENT).unwrap();
        for rv in &self.rows {
            for cv in &rv.cells {
                cv.vis.SetOpacity(1.0).unwrap();
                cv.vis.SetOffset(v3(0.0, 0.0, 0.0)).unwrap();
            }
        }
        self.rail.SetOpacity(1.0).unwrap();
        self.console.SetOpacity(1.0).unwrap();
        for h in &self.heads {
            h.SetOpacity(1.0).unwrap();
        }
    }

    // ---------- redraws ----------
    pub fn redraw_all(&mut self) {
        self.redraw_face();
        self.redraw_island();
        self.redraw_rail(true);
        self.redraw_console();
        self.paint_tilt();
        self.apply_call_state();
    }

    pub fn redraw_face(&mut self) {
        let hv = match &self.hover { Some(Target::Phone(p)) => Some(p.clone()), _ => None };
        let fo = match (&self.focus, self.focus_visible) { (Some(Target::Phone(p)), true) => Some(p.clone()), _ => None };
        let mut hits = Vec::new();
        let mut maxs = 0.0;
        // phone app icons (cached decode)
        for a in &self.m.phone_apps {
            if !self.phone_icons.contains_key(&a.pkg) {
                let px = (44.0 * self.g.scale).round() as u32;
                let b = a.icon_png.as_ref().and_then(|p| crate::sys::apps::image_file(p, px));
                self.phone_icons.insert(a.pkg.clone(), b);
            }
        }
        let icons = &self.phone_icons;
        let lookup = |pkg: &str| icons.get(pkg).and_then(|b| b.as_ref().map(|b| Bitmap { width: b.width, height: b.height, bgra: b.bgra.clone() }));
        let ui = phone::FaceUi { hover: hv.as_ref(), focus: fo.as_ref(), phone_icons: &lookup, caret: self.caret };
        let m = &self.m;
        if let Ok(b) = self.face.Brush().and_then(|b| b.cast::<CompositionSurfaceBrush>()) {
            self.g.redraw_brush(&b, phone::W, phone::H, 1.0, |p| {
                let (h, mx) = phone::draw_face(p, m, &ui);
                hits = h;
                maxs = mx;
            });
        }
        self.face_hits = hits;
        self.stack_max = maxs.max(0.0);
        if self.m.stack_scroll > self.stack_max {
            self.m.stack_scroll = self.stack_max;
        }
    }

    pub fn redraw_island(&mut self) {
        let m = &self.m;
        let mut w = 150.0;
        self.g.measure_with(|p| w = phone::island_width(p, m));
        self.isl_w = w;
        let pad = ISL_PAD;
        self.g.redraw(&self.island, w + 2.0 * pad, 34.0 + 2.0 * pad, |p| phone::draw_island(p, m, w, pad));
        // counter-scale so the pill keeps the bar's exact size on small/large screens (CSS: scale 1/media about 50% -8px)
        let inv = 1.0 / self.media;
        let cx = phone::W / 2.0;
        let place = (M4::s(inv, inv, 1.0)).about(cx, -8.0, 0.0) * M4::t(cx - w / 2.0 - pad, 8.0 - pad, 0.0);
        self.island.SetTransformMatrix(place.comp()).unwrap();
        // the ring pulse when ringing
        let rw = w + 4.0;
        self.g.redraw(&self.isl_ring, rw + 4.0, 42.0, |p| p.ring(2.0, 2.0, rw, 38.0, 19.0, 1.5, Rgba::hex(0xa184ff)));
        self.isl_ring.SetTransformMatrix((M4::s(inv, inv, 1.0).about(cx, -8.0, 0.0) * M4::t(cx - rw / 2.0 - 2.0, 4.0, 0.0)).comp()).unwrap();
        self.isl_ring.SetCenterPoint(v3(rw / 2.0 + 2.0, 21.0, 0.0)).unwrap();
    }

    /// Glow, rim and ring pulse for ringing / live calls.
    pub fn apply_call_state(&mut self) {
        let ringing = self.m.call_ringing();
        let live = self.m.call_live();
        let c = &self.g.comp;
        let _ = self.glow2.StopAnimation(&HSTRING::from("Opacity"));
        let _ = self.isl_ring.StopAnimation(&HSTRING::from("Opacity"));
        let _ = self.isl_ring.StopAnimation(&HSTRING::from("Scale"));
        if ringing && !self.reduce_motion {
            let a = c.CreateScalarKeyFrameAnimation().unwrap();
            a.InsertKeyFrame(0.0, 0.45).unwrap();
            a.InsertKeyFrame(1.0, 1.0).unwrap();
            a.SetDuration(ts(1400)).unwrap();
            a.SetIterationBehavior(AnimationIterationBehavior::Forever).unwrap();
            a.SetDirection(AnimationDirection::Alternate).unwrap();
            self.glow2.StartAnimation(&HSTRING::from("Opacity"), &a).unwrap();
            let o = c.CreateScalarKeyFrameAnimation().unwrap();
            o.InsertKeyFrame(0.0, 0.9).unwrap();
            o.InsertKeyFrameWithEasingFunction(1.0, 0.0, &self.g.easing).unwrap();
            o.SetDuration(ts(1400)).unwrap();
            o.SetIterationBehavior(AnimationIterationBehavior::Forever).unwrap();
            self.isl_ring.StartAnimation(&HSTRING::from("Opacity"), &o).unwrap();
            let sa = c.CreateVector3KeyFrameAnimation().unwrap();
            sa.InsertKeyFrame(0.0, v3(1.0, 1.0, 1.0)).unwrap();
            sa.InsertKeyFrameWithEasingFunction(1.0, v3(1.08, 1.4, 1.0), &self.g.easing).unwrap();
            sa.SetDuration(ts(1400)).unwrap();
            sa.SetIterationBehavior(AnimationIterationBehavior::Forever).unwrap();
            self.isl_ring.StartAnimation(&HSTRING::from("Scale"), &sa).unwrap();
        } else {
            self.glow2.SetOpacity(if ringing || live { 1.0 } else { 0.0 }).unwrap();
            self.isl_ring.SetOpacity(if ringing { 0.7 } else { 0.0 }).unwrap();
            self.isl_ring.SetScale(v3(1.0, 1.0, 1.0)).unwrap();
        }
        // the phone's outer glow while a call rings or runs
        if ringing || live {
            let sh = c.CreateDropShadow().unwrap();
            sh.SetBlurRadius(50.0).unwrap();
            sh.SetOffset(v3(0.0, 22.0, 0.0)).unwrap();
            sh.SetColor(Rgba::rgba(98, 84, 255, 1.0).ui()).unwrap();
            sh.SetOpacity(0.55).unwrap();
            sh.SetMask(&self.face_bg.Brush().unwrap()).unwrap();
            self.face_bg.SetShadow(&sh).unwrap();
        } else {
            let _ = self.face_bg.SetShadow(None::<&CompositionShadow>);
        }
    }

    pub fn redraw_rail(&mut self, force: bool) {
        let on = wings::rail_letter(&self.lay, self.y, self.jump);
        let top = self.lay.at_top(self.ty);
        let hv = match &self.hover { Some(Target::Rail(c)) => Some(*c), Some(Target::RailAll) => Some('*'), _ => None };
        let fo = match (&self.focus, self.focus_visible) { (Some(Target::Rail(c)), true) => Some(*c), (Some(Target::RailAll), true) => Some('*'), _ => None };
        if !force && on == self.rail_on && top == self.rail_top {
            return;
        }
        self.rail_on = on;
        self.rail_top = top;
        let present = self.lay.letters.clone();
        let total = self.m.apps.len();
        self.g.redraw(&self.rail, RAIL_W, RAIL_H, |p| {
            p.fill(0.0, 0.0, RAIL_W, RAIL_H, 19.0, Rgba::rgba(255, 255, 255, 0.05));
            // All / Top
            let ab = if hv == Some('*') { 0.14 } else { 0.09 };
            p.fill(4.0, 6.0, 32.0, 40.0, 15.0, Rgba::rgba(255, 255, 255, ab));
            if top {
                p.text_mid(&Text::new("All", 12.0, Rgba::hex(0xc3c8de)).display().w(600).center(), 4.0, 6.0 + 13.0, 32.0);
                let n = total.to_string();
                p.text_mid(&Text::new(&n, 12.0, Rgba::hex(0xffffff)).display().w(600).center().tab(), 4.0, 6.0 + 27.0, 32.0);
            } else {
                p.text_mid(&Text::new("Top", 12.0, Rgba::hex(0xffffff)).display().w(600).center(), 4.0, 6.0 + 20.0, 32.0);
            }
            if fo == Some('*') {
                p.ring(2.0, 4.0, 36.0, 44.0, 17.0, 2.0, Rgba::hex(0xc9d3ff));
            }
            for (i, l) in LETTERS.chars().enumerate() {
                let y = 6.0 + 44.0 + i as f32 * 19.0;
                let has = present.contains(&l);
                let s = l.to_string();
                let col = if !has {
                    Rgba::rgba(255, 255, 255, 0.22)
                } else if on == Some(l) || hv == Some(l) {
                    Rgba::hex(0xffffff)
                } else {
                    Rgba::hex(0xc3c8de)
                };
                if has && on == Some(l) {
                    p.fill(4.0, y, 32.0, 18.0, 9.0, Rgba::hex(0x4d5cf0));
                } else if has && hv == Some(l) {
                    p.fill(4.0, y, 32.0, 18.0, 9.0, Rgba::rgba(255, 255, 255, 0.09));
                }
                p.text_mid(&Text::new(&s, 12.0, col).display().w(600).center(), 4.0, y + 9.0, 32.0);
                if fo == Some(l) {
                    p.ring(3.0, y - 1.0, 34.0, 20.0, 10.0, 1.5, Rgba::hex(0xc9d3ff));
                }
            }
        });
    }

    pub fn redraw_console(&mut self) {
        let user = self.m.user.clone();
        let pic = self.m.user_pic.as_ref().map(|b| Bitmap { width: b.width, height: b.height, bgra: b.bgra.clone() });
        let mut w = 300.0;
        let mut me_w = 100.0;
        self.g.measure_with(|p| {
            let r = console_layout(p, &user);
            w = r.0;
            me_w = r.1;
        });
        let hv = self.hover.clone();
        let fo = if self.focus_visible { self.focus.clone() } else { None };
        let mut hits = Vec::new();
        self.g.redraw(&self.console, w, CON_H, |p| {
            p.fill(0.0, 0.0, w, CON_H, 24.0, Rgba::hex(0x000000));
            p.ring(0.0, 0.0, w, CON_H, 24.0, 1.0, Rgba::rgba(255, 255, 255, 0.07));
            let mut x = 4.0;
            let hi = |t: &Target| hv.as_ref() == Some(t);
            let ring = |t: &Target, x: f32, w: f32| {
                if fo.as_ref() == Some(t) {
                    p.ring(x - 1.0, 3.0, w + 2.0, 42.0, 21.0, 2.0, Rgba::hex(0xc9d3ff));
                }
            };
            // me
            if hi(&Target::Me) { p.fill(x, 4.0, me_w, 40.0, 20.0, Rgba::rgba(255, 255, 255, 0.09)); }
            match &pic {
                Some(b) => p.clipped(x + 4.0, 8.0, 32.0, 32.0, 16.0, || p.bitmap(b, x + 4.0, 8.0, 32.0, 32.0, 1.0)),
                None => {
                    let g = p.css_linear(x + 4.0, 8.0, 32.0, 32.0, 135.0, &[(0.0, Rgba::hex(0x7d8cff)), (1.0, Rgba::hex(0x6a3fd6))]);
                    p.rrect(x + 4.0, 8.0, 32.0, 32.0, 16.0, &g);
                    let ini: String = user.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                    p.text_mid(&Text::new(&ini, 13.0, Rgba::hex(0xffffff)).w(700).center(), x + 4.0, 24.0, 32.0);
                }
            }
            p.text_mid(&Text::new(&user, 13.0, Rgba::hex(0xeef0f8)), x + 4.0 + 32.0 + 9.0, 24.0, me_w);
            ring(&Target::Me, x, me_w);
            hits.push((rect(x, 4.0, me_w, 40.0), Target::Me));
            x += me_w + 2.0;
            p.fill(x + 4.0, 13.0, 1.0, 22.0, 0.0, Rgba::rgba(255, 255, 255, 0.12));
            x += 9.0 + 2.0;
            for (i, (g, _, _)) in PLACES.iter().enumerate() {
                let t = Target::Place(i);
                if hi(&t) { p.fill(x, 4.0, 40.0, 40.0, 20.0, Rgba::rgba(255, 255, 255, 0.09)); }
                p.icon(*g, x + 20.0, 24.0, 16.0, Rgba::hex(0xcfd4ec));
                ring(&t, x, 40.0);
                hits.push((rect(x, 4.0, 40.0, 40.0), t));
                x += 40.0 + 2.0;
            }
            p.fill(x + 4.0, 13.0, 1.0, 22.0, 0.0, Rgba::rgba(255, 255, 255, 0.12));
            x += 9.0 + 2.0;
            let t = Target::Power;
            if hi(&t) { p.fill(x, 4.0, 40.0, 40.0, 20.0, Rgba::rgba(255, 255, 255, 0.09)); }
            p.icon('\u{E7E8}', x + 20.0, 24.0, 16.0, Rgba::hex(0xcfd4ec));
            ring(&t, x, 40.0);
            hits.push((rect(x, 4.0, 40.0, 40.0), t));
        });
        let cx = STW / 2.0 - w / 2.0;
        self.console.SetOffset(v3(cx, CON_Y, 0.0)).unwrap();
        self.console_hits = hits.into_iter().map(|(r, t)| (D2D_RECT_F { left: r.left + cx, right: r.right + cx, top: r.top + CON_Y, bottom: r.bottom + CON_Y }, t)).collect();
    }

    pub fn open_menu(&mut self, items: Vec<menu::Item>, x: f32, y: f32, app: Option<usize>, kbd: bool) {
        let mut mn = Menu { items, x, y, sel: 0, hover: None, app, w: menu::W };
        self.g.measure_with(|p| mn.w = mn.width(p));
        let h = mn.height();
        mn.x = mn.x.clamp(8.0, BW - mn.w - 8.0);
        mn.y = mn.y.clamp(8.0, BH + 60.0 - h);
        self.menu = Some(mn);
        self.menu_kbd = kbd;
        self.redraw_menu();
    }
    pub fn close_menu(&mut self) {
        self.menu = None;
        self.menu_v.SetIsVisible(false).unwrap();
    }
    pub fn redraw_menu(&mut self) {
        let Some(mn) = &self.menu else { return };
        let (w, h) = (mn.w + 2.0 * menu::PAD, mn.height() + 2.0 * menu::PAD);
        let kbd = self.menu_kbd;
        self.g.redraw(&self.menu_v, w, h, |p| mn.draw(p, kbd));
        self.menu_v.SetOffset(v3(mn.x - menu::PAD, mn.y - menu::PAD, 0.0)).unwrap();
        self.menu_v.SetIsVisible(true).unwrap();
    }

    // ---------- hover / focus visuals ----------
    fn tile_overlay(&self, t: &Target, focus: bool, on: bool) {
        if let Target::Tile(r, c) = t {
            if let Some(cv) = self.rows.get(*r).and_then(|rv| rv.cells.get(*c)) {
                let v = if focus { &cv.focus } else { &cv.hover };
                if self.reduce_motion {
                    let _ = v.SetOpacity(if on { 1.0 } else { 0.0 });
                    return;
                }
                let a = self.g.comp.CreateScalarKeyFrameAnimation().unwrap();
                a.InsertKeyFrameWithEasingFunction(1.0, if on { 1.0 } else { 0.0 }, &self.g.easing).unwrap();
                a.SetDuration(ts(180)).unwrap();
                v.StartAnimation(&HSTRING::from("Opacity"), &a).unwrap();
            }
        }
    }
    /// Launch feedback (round 3): the tile lifts toward the viewer (z +60, x1.12) and lights up, 180 ms, while Start
    /// waits to collapse. False with reduced motion (Start just fades).
    pub fn launch_pulse(&mut self, t: &Target) -> bool {
        if self.reduce_motion {
            return false;
        }
        let Target::Tile(r, c) = t else { return false };
        let Some(cv) = self.rows.get(*r).and_then(|rv| rv.cells.get(*c)) else { return false };
        let ms = super::app::LAUNCH_MS as u64;
        let s = self.g.comp.CreateVector3KeyFrameAnimation().unwrap();
        s.InsertKeyFrameWithEasingFunction(1.0, v3(1.12, 1.12, 1.0), &self.g.easing).unwrap();
        s.SetDuration(ts(ms)).unwrap();
        let _ = cv.vis.StartAnimation(&HSTRING::from("Scale"), &s);
        let o = self.g.comp.CreateVector3KeyFrameAnimation().unwrap();
        o.InsertKeyFrameWithEasingFunction(1.0, v3(0.0, 0.0, 60.0), &self.g.easing).unwrap();
        o.SetDuration(ts(ms)).unwrap();
        let _ = cv.vis.StartAnimation(&HSTRING::from("Offset"), &o);
        let g = self.g.comp.CreateScalarKeyFrameAnimation().unwrap();
        g.InsertKeyFrameWithEasingFunction(1.0, 1.0, &self.g.easing).unwrap();
        g.SetDuration(ts(ms / 2)).unwrap();
        let _ = cv.hover.StartAnimation(&HSTRING::from("Opacity"), &g);
        self.launched = Some((*r, *c));
        true
    }
    /// Put the launched tile back (Start is hidden or reopened).
    pub fn launch_reset(&mut self) {
        let Some((r, c)) = self.launched.take() else { return };
        if let Some(cv) = self.rows.get(r).and_then(|rv| rv.cells.get(c)) {
            let _ = cv.vis.StopAnimation(&HSTRING::from("Scale"));
            let _ = cv.vis.StopAnimation(&HSTRING::from("Offset"));
            let _ = cv.hover.StopAnimation(&HSTRING::from("Opacity"));
            let _ = cv.vis.SetScale(v3(1.0, 1.0, 1.0));
            let _ = cv.vis.SetOffset(v3(0.0, 0.0, 0.0));
            let _ = cv.hover.SetOpacity(0.0);
        }
    }
    /// Press feedback on a tile (scale 0.97).
    pub fn press(&self, t: &Target, down: bool) {
        if let Target::Tile(r, c) = t {
            if let Some(cv) = self.rows.get(*r).and_then(|rv| rv.cells.get(*c)) {
                let s = if down { 0.97 } else { 1.0 };
                let a = self.g.comp.CreateVector3KeyFrameAnimation().unwrap();
                a.InsertKeyFrameWithEasingFunction(1.0, v3(s, s, 1.0), &self.g.easing).unwrap();
                a.SetDuration(ts(140)).unwrap();
                cv.vis.StartAnimation(&HSTRING::from("Scale"), &a).unwrap();
            }
        }
    }
    fn refresh_owner(&mut self, t: &Option<Target>) {
        match t {
            Some(Target::Phone(_)) => self.redraw_face(),
            Some(Target::Rail(_)) | Some(Target::RailAll) => self.redraw_rail(true),
            Some(Target::Me) | Some(Target::Place(_)) | Some(Target::Power) => self.redraw_console(),
            _ => {}
        }
    }
    pub fn set_hover(&mut self, t: Option<Target>) {
        if t == self.hover {
            return;
        }
        let old = std::mem::replace(&mut self.hover, t.clone());
        if let Some(o) = &old { self.tile_overlay(o, false, false); }
        if let Some(n) = &t { self.tile_overlay(n, false, true); }
        self.refresh_owner(&old);
        if std::mem::discriminant(&old) != std::mem::discriminant(&t) || !matches!(t, Some(Target::Phone(_))) || !matches!(old, Some(Target::Phone(_))) {
            self.refresh_owner(&t);
        } else if old != t {
            // both on the phone: one redraw covers both
        }
    }
    pub fn set_focus(&mut self, t: Option<Target>, visible: bool) {
        let old = self.focus.clone();
        let old_vis = self.focus_visible;
        self.focus = t.clone();
        self.focus_visible = visible;
        if let Some(o) = &old { self.tile_overlay(o, true, false); }
        if let (Some(n), true) = (&t, visible) { self.tile_overlay(n, true, true); }
        if old != t || old_vis != visible {
            self.refresh_owner(&old);
            if t != old || !matches!(t, Some(Target::Phone(_))) {
                self.refresh_owner(&t);
            }
        }
    }

    // ---------- geometry for hit testing ----------
    /// Window device pixels -> bloom CSS pixels.
    pub fn to_bloom(&self, px: f32, py: f32) -> (f32, f32) { ((px - self.bx) / self.g.scale, (py - self.by) / self.g.scale) }
    fn world_m(&self) -> M4 { M4::persp(1400.0).about(STW / 2.0, wings::CY, 0.0) }
    pub fn face_m(&self) -> M4 {
        let t = self.tilt;
        self.world_m() * M4::t(PHX, 0.0, 0.0) * (M4::rx(t.x) * M4::ry(t.y)).about(phone::W / 2.0, 0.0, 0.0)
    }
    pub fn tile_m(&self, r: usize, c: usize) -> Option<M4> {
        let row = &self.lay.rows[r];
        let (rm, _) = wings::row_paint(row.pos, self.y)?;
        let s = row.spec();
        let cell = &row.cells[c];
        Some(self.world_m() * M4::t(STW / 2.0, wings::CY, 0.0) * rm * wings::place(cell.phi) * M4::t(-s.w / 2.0, -s.h / 2.0, 0.0))
    }
    /// Centre of a target in bloom coordinates (for geometric arrow moves and menus).
    pub fn center_of(&self, t: &Target) -> Option<(f32, f32)> {
        match t {
            Target::Tile(r, c) => {
                let m = self.tile_m(*r, *c)?;
                let s = self.lay.rows[*r].spec();
                let (x, y) = m.project(s.w / 2.0, s.h / 2.0);
                Some((x + SIDE, y))
            }
            Target::Phone(p) => {
                let h = self.face_hits.iter().find(|h| h.t == *p)?;
                let (x, y) = self.face_m().project((h.r.left + h.r.right) / 2.0, (h.r.top + h.r.bottom) / 2.0);
                Some((x + SIDE, y))
            }
            Target::Rail(_) | Target::RailAll => {
                let i = match t { Target::Rail(l) => LETTERS.find(*l).unwrap_or(0) as f32, _ => -1.0 };
                let y = if i < 0.0 { RAIL_Y + 26.0 } else { RAIL_Y + 6.0 + 44.0 + i * 19.0 + 9.0 };
                Some((SIDE + RAIL_X + RAIL_W / 2.0, y))
            }
            _ => {
                let h = self.console_hits.iter().find(|(_, x)| x == t)?;
                Some((SIDE + (h.0.left + h.0.right) / 2.0, (h.0.top + h.0.bottom) / 2.0))
            }
        }
    }
    /// The target under bloom point (x, y); None = outside Start.
    pub fn hit(&self, x: f32, y: f32) -> Option<Target> {
        if let Some(mn) = &self.menu {
            if let Some(i) = mn.item_at(x - mn.x, y - mn.y) {
                return Some(Target::MenuItem(i));
            }
            if x >= mn.x && x <= mn.x + mn.w && y >= mn.y && y <= mn.y + mn.height() {
                return Some(Target::Shape);
            }
        }
        let sx = x - SIDE;
        for (r, t) in &self.console_hits {
            if sx >= r.left && sx < r.right && y >= r.top && y < r.bottom {
                return Some(t.clone());
            }
        }
        if sx >= RAIL_X && sx < RAIL_X + RAIL_W && y >= RAIL_Y && y < RAIL_Y + RAIL_H {
            let ly = y - RAIL_Y;
            if (6.0..50.0).contains(&ly) {
                return Some(Target::RailAll);
            }
            let i = ((ly - 50.0) / 19.0).floor() as i32;
            if (0..26).contains(&i) {
                let l = LETTERS.chars().nth(i as usize).unwrap();
                if self.lay.letters.contains(&l) {
                    return Some(Target::Rail(l));
                }
            }
            return Some(Target::Shape);
        }
        // phone face
        if let Some((u, v)) = self.face_m().unproject(sx, y) {
            if (0.0..phone::W).contains(&u) && (0.0..phone::H).contains(&v) && y < BH {
                for h in self.face_hits.iter().rev() {
                    if u >= h.r.left && u < h.r.right && v >= h.r.top && v < h.r.bottom && h.t != Ph::Stack {
                        return Some(Target::Phone(h.t.clone()));
                    }
                }
                for h in &self.face_hits {
                    if h.t == Ph::Stack && u >= h.r.left && u < h.r.right && v >= h.r.top && v < h.r.bottom {
                        return Some(Target::Phone(Ph::Stack));
                    }
                }
                return Some(Target::Phone(Ph::Face));
            }
        }
        // tiles (front-most first: the drum has no overlaps, order is fine)
        if y < BH {
            for (ri, row) in self.lay.rows.iter().enumerate() {
                if !wings::row_live(row.pos, self.ty) {
                    continue;
                }
                let s = row.spec();
                for (ci, cell) in row.cells.iter().enumerate() {
                    if !matches!(cell.kind, CellKind::App(_)) {
                        continue;
                    }
                    if let Some(m) = self.tile_m(ri, ci) {
                        if let Some((u, v)) = m.unproject(sx, y) {
                            if (0.0..s.w).contains(&u) && (0.0..s.h).contains(&v) {
                                return Some(Target::Tile(ri, ci));
                            }
                        }
                    }
                }
            }
        }
        if in_shape(x, y) {
            return Some(Target::Shape);
        }
        None
    }
    pub fn face_hit_rect(&self, t: &Ph) -> Option<D2D_RECT_F> { self.face_hits.iter().find(|h| h.t == *t).map(|h| h.r) }
    /// All focusable targets (for the geometric keyboard model).
    pub fn focusables(&self) -> Vec<Target> {
        let mut v = Vec::new();
        for (ri, row) in self.lay.rows.iter().enumerate() {
            if !wings::row_live(row.pos, self.ty) {
                continue;
            }
            for (ci, c) in row.cells.iter().enumerate() {
                if matches!(c.kind, CellKind::App(_)) {
                    v.push(Target::Tile(ri, ci));
                }
            }
        }
        for h in &self.face_hits {
            if !matches!(h.t, Ph::Stack | Ph::Face | Ph::ReplyBox(_)) {
                v.push(Target::Phone(h.t.clone()));
            }
        }
        v.push(Target::RailAll);
        for l in &self.lay.letters {
            if *l != '#' {
                v.push(Target::Rail(*l));
            }
        }
        for (_, t) in &self.console_hits {
            v.push(t.clone());
        }
        v
    }
    pub fn app_of(&self, t: &Target) -> Option<usize> {
        if let Target::Tile(r, c) = t {
            if let CellKind::App(i) = self.lay.rows.get(*r)?.cells.get(*c)?.kind {
                return Some(i);
            }
        }
        None
    }
    pub fn first_tile(&self) -> Option<Target> {
        let Some(r) = self.lay.rows.iter().position(|r| r.kind == RowKind::Pin && !r.cells.is_empty()) else {
            // no pins: the first app of the library
            let r = self.lay.rows.iter().position(|r| r.kind == RowKind::Lib)?;
            let row = &self.lay.rows[r];
            let ci = row.cells.iter().enumerate().filter(|(_, c)| matches!(c.kind, CellKind::App(_))).min_by(|a, b| a.1.phi.total_cmp(&b.1.phi)).map(|x| x.0)?;
            return Some(Target::Tile(r, ci));
        };
        // the first favourite = the inner-most tile of the left wing's first column (pinned order starts there)
        let row = &self.lay.rows[r];
        let ci = row.cells.iter().enumerate().filter(|(_, c)| c.phi < 0.0).max_by(|a, b| a.1.k.cmp(&b.1.k)).map(|x| x.0).unwrap_or(0);
        Some(Target::Tile(r, ci))
    }
    /// Polish (memory): Start has been hidden for a moment (its last frame is committed): hand the driver's, D2D's and
    /// the composition device's spare allocations back. The surfaces stay, so the next open is still instant.
    pub fn release_hidden(&mut self) {
        self.g.trim();
    }
    pub fn console_x(&self) -> f32 { self.console.Offset().map(|o| o.X).unwrap_or(0.0) }
}

pub fn in_shape(x: f32, y: f32) -> bool {
    if !(0.0..BH).contains(&y) {
        return false;
    }
    if x < SIDE || x > BW - SIDE {
        return y < SIDE && (x < SIDE && ((x).powi(2) + (y - SIDE).powi(2)) > SIDE * SIDE || x > BW - SIDE && ((BW - x).powi(2) + (y - SIDE).powi(2)) > SIDE * SIDE);
    }
    let r = 60.0;
    if y > BH - r {
        let cx = if x < SIDE + r { SIDE + r } else if x > BW - SIDE - r { BW - SIDE - r } else { return true };
        return (x - cx).powi(2) + (y - (BH - r)).powi(2) <= r * r;
    }
    true
}

/// The bloom shape: the near-black body fused to the top edge with concave 24px fillets.
pub fn draw_shape_wh(p: &Painter, bw: f32, bh: f32) {
    let b: windows::Win32::Graphics::Direct2D::ID2D1Brush = p.brush(BG).into();
    let r = 60.0;
    p.path(&b, |s| unsafe {
        use windows::Win32::Graphics::Direct2D::Common::*;
        s.BeginFigure(pt(0.0, 0.0), D2D1_FIGURE_BEGIN_FILLED);
        s.AddLine(pt(bw, 0.0));
        arc(s, bw - SIDE, SIDE, SIDE, false);
        s.AddLine(pt(bw - SIDE, bh - r));
        arc(s, bw - SIDE - r, bh, r, true);
        s.AddLine(pt(SIDE + r, bh));
        arc(s, SIDE, bh - r, r, true);
        s.AddLine(pt(SIDE, SIDE));
        arc(s, 0.0, 0.0, SIDE, false);
        s.EndFigure(D2D1_FIGURE_END_CLOSED);
    });
    // inset 0 -1px 0 rgba(255,255,255,.06): a hairline along the bottom curve
    let geo = p.path_geo(|s| unsafe {
        use windows::Win32::Graphics::Direct2D::Common::*;
        s.BeginFigure(pt(SIDE + 0.5, bh - r), D2D1_FIGURE_BEGIN_HOLLOW);
        arc(s, SIDE + r, bh - 0.5, r - 0.5, false);
        s.AddLine(pt(bw - SIDE - r, bh - 0.5));
        arc(s, bw - SIDE - 0.5, bh - r, r - 0.5, false);
        s.EndFigure(D2D1_FIGURE_END_OPEN);
    });
    unsafe { p.dc.DrawGeometry(&geo, &p.brush(Rgba::rgba(255, 255, 255, 0.06)), 1.0, None) };
}
