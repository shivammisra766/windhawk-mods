//! The resident app: one hidden window kept for the whole session, opened by the Win key (sys::hook) or the dock
//! (registered HoloStart.Toggle). Input, the keyboard model, actions, timers and the vsync frame loop live here.
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Instant;

use windows::core::{w, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::gfx::*;
use super::host::{self, Host};
use super::menu::{Cmd, Menu};
use super::model::*;
use super::scene::{self, Scene, BH, BW};
use super::wings::{self, CellKind};
use crate::sys;
use crate::sys::phone::{CallState, PhoneAction, PhoneHub};

pub const WM_FRAME: u32 = WM_APP + 1;
pub const WM_PHONE: u32 = WM_APP + 2;
pub const WM_ICONS: u32 = WM_APP + 3;
const T_HANDOFF: usize = 3;
/// Polish (memory): 1.5 s after Start hides (its last frame committed), trim the graphics device's spare memory.
const T_TRIM: usize = 4;

type IconBatch = Vec<((String, u32), Option<sys::apps::Bitmap>)>;
static ICON_RESULTS: std::sync::Mutex<IconBatch> = std::sync::Mutex::new(Vec::new());
const T_CLOCK: usize = 1;
const T_CARET: usize = 2;

/// Window size around the bloom (CSS px): room for the shape's shadow and the menus.
pub const WIN_W: f32 = BW + 120.0;
pub const WIN_H: f32 = BH + 110.0;

static ANIM_ON: AtomicBool = AtomicBool::new(false);
static FRAME_PENDING: AtomicBool = AtomicBool::new(false);
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);

pub struct App {
    pub host: Host,
    pub sc: Scene,
    pub hub: PhoneHub,
    pub open: bool,
    pub msg_toggle: u32,
    last_frame: Instant,
    /// Round 3: Start's bloom on the entrance timeline (0 = collapsed into the island, ENTRANCE = open). Opening and
    /// closing move along the same timeline, so a reopen mid-close (or a close mid-open) reverses smoothly.
    anim: Option<Bloom>,
    /// Start is collapsing: logically closed, its window still up until the bloom is back in the island
    pub(super) closing: bool,
    /// a launched tile is lifting: the collapse waits this long (ms)
    launch_hold: Option<f32>,
    pub(super) pressed: Option<Target>,
    /// Polish (R2-6b): where a tile was pressed (bloom px); moving 6 px from it lifts the tile for a drag.
    press_at: Option<(f32, f32)>,
    /// QA: modifier keys held for --qa-keys steps (1 Ctrl, 2 Shift, 4 Alt), ORed with the real ones.
    pub qa_mods: u8,
    /// Polish (R2-6c): tooltip state (Start + floating phone).
    pub(super) tips: super::access::Tips,
    tracking: bool,
    scale: f32,
    anim_thread: Option<std::thread::Thread>,
    /// Characters typed after the hand-off started (Some = hand-off in progress).
    handoff: Option<String>,
    /// QA (--qa-keys): no window moves, no side effects; every effect is logged instead.
    pub qa: bool,
    pub log: Vec<String>,
    /// Round 2: the floating phone (src/ui/float).
    pub float: super::float::Float,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// QA `--qa-float-real`: the App lives where the window procedure finds it, so messages the real float window
/// receives (timers, capture changes, moves) take the app's own path. Borrow it only between messages.
pub fn qa_install(app: App) { APP.with(|a| *a.borrow_mut() = Some(app)); }
pub fn qa_with<R>(f: impl FnOnce(&mut App) -> R) -> R { APP.with(|a| f(a.borrow_mut().as_mut().expect("qa app"))) }
pub fn qa_uninstall() -> Option<App> { APP.with(|a| a.borrow_mut().take()) }

pub fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

pub fn clock_strings() -> (String, String) {
    let t = unsafe { GetLocalTime() };
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    (
        format!("{:02}:{:02}", t.wHour, t.wMinute),
        format!("{}, {} {}", DAYS[t.wDayOfWeek as usize % 7], MONTHS[(t.wMonth as usize + 11) % 12], t.wDay),
    )
}

pub fn reduce_motion() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    !on.as_bool()
}

pub fn wallpaper() -> Option<sys::apps::Bitmap> {
    let mut buf = [0u16; 520];
    unsafe {
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr() as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).ok()?;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    let mut path = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n]));
    if n == 0 || !path.exists() {
        path = std::path::PathBuf::from(std::env::var("APPDATA").ok()?).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
    }
    super::capture::load_image(&path, 1000)
}

/// The media-query size class of the prototype: <= 820 px tall -> 0.86, >= 1000 -> 1.14.
pub fn media_scale(logical_h: f32) -> f32 {
    if logical_h <= 820.0 { 0.86 } else if logical_h >= 1000.0 { 1.14 } else { 1.0 }
}

pub fn new_model(apps: Vec<sys::apps::AppEntry>, pinned: Vec<String>, hub: &PhoneHub, sample: bool) -> Model {
    let (clock, date) = clock_strings();
    Model {
        apps,
        pinned,
        phone: hub.state(),
        phone_apps: hub.apps(),
        sample,
        tab: Tab::Alerts,
        ringing: false,
        replying: None,
        reply_text: String::new(),
        sent: Default::default(),
        stack_scroll: 0.0,
        user: sys::life::user_display_name(),
        user_pic: sys::life::user_picture(64),
        now_ms: now_ms(),
        clock,
        date,
        call: Default::default(),
    }
}

fn empty_model() -> Model {
    Model {
        apps: Vec::new(), pinned: Vec::new(), phone: Default::default(), phone_apps: Vec::new(), sample: false, tab: Tab::Alerts, ringing: false,
        replying: None, reply_text: String::new(), sent: Default::default(), stack_scroll: 0.0, user: String::new(), user_pic: None, now_ms: 0,
        clock: String::new(), date: String::new(), call: Default::default(),
    }
}

// ---------------------------------------------------------------- startup

pub fn main() {
    sys::life::install_crash_handling();
    let msg_toggle = unsafe { RegisterWindowMessageW(&HSTRING::from(sys::life::MSG_TOGGLE)) };
    if !sys::life::single_instance() {
        unsafe {
            if let Ok(h) = FindWindowW(&HSTRING::from(sys::life::MAIN_CLASS), None) {
                let _ = PostMessageW(h, msg_toggle, WPARAM(1), LPARAM(0));
            }
        }
        return;
    }
    // created hidden on the primary monitor; moved to the pointer's monitor on every open
    let (s, media, rect) = monitor_metrics(POINT { x: 0, y: 0 });
    let (ww, wh) = ((WIN_W * s).ceil() as i32, (WIN_H * s).ceil() as i32);
    let host = match host::create(sys::life::MAIN_CLASS, false, Some(wndproc), rect.left, rect.top, ww, wh) {
        Ok(h) => h,
        Err(_) => return,
    };
    let hwnd = host.hwnd;
    MAIN_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    let h = hwnd.0 as isize;
    let hub = PhoneHub::start(Box::new(move || unsafe {
        let _ = PostMessageW(HWND(h as _), WM_PHONE, WPARAM(0), LPARAM(0));
    }));
    let apps = sys::apps::enumerate();
    let pinned = sys::pins::load(&apps);
    let model = new_model(apps, pinned, &hub, false);
    let g = Gfx::new(host.comp.clone()).expect("graphics");
    let sc = make_scene(g, model, s, media, &host, Default::default());
    let anim = std::thread::Builder::new().name("holo-frames".into()).spawn(frame_thread).ok().map(|j| j.thread().clone());
    APP.with(|a| {
        *a.borrow_mut() = Some(App {
            host, sc, hub, open: false, msg_toggle, last_frame: Instant::now(), anim: None, closing: false, launch_hold: None, pressed: None, press_at: None, qa_mods: 0, tips: Default::default(), tracking: false, scale: s, anim_thread: anim, handoff: None, qa: false, log: Vec::new(), float: super::float::Float::new(false),
        })
    });
    APP.with(|a| if let Some(app) = a.borrow_mut().as_mut() { app.load_icons() });
    APP.with(|a| if let Some(app) = a.borrow_mut().as_mut() { app.float_init() }); // round 2: phone_open.json, restore the floating phone
    // after 3 crashes in 60 s: stay hidden and do not take the Win key (D11); the dock button still opens Start
    if !sys::life::safe_mode() {
        sys::hook::install(hwnd);
    }
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    sys::hook::uninstall();
}

fn make_scene(g: Gfx, model: Model, s: f32, media: f32, host: &Host, icons: std::collections::HashMap<(String, u32), Option<sys::apps::Bitmap>>) -> Scene {
    let mut sc = Scene::new(g, model, s, media, wallpaper(), icons);
    sc.set_reduce_motion(reduce_motion());
    // the bloom is centred in the window, its top on the window top
    sc.bx = (WIN_W - BW) / 2.0 * s;
    sc.by = 0.0;
    place_bloom(&sc);
    host.target.SetRoot(&sc.root).unwrap();
    sc
}

pub fn place_bloom(sc: &Scene) {
    let s = sc.g.scale;
    sc.bloom.SetTransformMatrix((super::math::M4::t(sc.bx, sc.by, 0.0) * super::math::M4::s(s, s, 1.0)).comp()).unwrap();
}

/// (device px per CSS px, media scale, monitor rect) for the monitor under `pt`.
fn monitor_metrics(pt: POINT) -> (f32, f32, RECT) {
    unsafe {
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let dpi = dx as f32 / 96.0;
        let lh = (mi.rcMonitor.bottom - mi.rcMonitor.top) as f32 / dpi;
        let media = media_scale(lh);
        (dpi * media, media, mi.rcMonitor)
    }
}

/// Hand the pages of a hidden Start back to Windows (idle working set target < 80 MB, D4).
fn trim_working_set() {
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

fn frame_thread() {
    loop {
        if ANIM_ON.load(Ordering::SeqCst) {
            if unsafe { windows::Win32::Graphics::Dwm::DwmFlush() }.is_err() {
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
            if !FRAME_PENDING.swap(true, Ordering::SeqCst) {
                let h = MAIN_HWND.load(Ordering::SeqCst);
                unsafe {
                    let _ = PostMessageW(HWND(h as _), WM_FRAME, WPARAM(0), LPARAM(0));
                }
            }
        } else {
            std::thread::park();
        }
    }
}

// ---------------------------------------------------------------- window procedure

/// The bloom's entrance timeline (ms at pointer speed, scene::entrance_at).
pub const ENTRANCE: f32 = 320.0;
/// Keyboard opens run the same entrance faster (user, round 3: about 240 ms).
pub const OPEN_KEYS_MS: f32 = 240.0;
/// Close = the entrance backwards, about 180 ms.
pub const CLOSE_MS: f32 = 180.0;
/// The launched tile's lift before Start collapses.
pub const LAUNCH_MS: f32 = 180.0;

/// Where the bloom is on its timeline and where it is going.
#[derive(Clone, Copy, Debug)]
pub struct Bloom { pub p: f32, pub opening: bool, pub speed: f32, pub delay: f32 }
impl Bloom {
    pub fn open(pointer: bool) -> Bloom { Bloom { p: 0.0, opening: true, speed: if pointer { 1.0 } else { ENTRANCE / OPEN_KEYS_MS }, delay: 0.0 } }
    pub fn close(from: f32, reduce: bool) -> Bloom {
        // reduced motion: the entrance is a 140 ms fade; the close runs its last part only
        let p = if reduce { from.min(140.0) } else { from };
        Bloom { p, opening: false, speed: ENTRANCE / CLOSE_MS, delay: 0.0 }
    }
    /// Advance by dt ms; true when it has arrived.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.delay > 0.0 {
            self.delay -= dt;
            return false;
        }
        if self.opening {
            self.p = (self.p + dt * self.speed).min(ENTRANCE);
            self.p >= ENTRANCE
        } else {
            self.p = (self.p - dt * self.speed).max(0.0);
            self.p <= 0.0
        }
    }
}

pub(super) unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // panics stop at the message boundary (D11): log and keep the resident process alive
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        APP.with(|a| {
            let Ok(mut b) = a.try_borrow_mut() else { return None };
            let app = b.as_mut()?;
            let r = app.on_message(hwnd, msg, wp, lp);
            app.a11y_after(hwnd, msg); // polish (R2-6c): republish the UIA snapshot (only while a client listens)
            r
        })
    }));
    match r {
        Ok(Some(v)) => v,
        Ok(None) => DefWindowProcW(hwnd, msg, wp, lp),
        Err(_) => {
            log_crash(msg);
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

fn log_crash(msg: u32) {
    use std::io::Write;
    let p = sys::paths::data_dir().join("crash.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{} ui: panic caught while handling message 0x{msg:04x}", now_ms());
    }
}

fn lparam_pt(lp: LPARAM) -> (f32, f32) { ((lp.0 & 0xffff) as i16 as f32, ((lp.0 >> 16) & 0xffff) as i16 as f32) }
fn key_down(vk: VIRTUAL_KEY) -> bool { unsafe { GetKeyState(vk.0 as i32) < 0 } }

impl App {
    /// Record a side effect; true = QA mode, the caller must not perform it.
    pub(super) fn effect(&mut self, what: String) -> bool {
        if self.qa {
            self.log.push(what);
        }
        self.qa
    }

    /// A QA app around an existing off-screen host and scene.
    pub fn new_qa(host: Host, sc: Scene, hub: PhoneHub) -> App {
        App {
            host, sc, hub, open: false, msg_toggle: 0, last_frame: Instant::now(), anim: None, closing: false, launch_hold: None, pressed: None, press_at: None, qa_mods: 0, tips: Default::default(), tracking: false, scale: 1.0,
            anim_thread: None, handoff: None, qa: true, log: Vec::new(), float: super::float::Float::new(true),
        }
    }
    pub fn qa_message(&mut self, msg: u32, wp: usize, lp: isize) { let h = self.host.hwnd; let _ = self.on_message(h, msg, WPARAM(wp), LPARAM(lp)); }
    /// QA: a message the off-screen window received for real (UIA's WM_GETOBJECT / WM_A11Y).
    pub fn qa_dispatch(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> { self.on_message(hwnd, msg, wp, lp) }
    pub fn qa_open(&mut self, pointer: bool) { self.show(pointer); }
    /// QA: run the bloom for `ms` of frames at 60 Hz (open / close / launch timelines).
    pub fn qa_frames(&mut self, ms: f32) {
        let mut t = 0.0;
        while t < ms {
            let dt = (ms - t).min(1000.0 / 60.0);
            self.bloom_step(dt);
            t += dt;
        }
    }
    pub fn qa_hide(&mut self) { self.hide(); }
    pub fn qa_closing(&self) -> bool { self.closing }

    /// One frame of the bloom (open or close). True while it still moves.
    fn bloom_step(&mut self, dt: f32) -> bool {
        let Some(mut b) = self.anim else { return false };
        let done = b.step(dt);
        self.anim = Some(b);
        let at = if b.delay > 0.0 && !b.opening { ENTRANCE.min(b.p) } else { b.p };
        self.sc.entrance_at(at);
        if done {
            self.anim = None;
            if b.opening {
                self.sc.entrance_clear();
            } else {
                self.finish_hide();
            }
            return false;
        }
        true
    }

    pub(super) fn kick(&mut self) {
        if !ANIM_ON.swap(true, Ordering::SeqCst) {
            self.last_frame = Instant::now();
        }
        if let Some(t) = &self.anim_thread {
            t.unpark();
        }
    }

    fn on_message(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        // polish (R2-6c): UI Automation for both windows
        if let Some(r) = self.a11y_message(hwnd, msg, wp, lp) {
            return Some(r);
        }
        // round 2: the floating phone's window and messages
        if let Some(r) = self.float_route(hwnd, msg, wp, lp) {
            return r;
        }
        if msg == self.msg_toggle {
            match wp.0 {
                1 => self.show(true),
                2 => self.hide(),
                _ => if self.open { self.hide() } else { self.show(true) },
            }
            return Some(LRESULT(0));
        }
        match msg {
            sys::hook::WM_HOLO_TOGGLE => {
                if self.open { self.hide() } else { self.show(false) }
                Some(LRESULT(0))
            }
            WM_FRAME => {
                FRAME_PENDING.store(false, Ordering::SeqCst);
                let now = Instant::now();
                let dt = now.duration_since(self.last_frame).as_secs_f32() * 1000.0;
                self.last_frame = now;
                let mut moving = self.sc.step(dt);
                if self.bloom_step(dt) {
                    moving = true;
                }
                let fl = self.float_frame();
                if (!moving || !(self.open || self.closing)) && !fl {
                    ANIM_ON.store(false, Ordering::SeqCst);
                }
                Some(LRESULT(0))
            }
            WM_ICONS => {
                let batch = std::mem::take(&mut *ICON_RESULTS.lock().unwrap());
                if !batch.is_empty() {
                    for (k, b) in batch {
                        self.sc.icons.insert(k, b);
                    }
                    self.sc.build_flow();
                    if self.anim.is_none() {
                        self.sc.entrance_clear();
                    }
                    let f = self.sc.focus.clone();
                    self.sc.focus = None;
                    self.sc.set_focus(f, self.sc.focus_visible);
                    if !self.open {
                        self.schedule_trim();
                    }
                }
                Some(LRESULT(0))
            }
            WM_PHONE => {
                self.refresh_phone();
                Some(LRESULT(0))
            }
            WM_ACTIVATE => {
                if (wp.0 & 0xffff) as u32 == WA_INACTIVE && self.open {
                    if self.handoff.is_some() {
                        self.finish_handoff(true);
                    } else {
                        self.hide();
                    }
                }
                Some(LRESULT(0))
            }
            WM_MOUSEACTIVATE => Some(LRESULT(MA_ACTIVATE as isize)),
            WM_MOUSEMOVE => {
                if self.float_start_move(wp, lp) {
                    return Some(LRESULT(0));
                }
                // polish (R2-6b): a pressed tile that moves 6 px lifts; a lifted tile follows the pointer
                {
                    let (px, py) = lparam_pt(lp);
                    let (x, y) = self.sc.to_bloom(px, py);
                    if self.sc.drag.is_some() {
                        if self.sc.drag_move(x, y) {
                            self.kick();
                        }
                        return Some(LRESULT(0));
                    }
                    if let (Some(t @ Target::Tile(..)), Some((x0, y0))) = (self.pressed.clone(), self.press_at) {
                        if wp.0 & 1 != 0 && self.sc.menu.is_none() && (x - x0).powi(2) + (y - y0).powi(2) > 36.0 {
                            self.press_at = None;
                            if self.sc.drag_begin(&t, x0, y0) {
                                self.sc.press(&t, false);
                                self.sc.set_hover(None);
                                self.sc.drag_move(x, y);
                                self.kick();
                                return Some(LRESULT(0));
                            }
                        }
                    }
                }
                if !self.tracking {
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe {
                        let _ = TrackMouseEvent(&mut t);
                    }
                    self.tracking = true;
                }
                let (px, py) = lparam_pt(lp);
                let (x, y) = self.sc.to_bloom(px, py);
                let t = self.sc.hit(x, y);
                let on_face = matches!(t, Some(Target::Phone(_)));
                if let (Some(mn), Some(Target::MenuItem(i))) = (&mut self.sc.menu, &t) {
                    if mn.hover != Some(*i) {
                        mn.hover = Some(*i);
                        mn.sel = *i;
                        self.sc.menu_kbd = false;
                        self.sc.redraw_menu();
                    }
                } else if self.sc.menu.is_none() {
                    let hov = match &t { Some(Target::Shape) | Some(Target::Phone(Ph::Face)) | Some(Target::Phone(Ph::Stack)) | None => None, other => other.clone() };
                    self.sc.set_hover(hov.clone());
                    self.tip_hover(hov);
                }
                if scene::in_shape(x, y) {
                    self.sc.aim(x, y, on_face);
                } else {
                    self.sc.rest();
                }
                self.kick();
                Some(LRESULT(0))
            }
            0x02A3 => {
                // WM_MOUSELEAVE
                self.tracking = false;
                self.sc.set_hover(None);
                self.tip_hover(None);
                self.sc.rest();
                self.kick();
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                self.tip_reset();
                let (px, py) = lparam_pt(lp);
                let (x, y) = self.sc.to_bloom(px, py);
                let t = self.sc.hit(x, y);
                if matches!(t, Some(Target::Phone(_))) {
                    // a press on the phone freezes its swing so a button never slides out from under a click
                    self.sc.hold = true;
                    let tl = &mut self.sc.tilt;
                    tl.tx = tl.x;
                    tl.ty = tl.y;
                    tl.vx = 0.0;
                    tl.vy = 0.0;
                }
                if let Some(t) = &t {
                    self.sc.press(t, true);
                }
                if t == Some(Target::Phone(Ph::Face)) {
                    self.float_start_press(lp); // round 2: the phone's body can be dragged out
                }
                self.press_at = if matches!(t, Some(Target::Tile(..))) { Some((x, y)) } else { None };
                self.pressed = t;
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                self.float.press_start = None;
                self.press_at = None;
                unsafe {
                    let _ = ReleaseCapture();
                }
                if self.sc.drag.is_some() {
                    // polish (R2-6b): drop: save the previewed order (nothing changes when it is the same)
                    self.pressed = None;
                    let app = self.sc.drag.as_ref().map(|d| d.app);
                    if let Some(p) = self.sc.drag_end(true) {
                        self.set_pins(p, app, false);
                    }
                    self.kick();
                    return Some(LRESULT(0));
                }
                self.sc.hold = false;
                let (px, py) = lparam_pt(lp);
                let (x, y) = self.sc.to_bloom(px, py);
                let t = self.sc.hit(x, y);
                let pressed = self.pressed.take();
                if let Some(p) = &pressed {
                    self.sc.press(p, false);
                }
                match t {
                    None => {
                        if self.sc.menu.is_some() { self.sc.close_menu() } else { self.hide() }
                    }
                    Some(t) if Some(&t) == pressed.as_ref() => {
                        if self.sc.menu.is_some() && !matches!(t, Target::MenuItem(_)) {
                            self.sc.close_menu();
                        } else {
                            self.sc.set_focus(Some(t.clone()).filter(|t| !matches!(t, Target::Shape | Target::MenuItem(_) | Target::Phone(Ph::Face) | Target::Phone(Ph::Stack))), false);
                            self.activate(&t, false);
                        }
                    }
                    _ => {
                        if self.sc.menu.is_some() { self.sc.close_menu() }
                    }
                }
                Some(LRESULT(0))
            }
            WM_RBUTTONUP => {
                let (px, py) = lparam_pt(lp);
                let (x, y) = self.sc.to_bloom(px, py);
                match self.sc.hit(x, y) {
                    Some(t @ Target::Tile(..)) => self.app_menu(&t, x, y, false),
                    None => self.hide(),
                    _ => self.sc.close_menu(),
                }
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xffff) as i16 as f32;
                let mut p = POINT { x: (lp.0 & 0xffff) as i16 as i32, y: ((lp.0 >> 16) & 0xffff) as i16 as i32 };
                unsafe {
                    let _ = ScreenToClient(hwnd, &mut p);
                }
                let (x, y) = self.sc.to_bloom(p.x as f32, p.y as f32);
                if self.sc.menu.is_some() {
                    return Some(LRESULT(0));
                }
                if matches!(self.sc.hit(x, y), Some(Target::Phone(_))) {
                    // the phone's own list scrolls
                    let s = (self.sc.m.stack_scroll - delta / 120.0 * 48.0).clamp(0.0, self.sc.stack_max);
                    if s != self.sc.m.stack_scroll {
                        self.sc.m.stack_scroll = s;
                        self.sc.redraw_face();
                    }
                } else {
                    self.sc.jump = None;
                    let ty = self.sc.ty - delta / 120.0 * 100.0;
                    self.sc.scroll_to(ty, false);
                    self.kick();
                }
                Some(LRESULT(0))
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                self.tip_reset();
                let handled = self.on_key(VIRTUAL_KEY(wp.0 as u16));
                if handled { Some(LRESULT(0)) } else { None }
            }
            WM_CHAR => {
                self.on_char(wp.0 as u32);
                Some(LRESULT(0))
            }
            WM_TIMER => {
                match wp.0 {
                    T_CLOCK => self.tick(),
                    T_HANDOFF => self.finish_handoff(false),
                    super::access::T_TIP => self.tip_show(),
                    T_TRIM => {
                        unsafe {
                            let _ = KillTimer(self.host.hwnd, T_TRIM);
                        }
                        if !self.open {
                            self.sc.release_hidden();
                            trim_working_set();
                        }
                    }
                    T_CARET => {
                        self.sc.caret = !self.sc.caret;
                        if self.sc.m.replying.is_some() {
                            self.sc.redraw_face();
                        }
                    }
                    _ => {}
                }
                Some(LRESULT(0))
            }
            WM_SETTINGCHANGE => {
                self.sc.set_reduce_motion(reduce_motion());
                None
            }
            WM_CAPTURECHANGED => {
                if self.sc.drag.is_some() {
                    self.sc.drag_end(false);
                    self.kick();
                }
                None
            }
            WM_DPICHANGED | WM_DISPLAYCHANGE => None,
            WM_CLOSE => Some(LRESULT(0)), // resident: never closed by Alt+F4
            WM_SETCURSOR => {
                unsafe {
                    let _ = SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default());
                }
                Some(LRESULT(1))
            }
            _ => None,
        }
    }

    // ---------------------------------------------------------------- open / close

    pub(super) fn show(&mut self, pointer: bool) {
        if self.open {
            return;
        }
        if self.closing {
            // reopened while collapsing: the same bloom turns around from where it is
            self.closing = false;
            self.open = true;
            self.launch_hold = None;
            self.sc.launch_reset();
            let p = self.anim.as_ref().map(|a| a.p).unwrap_or(0.0);
            let mut b = Bloom::open(pointer);
            b.p = p;
            self.anim = Some(b);
            if !self.effect(format!("reopen pointer={pointer}")) {
                unsafe {
                    force_foreground(self.host.hwnd);
                }
            }
            self.kick();
            return;
        }
        let mut cur = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut cur);
        }
        let (s, media, mon) = if self.qa { (self.scale, self.sc.media, RECT::default()) } else { monitor_metrics(cur) };
        if (s - self.scale).abs() > 0.001 || (media - self.sc.media).abs() > 0.001 {
            // new DPI or size class: rebuild the scene at the new raster scale
            let m = std::mem::replace(&mut self.sc.m, empty_model());
            let icons = std::mem::take(&mut self.sc.icons);
            let g = Gfx::new(self.host.comp.clone()).expect("graphics");
            self.sc = make_scene(g, m, s, media, &self.host, icons);
            self.scale = s;
            self.load_icons();
        }
        // centre the bloom under the bar's island (default: the monitor's top centre)
        let ww = (WIN_W * s).ceil() as i32;
        let wh = (WIN_H * s).ceil() as i32;
        let mut cx = (mon.left + mon.right) / 2;
        if let Some((l, t, r, _)) = sys::life::bar_island_rect() {
            // the bar's pill lives on this monitor: centre the bloom under it so our pill lands on it exactly
            if l >= mon.left && r <= mon.right && t >= mon.top && t < mon.bottom {
                cx = (l + r) / 2;
            }
        }
        if !self.qa {
            unsafe {
                let _ = SetWindowPos(self.host.hwnd, HWND_TOPMOST, cx - ww / 2, mon.top, ww, wh, SWP_NOACTIVATE);
            }
        }
        self.sc.root.SetOpacity(1.0).unwrap(); // a typing hand-off leaves it at 0
        self.sc.reset_view();
        self.refresh_phone_quiet();
        self.tick_quiet();
        self.sc.redraw_all();
        let first = self.sc.first_tile();
        self.sc.set_hover(None);
        self.sc.set_focus(first, !pointer);
        // Round 3 (user): EVERY open blooms out of the island, the Win key too (faster); reduced motion = a fade
        self.sc.entrance_at(0.0);
        self.anim = Some(Bloom::open(pointer));
        if !self.effect(format!("open pointer={pointer}")) {
            unsafe {
                let _ = ShowWindow(self.host.hwnd, SW_SHOW);
                force_foreground(self.host.hwnd);
                let _ = SetTimer(self.host.hwnd, T_CLOCK, 1000, None);
            }
            sys::life::bar_island(true);
            self.float.bar_sent = Some(true);
        }
        self.open = true;
        self.kick();
    }

    /// Close Start: it collapses back into the island (about 180 ms; a fade with reduced motion), then hides.
    pub(super) fn hide(&mut self) { self.hide_with(true) }

    /// Close at once (the phone was dragged out, a typing hand-off already made Start invisible).
    pub(super) fn hide_now(&mut self) { self.hide_with(false) }

    fn hide_with(&mut self, animate: bool) {
        if !self.open {
            if self.closing && !animate {
                self.finish_hide();
            }
            return;
        }
        self.open = false;
        self.tip_reset();
        self.handoff = None;
        unsafe {
            if !self.qa {
                let _ = KillTimer(self.host.hwnd, T_CARET);
            }
        }
        self.sc.close_menu();
        self.sc.m.replying = None;
        if self.sc.drag.is_some() {
            self.sc.drag_end(false);
        }
        while self.sc.drag_step(1000.0) {} // nothing slides while hidden
        self.sc.drag_step(1000.0);
        let visible = self.sc.root.Opacity().unwrap_or(1.0) > 0.0;
        if animate && visible {
            // collapse from wherever the bloom is now (mid-entrance included)
            let p = self.anim.as_ref().map(|a| a.p).unwrap_or(ENTRANCE);
            let mut b = Bloom::close(p, self.sc.reduce_motion);
            if let Some(d) = self.launch_hold.take() {
                b.delay = d;
            }
            self.anim = Some(b);
            self.closing = true;
            let _ = self.effect("close (collapse)".into());
            self.kick();
            return;
        }
        self.finish_hide();
    }

    /// The bloom is back in the island (or no animation): hide the window, give the bar its pill back, rest.
    fn finish_hide(&mut self) {
        self.closing = false;
        self.anim = None;
        ANIM_ON.store(false, Ordering::SeqCst);
        if !self.effect("close".into()) {
            unsafe {
                let _ = ShowWindow(self.host.hwnd, SW_HIDE);
                let _ = KillTimer(self.host.hwnd, T_CLOCK);
                let _ = KillTimer(self.host.hwnd, T_CARET);
            }
        }
        self.sc.launch_reset();
        self.sc.entrance_clear();
        // stop the ringing loops: nothing animates while hidden (D4)
        let ring = self.sc.m.phone.call.clone();
        self.sc.m.phone.call = CallState::Idle;
        self.sc.apply_call_state();
        self.sc.m.phone.call = ring;
        if !self.qa {
            // a phone hanging from the island keeps the bar's pill hidden (its own pill is in that spot)
            let hung = self.float.hung_open();
            sys::life::bar_island(hung);
            self.float.bar_sent = Some(hung);
            trim_working_set();
            self.schedule_trim();
        }
    }

    /// Polish (memory): trim the device once Start's last frame is committed (a trim right at hide frees little).
    fn schedule_trim(&mut self) {
        if !self.qa {
            unsafe {
                let _ = SetTimer(self.host.hwnd, T_TRIM, 1500, None);
            }
        } else {
            trim_working_set();
        }
    }

    pub(super) fn tick_quiet(&mut self) {
        let (c, d) = clock_strings();
        self.sc.m.clock = c;
        self.sc.m.date = d;
        self.sc.m.now_ms = now_ms();
    }
    fn tick(&mut self) {
        let old = (self.sc.m.clock.clone(), self.sc.m.elapsed());
        self.tick_quiet();
        if self.sc.m.guard_tick(now_ms()) {
            self.sc.apply_call_state();
            self.sc.redraw_island();
            self.sc.redraw_face();
            self.float_redraw();
        }
        if old.0 != self.sc.m.clock || (self.sc.m.call_live() && old.1 != self.sc.m.elapsed()) {
            self.sc.redraw_island();
            if self.sc.m.call_live() {
                self.sc.redraw_face();
            }
        }
    }
    fn refresh_phone_quiet(&mut self) {
        let st = self.hub.state();
        let prev_call = self.sc.m.phone.call.clone();
        self.sc.m.phone = st;
        self.sc.m.guard_report(now_ms()); // call guard: a call the user ended stays hidden until the report changes
        self.sc.m.phone_apps = self.hub.apps();
        if self.sc.m.phone.call != prev_call {
            self.sc.apply_call_state();
        }
        // drop reply state for notifications that went away
        if let Some(k) = &self.sc.m.replying {
            if self.sc.m.notif(k).is_none() {
                self.sc.m.replying = None;
            }
        }
    }
    fn refresh_phone(&mut self) {
        self.refresh_phone_quiet();
        if self.open {
            self.sc.redraw_face();
            self.sc.redraw_island();
            self.sc.apply_call_state();
        }
        self.float_refresh();
    }

    // ---------------------------------------------------------------- actions

    /// Load the queued app icons on a worker thread (~16 ms each); WM_ICONS redraws the tiles.
    fn load_icons(&mut self) {
        let miss = std::mem::take(&mut self.sc.missing);
        if miss.is_empty() {
            return;
        }
        let h = self.host.hwnd.0 as isize;
        let _ = std::thread::Builder::new().name("holo-icons".into()).spawn(move || {
            let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
            let mut batch = Vec::new();
            for (a, px) in miss {
                let b = sys::apps::icon(&a, px);
                batch.push(((a.id.clone(), px), b));
            }
            ICON_RESULTS.lock().unwrap().extend(batch);
            unsafe {
                let _ = PostMessageW(HWND(h as _), WM_ICONS, WPARAM(0), LPARAM(0));
            }
        });
    }

    fn launch(&mut self, i: usize, admin: bool) {
        let app = self.sc.m.apps[i].clone();
        self.hide();
        if self.effect(format!("launch {:?} admin={admin}", app.name)) {
            return;
        }
        // a worker thread: "Run as administrator" blocks until UAC is answered
        let _ = std::thread::Builder::new().name("holo-launch".into()).spawn(move || {
            let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
            let _ = sys::apps::launch(&app, admin);
        });
    }

    pub(super) fn act(&mut self, a: PhoneAction) {
        if !self.effect(format!("phone {a:?}")) {
            let _ = self.hub.act(a);
        }
    }

    pub(super) fn activate(&mut self, t: &Target, kbd: bool) {
        match t.clone() {
            Target::Tile(..) => {
                if let Some(i) = self.sc.app_of(t) {
                    let admin = key_down(VK_CONTROL) && key_down(VK_SHIFT);
                    // the tile lifts toward the viewer with a glow, then Start collapses (the app starts at once)
                    if self.sc.launch_pulse(t) {
                        self.launch_hold = Some(LAUNCH_MS);
                    }
                    self.launch(i, admin);
                }
            }
            Target::RailAll => {
                self.sc.jump = None;
                let top = self.sc.lay.at_top(self.sc.ty);
                let y = if top { self.sc.lay.lib_y } else { 0.0 };
                self.sc.scroll_to(y, false);
                self.kick();
            }
            Target::Rail(l) => {
                self.sc.jump_to(l);
                self.sc.redraw_rail(true);
                self.kick();
            }
            Target::Me => {
                let x = self.sc.console_x() + scene::SIDE;
                self.sc.open_menu(Menu::account(), x, BH - 20.0 - 48.0 - 120.0, None, kbd);
            }
            Target::Power => {
                let r = self.sc.center_of(t).unwrap_or((BW / 2.0, BH - 44.0));
                self.sc.open_menu(Menu::power(), r.0 - 218.0, BH - 20.0 - 48.0 - 120.0, None, kbd);
            }
            Target::Place(i) => {
                self.hide();
                if !self.effect(format!("place {}", PLACES[i].1)) {
                    let _ = sys::life::open_place(PLACES[i].2);
                }
            }
            Target::MenuItem(i) => self.run_menu(i),
            Target::Phone(p) => self.phone_action(p),
            Target::Shape => {}
        }
    }

    pub(super) fn phone_action(&mut self, p: Ph) {
        let m = &mut self.sc.m;
        match p {
            Ph::Dnd => {
                m.phone.dnd = !m.phone.dnd;
                let on = m.phone.dnd;
                self.act(PhoneAction::Dnd(on));
            }
            Ph::Ring => {
                m.ringing = !m.ringing;
                let on = m.ringing;
                self.act(PhoneAction::Ring(on));
            }
            Ph::Mirror => {
                // R2-5: Start's Mirror opens the floating phone on Mirror (not the island's panel)
                self.hide();
                self.float_open(Some(super::float::Mode::Mirror), None, true);
                return;
            }
            Ph::TabAlerts => { m.tab = Tab::Alerts; m.stack_scroll = 0.0; }
            Ph::TabApps => { m.tab = Tab::Apps; m.stack_scroll = 0.0; }
            Ph::Clear => {
                let keys: Vec<String> = m.phone.notifs.iter().map(|n| n.key.clone()).collect();
                m.phone.notifs.clear();
                m.replying = None;
                for k in keys {
                    self.act(PhoneAction::Dismiss(k));
                }
            }
            Ph::Dismiss(k) => {
                m.phone.notifs.retain(|n| n.key != k);
                if m.replying.as_deref() == Some(k.as_str()) { m.replying = None; }
                self.act(PhoneAction::Dismiss(k));
            }
            Ph::Reply(k) => {
                m.replying = Some(k.clone());
                m.reply_text.clear();
                self.sc.caret = true;
                unsafe {
                    let _ = SetTimer(self.host.hwnd, T_CARET, 530, None);
                }
                self.sc.set_focus(Some(Target::Phone(Ph::ReplyBox(k))), true);
            }
            Ph::ReplyBox(_) => {}
            Ph::Send(k) => self.send_reply(k),
            Ph::Open(k) => {
                self.act(PhoneAction::OpenNotif(k));
                self.hide();
                return;
            }
            Ph::Answer => {
                m.phone.call = CallState::Active;
                m.phone.call_started_ms = Some(now_ms());
                self.act(PhoneAction::Answer);
                self.sc.apply_call_state();
                self.sc.redraw_island();
            }
            Ph::Reject | Ph::End => {
                // call guard: send the action AND hide the card now; it stays hidden until the phone reports a change
                m.hide_call();
                self.act(if p == Ph::Reject { PhoneAction::Reject } else { PhoneAction::End });
                self.sc.apply_call_state();
                self.sc.redraw_island();
            }
            Ph::App(pkg) => {
                // R2-5: a phone app opens the floating phone mirroring that app
                self.hide();
                self.float_open(Some(super::float::Mode::Mirror), Some(pkg), true);
                return;
            }
            Ph::CallDismiss => {
                m.hide_call(); // local only: the phone stopped reporting this call
                self.sc.apply_call_state();
                self.sc.redraw_island();
            }
            Ph::Stack | Ph::Face => return,
        }
        self.sc.redraw_face();
        self.sc.redraw_island();
    }

    pub(super) fn send_reply(&mut self, k: String) {
        let text = self.sc.m.reply_text.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.act(PhoneAction::Reply { key: k.clone(), text: text.clone() });
        self.sc.m.sent.insert(k.clone(), text);
        self.sc.m.replying = None;
        self.sc.m.reply_text.clear();
        unsafe {
            let _ = KillTimer(self.host.hwnd, T_CARET);
        }
        self.sc.set_focus(Some(Target::Phone(Ph::Open(k))), self.sc.focus_visible);
        self.sc.redraw_face();
    }

    fn app_menu(&mut self, t: &Target, x: f32, y: f32, kbd: bool) {
        let Some(i) = self.sc.app_of(t) else { return };
        let pinned = self.sc.m.is_pinned(i);
        let packaged = self.sc.m.apps[i].packaged;
        self.sc.set_focus(Some(t.clone()), kbd);
        self.sc.open_menu(Menu::app(i, pinned, packaged), x, y, Some(i), kbd);
    }

    fn run_menu(&mut self, i: usize) {
        let Some(mn) = self.sc.menu.take() else { return };
        self.sc.close_menu();
        let Some(it) = mn.items.get(i) else { return };
        let app = mn.app;
        use sys::life::{Place, Session};
        match it.cmd {
            Cmd::Open => if let Some(a) = app { self.launch(a, false) },
            Cmd::Admin => if let Some(a) = app { self.launch(a, true) },
            Cmd::Location => {
                if let Some(a) = app {
                    let e = self.sc.m.apps[a].clone();
                    self.hide();
                    if !self.effect(format!("location {:?}", e.name)) {
                        let _ = sys::apps::open_location(&e);
                    }
                }
            }
            Cmd::Pin | Cmd::Unpin => {
                if let Some(a) = app {
                    let id = self.sc.m.apps[a].id.clone();
                    let mut p = self.sc.m.pinned.clone();
                    if it.cmd == Cmd::Pin { p.push(id) } else { p.retain(|x| *x != id) }
                    let vis = self.sc.focus_visible;
                    self.set_pins(p, Some(a), vis);
                }
            }
            Cmd::AccountSettings => {
                self.hide();
                if !self.effect("place Account settings".into()) {
                    let _ = sys::life::open_place(Place::AccountSettings);
                }
            }
            c => {
                let s = match c { Cmd::Lock => Session::Lock, Cmd::SignOut => Session::SignOut, Cmd::Sleep => Session::Sleep, Cmd::Restart => Session::Restart, _ => Session::ShutDown };
                self.hide();
                if !self.effect(format!("session {s:?}")) {
                    let _ = sys::life::session(s);
                }
            }
        }
    }

    /// Save a new pinned order and rebuild the drum; focus stays on `app` wherever it now lives.
    fn set_pins(&mut self, pins: Vec<String>, app: Option<usize>, visible: bool) {
        self.sc.m.pinned = pins;
        let names: Vec<String> = self.sc.m.pinned.iter().filter_map(|id| self.sc.m.by_id(id)).map(|i| self.sc.m.apps[i].name.clone()).collect();
        if !self.effect(format!("pins {} [{}]", self.sc.m.pinned.len(), names.join(", "))) {
            sys::pins::save(&self.sc.m.pinned);
        }
        self.sc.build_flow();
        self.sc.entrance_clear();
        let t = app.and_then(|a| self.find_tile(a));
        self.sc.focus = None;
        self.sc.set_focus(t, visible);
    }

    /// Polish (R2-6b): Alt+Shift+Arrow moves the focused pinned tile one slot that way (it takes that neighbour's
    /// place; at a wing's inner edge Left/Right cross to the other wing).
    fn move_pin(&mut self, vk: VIRTUAL_KEY) {
        let Some(Target::Tile(r, c)) = self.sc.focus.clone() else { return };
        let rows = &self.sc.lay.rows;
        if rows[r].kind != wings::RowKind::Pin {
            return;
        }
        let x = rows[r].cells[c].phi;
        let to = self.grid_target(r, c, vk).filter(|(r2, _)| rows[*r2].kind == wings::RowKind::Pin).or_else(|| {
            let inward = (vk == VK_RIGHT && x < 0.0) || (vk == VK_LEFT && x > 0.0);
            if !inward {
                return None;
            }
            rows[r].cells.iter().enumerate().filter(|(_, k)| k.phi.signum() != x.signum() && matches!(k.kind, CellKind::App(_))).min_by(|a, b| a.1.phi.abs().total_cmp(&b.1.phi.abs())).map(|(j, _)| (r, j))
        });
        let (Some(app), Some((r2, c2))) = (self.sc.app_of(&Target::Tile(r, c)), to) else { return };
        let Some(other) = self.sc.app_of(&Target::Tile(r2, c2)) else { return };
        let pos = |a: usize| self.sc.m.pinned.iter().position(|p| *p == self.sc.m.apps[a].id);
        let (Some(i), Some(j)) = (pos(app), pos(other)) else { return };
        let mut p = self.sc.m.pinned.clone();
        let id = p.remove(i);
        p.insert(j, id);
        self.set_pins(p, Some(app), true);
    }

    fn find_tile(&self, app: usize) -> Option<Target> {
        for (ri, r) in self.sc.lay.rows.iter().enumerate() {
            for (ci, c) in r.cells.iter().enumerate() {
                if c.kind == CellKind::App(app) {
                    return Some(Target::Tile(ri, ci));
                }
            }
        }
        None
    }

    // ---------------------------------------------------------------- keyboard

    fn on_key(&mut self, vk: VIRTUAL_KEY) -> bool {
        if !self.open {
            return false;
        }
        if self.handoff.is_some() {
            if vk == VK_ESCAPE {
                self.finish_handoff(false);
                return true;
            }
            return false; // characters arrive as WM_CHAR and are buffered
        }
        let ctrl = key_down(VK_CONTROL) || self.qa_mods & 1 != 0;
        let shift = key_down(VK_SHIFT) || self.qa_mods & 2 != 0;
        let alt = key_down(VK_MENU) || self.qa_mods & 4 != 0;
        if self.sc.drag.is_some() {
            // a drag owns the keyboard: Esc puts the tile back
            if vk == VK_ESCAPE {
                self.sc.drag_end(false);
                self.pressed = None;
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.kick();
            }
            return true;
        }
        if ctrl && shift && vk == VK_P {
            self.float_pop_out(); // round 2: Ctrl+Shift+P pops the phone out of Start
            return true;
        }
        // menus first
        if let Some(mn) = &mut self.sc.menu {
            let n = mn.items.len();
            match vk {
                VK_ESCAPE => self.sc.close_menu(),
                VK_DOWN | VK_TAB => { mn.sel = (mn.sel + 1) % n; self.sc.menu_kbd = true; self.sc.redraw_menu(); }
                VK_UP => { mn.sel = (mn.sel + n - 1) % n; self.sc.menu_kbd = true; self.sc.redraw_menu(); }
                VK_RETURN | VK_SPACE => { let i = mn.sel; self.run_menu(i); }
                _ => {}
            }
            return true;
        }
        // the inline reply box owns the keys it needs
        if let Some(k) = self.sc.m.replying.clone() {
            match vk {
                VK_ESCAPE => {
                    self.sc.m.replying = None;
                    unsafe { let _ = KillTimer(self.host.hwnd, T_CARET); }
                    self.sc.set_focus(Some(Target::Phone(Ph::Reply(k))), true);
                    self.sc.redraw_face();
                    return true;
                }
                VK_RETURN => { self.send_reply(k); return true; }
                VK_BACK => { self.sc.m.reply_text.pop(); self.sc.caret = true; self.sc.redraw_face(); return true; }
                _ => return false, // characters arrive as WM_CHAR
            }
        }
        self.sc.focus_visible = true;
        if alt && shift && matches!(vk, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) {
            self.move_pin(vk);
            return true;
        }
        match vk {
            VK_ESCAPE => self.hide(),
            VK_RETURN | VK_SPACE => {
                if let Some(t) = self.sc.focus.clone() {
                    if vk == VK_RETURN && ctrl && shift {
                        if let Some(i) = self.sc.app_of(&t) {
                            if !self.sc.m.apps[i].packaged {
                                self.launch(i, true);
                            }
                            return true;
                        }
                    }
                    self.activate(&t, true);
                }
            }
            VK_APPS | VK_F10 => {
                if vk == VK_F10 && !shift {
                    return true;
                }
                if let Some(t) = self.sc.focus.clone() {
                    if let Target::Tile(r, _) = t {
                        // bring a curled-away tile into the band first so the menu opens next to it
                        self.sc.reveal(r);
                        self.sc.y = self.sc.ty;
                        self.sc.paint_flow();
                    }
                    if let Some((x, y)) = self.sc.center_of(&t) {
                        self.app_menu(&t, x - 20.0, y + 30.0, true);
                    }
                }
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => self.arrow(vk),
            VK_PRIOR | VK_NEXT | VK_HOME | VK_END => {
                let page = 3.0 * (wings::LIB.h + wings::GAP);
                let y = match vk { VK_NEXT => self.sc.ty + page, VK_PRIOR => self.sc.ty - page, VK_HOME => 0.0, _ => self.sc.lay.max };
                self.sc.jump = None;
                self.sc.scroll_to(y, false);
                self.kick();
                if matches!(self.sc.focus, Some(Target::Tile(..)) | None) {
                    // focus the first live tile near the top of the band
                    let ty = self.sc.ty;
                    let pick = self.sc.lay.rows.iter().enumerate().find(|(_, r)| {
                        wings::row_live(r.pos, ty) && r.pos - ty >= wings::TOPV - 60.0 && r.cells.iter().any(|c| matches!(c.kind, CellKind::App(_)))
                    });
                    if let Some((ri, r)) = pick {
                        let ci = r.cells.iter().enumerate().filter(|(_, c)| matches!(c.kind, CellKind::App(_))).min_by(|a, b| a.1.phi.total_cmp(&b.1.phi)).map(|x| x.0).unwrap();
                        self.sc.set_focus(Some(Target::Tile(ri, ci)), true);
                    }
                }
            }
            VK_TAB => {
                // Tab walks the focusable list in reading order
                let all = self.sc.focusables();
                if !all.is_empty() {
                    let i = self.sc.focus.as_ref().and_then(|f| all.iter().position(|x| x == f)).unwrap_or(0);
                    let n = all.len();
                    let j = if shift { (i + n - 1) % n } else { (i + 1) % n };
                    self.focus_and_reveal(all[j].clone());
                }
            }
            _ => {
                let _ = ctrl;
                return false;
            }
        }
        true
    }

    fn on_char(&mut self, c: u32) {
        if !self.open || self.sc.menu.is_some() {
            return;
        }
        if let (Some(late), Some(ch)) = (&mut self.handoff, char::from_u32(c)) {
            // R1: every character goes to the one running hand-off (typed once, in order); `late` only keeps what it
            // refused (normally nothing), re-typed by finish_handoff
            if !ch.is_control() && (self.qa || !sys::handoff::extend(&ch.to_string())) {
                late.push(ch);
            }
            return;
        }
        let Some(ch) = char::from_u32(c) else { return };
        if self.sc.m.replying.is_some() {
            if !ch.is_control() && self.sc.m.reply_text.chars().count() < 500 {
                self.sc.m.reply_text.push(ch);
                self.sc.caret = true;
                self.sc.redraw_face();
            }
            return;
        }
        if ch.is_control() || ch == ' ' || key_down(VK_CONTROL) || key_down(VK_MENU) {
            return;
        }
        // typing hands off to Command Palette. Start vanishes at once but keeps the keyboard until Command Palette
        // takes the foreground, so characters typed while it starts are kept and re-typed after the first one.
        if let Some(late) = &mut self.handoff {
            late.push(ch);
            return;
        }
        self.sc.root.SetOpacity(0.0).unwrap();
        self.handoff = Some(String::new());
        unsafe {
            let _ = SetTimer(self.host.hwnd, T_HANDOFF, 1700, None);
            let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(ASFW_ANY);
        }
        if !self.effect(format!("handoff {ch:?}")) {
            sys::handoff::to_command_palette(ch.to_string());
        }
    }

    /// Command Palette took the foreground (or timed out): close for real and re-type what came in meanwhile.
    fn finish_handoff(&mut self, typed: bool) {
        let Some(late) = self.handoff.take() else { return };
        unsafe {
            let _ = KillTimer(self.host.hwnd, T_HANDOFF);
        }
        self.hide();
        if typed && !late.is_empty() && !self.effect(format!("late keys {late:?}")) {
            let _ = std::thread::Builder::new().name("holo-late-keys".into()).spawn(move || {
                // after the hand-off's own first character (it settles ~80 ms after the foreground change)
                std::thread::sleep(std::time::Duration::from_millis(260));
                let inputs = sys::handoff::unicode_inputs(&sys::handoff::typed_units(&late));
                unsafe {
                    SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
                }
            });
        }
    }

    pub(super) fn focus_and_reveal(&mut self, t: Target) {
        if let Target::Tile(r, _) = t {
            self.sc.reveal(r);
            self.kick();
        }
        if let Target::Phone(p) = &t {
            self.reveal_in_stack(p);
        }
        self.sc.set_focus(Some(t), true);
    }

    fn reveal_in_stack(&mut self, p: &Ph) {
        let _ = p; // the stack keeps its scroll; hits are clipped to the visible part
    }

    /// Arrows inside the wings walk the drum grid; at a wing's edge they fall through to the geometric move.
    fn arrow(&mut self, vk: VIRTUAL_KEY) {
        if let Some(Target::Tile(r, c)) = self.sc.focus.clone() {
            if let Some((ri, ci)) = self.grid_target(r, c, vk) {
                self.sc.jump = None;
                self.focus_and_reveal(Target::Tile(ri, ci));
                return;
            }
        }
        self.geo_move(vk);
    }

    /// The drum-grid neighbour of tile (r, c) in the arrow's direction (same wing first), if any.
    fn grid_target(&self, r: usize, c: usize, vk: VIRTUAL_KEY) -> Option<(usize, usize)> {
        let rows = &self.sc.lay.rows;
        let x = rows[r].cells[c].phi;
        let mut to: Option<(usize, usize)> = None;
        let apps_of = |i: usize| -> Vec<(usize, f32)> {
            rows[i].cells.iter().enumerate().filter(|(_, c)| matches!(c.kind, CellKind::App(_))).map(|(j, c)| (j, c.phi)).collect()
        };
        if vk == VK_UP || vk == VK_DOWN {
            let d: i32 = if vk == VK_DOWN { 1 } else { -1 };
            let mut i = r as i32 + d;
            while i >= 0 && (i as usize) < rows.len() && to.is_none() {
                let ts = apps_of(i as usize);
                if !ts.is_empty() {
                    let same: Vec<_> = ts.iter().filter(|t| t.1.signum() == x.signum()).cloned().collect();
                    let pool = if same.is_empty() { &ts } else { &same };
                    let best = pool.iter().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())).unwrap();
                    to = Some((i as usize, best.0));
                }
                i += d;
            }
        } else {
            let d = if vk == VK_RIGHT { 1.0 } else { -1.0 };
            let side: Vec<_> = apps_of(r).into_iter().filter(|t| t.1.signum() == x.signum() && (t.1 - x) * d > 0.0).collect();
            if let Some(b) = side.iter().min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs())) {
                to = Some((r, b.0));
            }
        }
        to
    }

    fn geo_move(&mut self, vk: VIRTUAL_KEY) {
        let all = self.sc.focusables();
        let Some(cur) = self.sc.focus.clone() else {
            if let Some(f) = self.sc.first_tile() {
                self.sc.set_focus(Some(f), true);
            }
            return;
        };
        let Some((cx, cy)) = self.sc.center_of(&cur) else { return };
        let mut best: Option<(f32, Target)> = None;
        for t in all {
            if t == cur {
                continue;
            }
            let Some((x, y)) = self.sc.center_of(&t) else { continue };
            let (dx, dy) = (x - cx, y - cy);
            // the prototype's scoring, inside a cone so Up from a wing never jumps across the bloom
            let (ok, s) = match vk {
                VK_DOWN => (dy > 4.0 && dx.abs() <= (dy * 2.5).max(160.0), dy + dx.abs() * 2.2),
                VK_UP => (dy < -4.0 && dx.abs() <= (-dy * 2.5).max(160.0), -dy + dx.abs() * 2.2),
                VK_RIGHT => (dx > 4.0 && dy.abs() <= (dx * 1.5).max(120.0), dx + dy.abs() * 3.0),
                _ => (dx < -4.0 && dy.abs() <= (-dx * 1.5).max(120.0), -dx + dy.abs() * 3.0),
            };
            if ok && best.as_ref().map(|b| s < b.0).unwrap_or(true) {
                best = Some((s, t));
            }
        }
        if let Some((_, t)) = best {
            self.focus_and_reveal(t);
        }
    }
}

/// Bring our window to the foreground even when the request came from a posted message.
unsafe fn force_foreground(hwnd: HWND) {
    if SetForegroundWindow(hwnd).as_bool() && GetForegroundWindow() == hwnd {
        return;
    }
    let fg = GetForegroundWindow();
    let fg_thread = GetWindowThreadProcessId(fg, None);
    let me = GetCurrentThreadId();
    if fg_thread != 0 && fg_thread != me {
        let _ = AttachThreadInput(fg_thread, me, true);
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = AttachThreadInput(fg_thread, me, false);
    }
    let _ = SetFocus(hwnd);
    let _ = w!("");
}

/// Keep `Target`s valid after the model changed (used by QA too).
pub fn _unused_keep(_: &Scene) {}
