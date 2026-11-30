//! The App side of the floating phone: its window (same process, same thread, same Compositor), input routing,
//! the drag-out hand-over from Start, Start/bar side effects, the mirror lifetime and phone_open.json requests.
//! The float window's class uses app::wndproc, so its messages arrive in App::on_message -> float_route.
use std::cell::RefCell;
use std::sync::Mutex;

use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::engine::Kind;
use super::liquid::{p, P, R};
use super::mirror::MState;
use super::*;
use crate::sys;
use crate::sys::mirror::MirrorEvent;
use crate::sys::phone::{CallState, PanelView, PhoneAction, PhoneKey, PhoneOpen};
use crate::ui::app::App;
use crate::ui::scene::{BH, BW, SIDE};

pub const CLASS: &str = "HoloStart.Phone";
pub const WM_FLOAT_OPEN: u32 = WM_APP + 10;
pub const WM_FLOAT_PANEL: u32 = WM_APP + 11;
pub const WM_FLOAT_MIRROR: u32 = WM_APP + 12;
const T_FCLOCK: usize = 21;
const T_FCARET: usize = 22;
const T_FRIPPLE: usize = 23;
/// after the page loaded: how long it may take to report its state (an agent without the bare mirror page never does)
const T_FPAGE: usize = 24;
/// the fold back into the island has ended: hide the window
const T_FHIDE: usize = 25;
const BLOOM_IN_MS: u64 = 260;
const BLOOM_OUT_MS: u64 = 180;
const PAGE_WAIT_MS: u32 = 6000;

static OPEN_REQ: Mutex<Option<PhoneOpen>> = Mutex::new(None);
static PANEL: Mutex<Option<(u32, Result<String, String>)>> = Mutex::new(None);
thread_local! {
    static MEV: RefCell<Vec<(u32, MirrorEvent)>> = const { RefCell::new(Vec::new()) };
}

fn lp_xy(lp: LPARAM) -> (i32, i32) { ((lp.0 & 0xffff) as i16 as i32, ((lp.0 >> 16) & 0xffff) as i16 as i32) }
fn key_down(vk: VIRTUAL_KEY) -> bool { unsafe { GetKeyState(vk.0 as i32) < 0 } }

/// The liquid window: draws only, never takes the pointer or the focus.
unsafe extern "system" fn liquid_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

impl App {
    /// After the App exists (normal mode only): take phone_open.json requests and restore a phone left out.
    pub(in crate::ui) fn float_init(&mut self) {
        let main = self.host.hwnd.0 as isize;
        self.hub.on_open(Box::new(move |o| {
            *OPEN_REQ.lock().unwrap() = Some(o);
            unsafe {
                let _ = PostMessageW(HWND(main as _), WM_FLOAT_OPEN, WPARAM(0), LPARAM(0));
            }
        }));
        if self.float.s.open {
            self.float_open(None, None, false);
        }
    }

    /// Messages for the float window (always handled here) and the float's own posted messages on the main window.
    pub(in crate::ui) fn float_route(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<Option<LRESULT>> {
        if hwnd == self.host.hwnd || hwnd.is_invalid() {
            return match msg {
                WM_FLOAT_OPEN => {
                    if let Some(o) = OPEN_REQ.lock().unwrap().take() {
                        let mode = if o.view == PanelView::Mirror { Mode::Mirror } else { Mode::Hub };
                        self.float_open(Some(mode), o.pkg, true);
                    }
                    Some(Some(LRESULT(0)))
                }
                WM_FLOAT_PANEL => {
                    self.float_panel_result();
                    Some(Some(LRESULT(0)))
                }
                WM_FLOAT_MIRROR => {
                    self.float_mirror_events();
                    Some(Some(LRESULT(0)))
                }
                _ => None,
            };
        }
        if hwnd != self.float.hwnd {
            return None;
        }
        // QA (--qa-float-real / --qa-mirror-live): the QA host window has its own procedure, so the float's posted
        // messages go to the float window instead
        if matches!(msg, WM_FLOAT_OPEN | WM_FLOAT_PANEL | WM_FLOAT_MIRROR) {
            return self.float_route(HWND::default(), msg, wp, lp);
        }
        Some(self.float_msg(hwnd, msg, wp, lp))
    }

    /// The float renders into the QA root (off-screen shots) instead of its own window. False in the app and in
    /// `--qa-float-real`, which runs the real HoloStart.Phone window + DesktopWindowTarget off-screen.
    pub(in crate::ui) fn fsim(&self) -> bool { self.qa && !self.float.real }

    /// The monitor under a physical point; `--qa-float-real`: always the off-screen fake monitor.
    fn fmon_at(&self, x: i32, y: i32) -> Mon { if self.float.real { self.float.mon } else { monitor_at(x, y) } }

    fn float_ml(&self, lp: LPARAM) -> P {
        let f = &self.float;
        if !self.qa {
            // the window moves with the phone every frame: client coordinates of a queued message are relative to
            // where the window WAS; the message's screen position is not
            let pos = unsafe { GetMessagePos() };
            let (x, y) = ((pos & 0xffff) as i16 as i32, ((pos >> 16) & 0xffff) as i16 as i32);
            return f.mon.to_ml(x, y);
        }
        let (x, y) = lp_xy(lp);
        p(f.org.x + x as f32 / f.mon.dpi, f.org.y + y as f32 / f.mon.dpi)
    }

    fn float_msg(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_MOUSEACTIVATE => Some(LRESULT(MA_ACTIVATE as isize)),
            WM_MOUSEMOVE => {
                let q = self.float_ml(lp);
                self.float_pointer(q, true);
                if !self.float.dragging() {
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe {
                        let _ = TrackMouseEvent(&mut t);
                    }
                }
                Some(LRESULT(0))
            }
            0x02A3 => {
                // WM_MOUSELEAVE
                if self.float.hover.take().is_some() {
                    self.float_redraw();
                }
                self.ftip_hover(None);
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                let q = self.float_ml(lp);
                self.float_down(q);
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                unsafe {
                    let _ = ReleaseCapture();
                }
                let q = self.float_ml(lp);
                self.float_up(q);
                Some(LRESULT(0))
            }
            WM_CAPTURECHANGED => {
                if self.float.dragging() && self.float.d.as_ref().map(|d| d.kind != Kind::Settle).unwrap_or(false) && HWND(lp.0 as _) != hwnd {
                    self.float.release(None);
                    self.float_after();
                    self.kick();
                }
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xffff) as i16 as f32;
                let (x, y) = lp_xy(lp);
                let q = self.float.mon.to_ml(x, y);
                self.float_wheel(q, delta);
                Some(LRESULT(0))
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                if self.float_key(VIRTUAL_KEY(wp.0 as u16)) { Some(LRESULT(0)) } else { None }
            }
            WM_CHAR => {
                self.float_char(wp.0 as u32);
                Some(LRESULT(0))
            }
            WM_TIMER => {
                match wp.0 {
                    T_FCLOCK => self.float_tick(),
                    T_FHIDE => {
                        unsafe {
                            let _ = KillTimer(hwnd, T_FHIDE);
                        }
                        self.float_vanished();
                    }
                    crate::ui::access::T_FTIP => self.ftip_show(),
                    T_FCARET => {
                        self.float.caret = !self.float.caret;
                        if self.sc.m.replying.is_some() {
                            self.float_redraw();
                        }
                    }
                    T_FRIPPLE => {
                        unsafe {
                            let _ = KillTimer(hwnd, T_FRIPPLE);
                        }
                        self.float.ripple = None;
                        self.float_redraw();
                    }
                    T_FPAGE => {
                        unsafe {
                            let _ = KillTimer(hwnd, T_FPAGE);
                        }
                        if !self.float.mpage && matches!(self.float.mstate, MState::Off | MState::Connecting(_)) {
                            sys::life::log("mirror: the agent page never reported its state (agent without the bare mirror page)");
                            self.float_mstate(MState::Failed("Update PCTracker on this PC to mirror here".into()));
                        }
                    }
                    _ => {}
                }
                Some(LRESULT(0))
            }
            WM_SETCURSOR => {
                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                }
                let q = self.float.mon.to_ml(pt.x, pt.y);
                let l = self.float.local(q);
                let grip = self.float.dragging() || self.float.hit_local(l.x, l.y) == Some(FT::Grip);
                let cur = if grip { if self.float.s.hung { IDC_SIZENS } else { IDC_SIZEALL } } else { IDC_ARROW };
                unsafe {
                    let _ = SetCursor(LoadCursorW(None, cur).unwrap_or_default());
                }
                Some(LRESULT(1))
            }
            WM_CLOSE => {
                self.float_close();
                Some(LRESULT(0))
            }
            WM_SETTINGCHANGE => {
                self.float.reduce_motion = crate::ui::app::reduce_motion();
                None
            }
            WM_MOVE => {
                if let Some(m) = &self.float.mirror {
                    m.parent_moved();
                }
                None
            }
            _ => None,
        }
    }

    // ------------------------------------------------------------ window

    fn float_window(&mut self) {
        let sim = self.fsim();
        let f = &mut self.float;
        f.build(&self.sc.g);
        if sim {
            // off-screen render: the float's tree lives in the QA root, above Start
            if f.target.is_none() && f.hwnd.is_invalid() {
                let root = f.vis.as_ref().unwrap().root.clone();
                let lroot = f.vis.as_ref().unwrap().lroot.clone();
                let _ = self.sc.root.Children().unwrap().InsertAtTop(&lroot);
                let _ = self.sc.root.Children().unwrap().InsertAtTop(&root);
                f.hwnd = HWND(1 as _); // marker: attached (never used as a real window in QA)
            }
            return;
        }
        if !f.hwnd.is_invalid() {
            return;
        }
        unsafe {
            let Ok(inst) = GetModuleHandleW(None) else { return };
            // QA (--qa-float-real): a class no other tool looks for (D12)
            let cls = HSTRING::from(if self.qa { "HoloStart.QAPhone" } else { CLASS });
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(crate::ui::app::wndproc),
                hInstance: inst.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassExW(&wc);
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW;
            let Ok(h) = CreateWindowExW(ex, PCWSTR(cls.as_ptr()), &HSTRING::from("Phone"), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 1, 1, None, None, inst, None) else {
                return;
            };
            // isTopmost = false: the mirror's WebView2 child must show above our composition tree
            let Ok(interop) = self.host.comp.cast::<ICompositorDesktopInterop>() else { return };
            let Ok(target) = interop.CreateDesktopWindowTarget(h, false) else { return };
            let _ = target.SetRoot(&f.vis.as_ref().unwrap().root);
            f.hwnd = h;
            f.target = Some(target);
            f.compact = true;
            // the liquid's own window: whole monitor, click-through, never activated, shown only while needed
            let lcls = HSTRING::from(if self.qa { "HoloStart.QAPhoneLiquid" } else { "HoloStart.PhoneLiquid" });
            let lwc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(liquid_proc),
                hInstance: inst.into(),
                lpszClassName: PCWSTR(lcls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&lwc);
            let lex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
            if let Ok(lh) = CreateWindowExW(lex, PCWSTR(lcls.as_ptr()), &HSTRING::from("Phone liquid"), WS_POPUP, 0, 0, 1, 1, None, None, inst, None) {
                if let Ok(lt) = interop.CreateDesktopWindowTarget(lh, true) {
                    let _ = lt.SetRoot(&f.vis.as_ref().unwrap().lroot);
                    f.lhwnd = lh;
                    f.ltarget = Some(lt);
                }
            }
        }
    }

    /// The phone window's rect for the phone where it is now (physical px): snug around it, always the same size
    /// for a layout, its origin `org` (set by place()) a fixed margin from the phone.
    fn float_wrect(&self) -> (i32, i32, i32, i32) {
        let f = &self.float;
        let l = f.lay();
        let dpi = f.mon.dpi;
        let (x, y) = f.mon.to_phys(f.org);
        (x, y, ((l.w + 2.0 * MX) * dpi).ceil() as i32, ((l.h + MT + MB) * dpi).ceil() as i32)
    }

    /// Place the windows (z-order, topmost, size, the liquid window) and push the frame.
    fn float_place_window(&mut self, show: bool) {
        let sim = self.fsim();
        if sim {
            self.float.org = p(0.0, 0.0); // QA: the render root is the whole "monitor"
        }
        self.float.place();
        if sim || self.float.hwnd.is_invalid() {
            return;
        }
        let (x, y, w, h) = self.float_wrect();
        let f = &mut self.float;
        let topmost = f.overlay || f.s.top || f.s.hung || f.last_call == CallState::Ringing;
        let mut flags = SWP_NOACTIVATE;
        if show {
            flags |= SWP_SHOWWINDOW;
        }
        f.wrect = Some((x, y, w, h));
        unsafe {
            let _ = SetWindowPos(f.hwnd, if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST }, x, y, w, h, flags);
            if !f.lhwnd.is_invalid() {
                if f.overlay {
                    let r = f.mon.rect;
                    // right under the phone (both topmost during a drag: above the bar, the phone above the liquid)
                    let _ = SetWindowPos(f.lhwnd, f.hwnd, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                } else {
                    let _ = ShowWindow(f.lhwnd, SW_HIDE);
                }
            }
        }
        self.float_mirror_bounds();
    }

    /// Per frame: move the phone window with the phone (one SetWindowPos, no resize, no z-order change). The
    /// WebView child moves with it in the same DWM frame, so nothing inside the phone ever lags or tears.
    fn float_follow(&mut self) {
        if self.fsim() || self.float.hwnd.is_invalid() || !self.float.open {
            return;
        }
        let r = self.float_wrect();
        if self.float.wrect == Some(r) {
            return;
        }
        let size_changed = self.float.wrect.map(|o| o.2 != r.2 || o.3 != r.3).unwrap_or(true);
        self.float.wrect = Some(r);
        unsafe {
            let mut fl = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER;
            if !size_changed {
                fl |= SWP_NOSIZE;
            }
            let _ = SetWindowPos(self.float.hwnd, None, r.0, r.1, r.2, r.3, fl);
        }
    }

    fn float_set_overlay(&mut self, on: bool) {
        if self.float.overlay == on {
            return;
        }
        self.float.overlay = on;
        self.float_place_window(false);
    }

    // ------------------------------------------------------------ open / close

    /// Open (or update) the floating phone. `front` = it was asked for (Start's Mirror button, phone_open.json).
    pub(in crate::ui) fn float_open(&mut self, mode: Option<Mode>, pkg: Option<String>, front: bool) {
        self.float.mirror_ok = self.fsim() || sys::mirror::available();
        if let Some(m) = mode {
            self.float.s.mode = if self.float.mirror_ok { m } else { Mode::Hub };
            if m == Mode::Hub {
                self.float.s.land = false;
            }
        }
        if pkg.is_some() && pkg != self.float.pkg {
            self.float.pkg = pkg;
            self.float_mirror_destroy(); // re-handshake with the app to show
        }
        self.float.reduce_motion = crate::ui::app::reduce_motion();
        if self.float.open {
            self.float_layout_changed();
            if front && !self.qa && !self.float.hwnd.is_invalid() {
                unsafe {
                    let _ = SetForegroundWindow(self.float.hwnd);
                }
            }
            return;
        }
        if self.float.vanishing {
            // reopened while folding away: it simply blooms out again
            self.float.vanishing = false;
            if !self.float.hwnd.is_invalid() {
                unsafe {
                    let _ = KillTimer(self.float.hwnd, T_FHIDE);
                }
            }
        }
        let f = &mut self.float;
        f.open = true;
        f.s.open = true;
        f.mon = if self.qa {
            f.mon
        } else if f.s.x != i32::MIN {
            monitor_at(f.s.x + 20, f.s.y + 20)
        } else {
            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
            }
            monitor_at(pt.x, pt.y)
        };
        if f.s.x == i32::MIN {
            let l = f.lay();
            let q = p(f.mon.w() - l.w - 28.0, 96.0);
            f.set_pos(q);
        }
        f.hung_vis = f.s.hung;
        f.overlay = false;
        f.rest();
        self.float_window();
        self.float_redraw();
        self.float_place_window(true);
        self.float_entrance();
        if !self.fsim() && !self.float.hwnd.is_invalid() {
            unsafe {
                let _ = SetTimer(self.float.hwnd, T_FCLOCK, 1000, None);
                if front && !self.qa {
                    let _ = SetForegroundWindow(self.float.hwnd);
                }
            }
        }
        self.float_sync_mirror();
        self.float_sync_bar();
        self.float_save();
    }

    fn float_entrance(&mut self) { self.float_bloom(true); }

    /// Round 3 (user): the floating phone appears and goes the Island-bloom way: it unfolds out of its own island
    /// pill (a rounded clip growing from the pill to the whole device, 260 ms, strong ease-out, opacity leading), and
    /// folds back into it when put back / hidden (180 ms). Reduced motion: opacity only.
    fn float_bloom(&mut self, show: bool) {
        let sim = self.fsim();
        let reduce = self.float.reduce_motion;
        let l = self.float.lay();
        let iw = self.float.island_w(&self.sc.g, &self.sc.m);
        let Some(vis) = &self.float.vis else { return };
        let g = &self.sc.g;
        let ts = |ms: u64| windows::Foundation::TimeSpan::from(std::time::Duration::from_millis(ms));
        let ms = if show { BLOOM_IN_MS } else { BLOOM_OUT_MS };
        let _ = vis.root.StopAnimation(&HSTRING::from("Opacity"));
        let _ = vis.root.SetOpacity(1.0);
        let _ = vis.phone.SetClip(None::<&windows::UI::Composition::CompositionClip>);
        if sim {
            return;
        }
        let o = g.comp.CreateScalarKeyFrameAnimation().unwrap();
        if show {
            o.InsertKeyFrame(0.0, 0.0).unwrap();
            o.InsertKeyFrameWithEasingFunction(if reduce { 1.0 } else { 0.45 }, 1.0, &g.easing).unwrap();
        } else {
            o.InsertKeyFrame(0.0, 1.0).unwrap();
            o.InsertKeyFrame(if reduce { 0.0 } else { 0.55 }, 1.0).unwrap();
            o.InsertKeyFrameWithEasingFunction(1.0, 0.0, &g.easing).unwrap();
        }
        o.SetDuration(ts(if reduce { 160 } else { ms })).unwrap();
        let _ = vis.root.StartAnimation(&HSTRING::from("Opacity"), &o);
        if reduce {
            return;
        }
        // the clip: island pill (phone-local) <-> the whole device plus room for its shadow
        let pill = [(l.w - iw) / 2.0, 8.0, (l.w + iw) / 2.0, 42.0, 17.0];
        let full = [-MX - FIL, -MT, l.w + MX + FIL, l.h + MB, 44.0];
        let (a, b) = if show { (pill, full) } else { (full, pill) };
        let clip = g.comp.CreateRectangleClipWithSidesAndRadius(a[0], a[1], a[2], a[3], v2(a[4], a[4]), v2(a[4], a[4]), v2(a[4], a[4]), v2(a[4], a[4])).unwrap();
        for (i, k) in ["Left", "Top", "Right", "Bottom"].iter().enumerate() {
            let an = g.comp.CreateScalarKeyFrameAnimation().unwrap();
            an.InsertKeyFrame(0.0, a[i]).unwrap();
            an.InsertKeyFrameWithEasingFunction(1.0, b[i], &g.easing).unwrap();
            an.SetDuration(ts(ms)).unwrap();
            let _ = clip.StartAnimation(&HSTRING::from(*k), &an);
        }
        for k in ["TopLeftRadius", "TopRightRadius", "BottomLeftRadius", "BottomRightRadius"] {
            let an = g.comp.CreateVector2KeyFrameAnimation().unwrap();
            an.InsertKeyFrame(0.0, v2(a[4], a[4])).unwrap();
            an.InsertKeyFrameWithEasingFunction(1.0, v2(b[4], b[4]), &g.easing).unwrap();
            an.SetDuration(ts(ms)).unwrap();
            let _ = clip.StartAnimation(&HSTRING::from(k), &an);
        }
        let _ = vis.phone.SetClip(&clip);
    }

    /// The fold back into the island ended: hide the window for real (nothing animates while hidden, D4).
    fn float_vanished(&mut self) {
        if self.qa {
            eprintln!("qa: float_vanished vanishing={} open={}", self.float.vanishing, self.float.open);
        }
        if !self.float.vanishing {
            return;
        }
        self.float.vanishing = false;
        if !self.fsim() && !self.float.hwnd.is_invalid() && !self.float.open {
            unsafe {
                let r = ShowWindow(self.float.hwnd, SW_HIDE);
                if self.qa {
                    eprintln!("qa: hidden {:?} prev {:?} visible now {} style {:x}", self.float.hwnd, r, IsWindowVisible(self.float.hwnd).as_bool(), GetWindowLongPtrW(self.float.hwnd, GWL_STYLE));
                }
            }
        }
        if let Some(vis) = &self.float.vis {
            let _ = vis.phone.SetClip(None::<&windows::UI::Composition::CompositionClip>);
            let _ = vis.root.SetOpacity(1.0);
        }
        self.float.place();
    }

    /// Put back: the phone returns to Start (window hidden, WebView2 gone, nothing animates).
    pub(in crate::ui) fn float_close(&mut self) { self.float_close_with(true) }

    fn float_close_with(&mut self, animate: bool) {
        if !self.float.open && self.float.d.is_none() {
            return;
        }
        let sim = self.fsim();
        // fold back into the island when the phone was resting on screen (not mid-drag, not from the liquid)
        let fold = animate && !sim && !self.float.hwnd.is_invalid() && self.float.d.is_none() && self.float.open
            && unsafe { IsWindowVisible(self.float.hwnd).as_bool() };
        if fold {
            if let Some(m) = &self.float.mirror {
                let r = self.float_mirror_rect();
                super::mirror::round(m.hwnd(), r.right - r.left, r.bottom - r.top, 0, false); // a WebView cannot fold
            }
            self.float_bloom(false);
        }
        if self.qa {
            eprintln!("qa: float_close fold={fold} open={} d={}", self.float.open, self.float.d.is_some());
        }
        let f = &mut self.float;
        f.open = false;
        f.s.open = false;
        f.vanishing = fold;
        f.d = None;
        f.press_start = None;
        f.clear_goo();
        f.stop_loops();
        f.hover = None;
        f.focus = None;
        f.overlay = false;
        f.wrect = None;
        if !sim && !f.hwnd.is_invalid() {
            unsafe {
                let _ = KillTimer(f.hwnd, T_FCLOCK);
                let _ = KillTimer(f.hwnd, T_FCARET);
                if fold {
                    let _ = SetTimer(f.hwnd, T_FHIDE, BLOOM_OUT_MS as u32 + 20, None);
                } else {
                    let _ = ShowWindow(f.hwnd, SW_HIDE);
                }
                if !f.lhwnd.is_invalid() {
                    let _ = ShowWindow(f.lhwnd, SW_HIDE);
                }
            }
        }
        self.float.place();
        self.float_mirror_destroy();
        self.float_sync_bar();
        self.float_save();
        let _ = self.effect("float put back".into());
    }

    /// Ctrl+Shift+P in Start: the phone pops out where it last was (hung or floating).
    pub(in crate::ui) fn float_pop_out(&mut self) {
        self.hide();
        self.float_open(None, None, true);
    }

    fn float_save(&mut self) {
        if !self.qa {
            save(&self.float.s);
        }
    }

    /// Hide our pill's twin on the bar while the phone hangs (Start hides it while open, D6).
    fn float_sync_bar(&mut self) {
        let want = self.open || self.float.hung_open();
        if self.qa || self.float.bar_sent == Some(want) {
            return;
        }
        self.float.bar_sent = Some(want);
        sys::life::bar_island(want);
    }

    fn float_layout_changed(&mut self) {
        self.float.body_drawn = None;
        if self.float.d.is_none() {
            self.float.rest();
        }
        self.float_redraw();
        self.float_place_window(false);
        self.float_sync_mirror();
        self.float_save();
    }

    pub(in crate::ui) fn float_redraw(&mut self) {
        if !self.float.open || self.float.vis.is_none() && self.float.hwnd.is_invalid() && !self.fsim() {
            return;
        }
        let sc = &mut self.sc;
        self.float.redraw(&sc.g, &mut sc.m);
    }

    /// The phone hub changed (WM_PHONE): redraw, and surface a ringing call even if the phone is behind windows.
    pub(in crate::ui) fn float_refresh(&mut self) {
        if !self.float.open {
            return;
        }
        let call = self.sc.m.phone.call.clone();
        if call != self.float.last_call {
            self.float.last_call = call;
            self.float_place_window(false);
        }
        // "Phone not connected" goes away by itself once the phone links again
        if matches!(self.float.mstate, MState::Offline(_)) && self.float.mirror.is_none() && self.sc.m.phone.link == sys::phone::Link::Connected {
            self.float.mstate = MState::Off;
            self.float_sync_mirror();
        }
        self.float_redraw();
    }

    fn float_tick(&mut self) {
        let old = (self.sc.m.clock.clone(), self.sc.m.elapsed());
        self.tick_quiet();
        if self.sc.m.guard_tick(super::super::app::now_ms()) {
            let sc = &self.sc;
            self.float.redraw_island(&sc.g, &sc.m);
            self.float_redraw();
        }
        if old.0 != self.sc.m.clock {
            let sc = &self.sc;
            self.float.redraw_island(&sc.g, &sc.m);
        }
        if self.sc.m.call_live() && old.1 != self.sc.m.elapsed() {
            self.float_redraw();
        }
    }

    // ------------------------------------------------------------ the drag-out from Start

    /// Start: the pointer went down on the phone's body (not a control). `lp` = Start window client px.
    pub(in crate::ui) fn float_start_press(&mut self, lp: LPARAM) {
        let (x, y) = lp_xy(lp);
        let (wx, wy) = self.start_origin();
        self.float.press_start = Some((wx + x, wy + y));
    }

    fn start_origin(&self) -> (i32, i32) {
        if self.fsim() {
            return (0, 0);
        }
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.host.hwnd, &mut r);
        }
        (r.left, r.top)
    }

    /// Start: pointer moved. Returns true once the phone left Start (the float window owns the drag from now on).
    pub(in crate::ui) fn float_start_move(&mut self, wp: WPARAM, lp: LPARAM) -> bool {
        let Some((sx, sy)) = self.float.press_start else { return false };
        if wp.0 & 1 == 0 {
            self.float.press_start = None;
            return false;
        }
        let (x, y) = lp_xy(lp);
        let (wx, wy) = self.start_origin();
        let (cx, cy) = (wx + x, wy + y);
        let dpi = if self.fsim() { 1.0 } else { self.fmon_at(sx, sy).dpi };
        if (((cx - sx) as f32).hypot((cy - sy) as f32)) / dpi < 10.0 {
            return true; // still a press: Start must not start hovering/tilting under it
        }
        self.float.press_start = None;
        self.float_begin_out((sx, sy), (cx, cy));
        true
    }

    /// The phone's rect on screen and Start's shape, both in the float monitor's ML.
    fn start_geometry(&self) -> (R, R) {
        let (wx, wy) = self.start_origin();
        let s = self.sc.g.scale;
        let to_ml = |bx: f32, by: f32| -> P {
            let px = wx as f32 + self.sc.bx + bx * s;
            let py = wy as f32 + self.sc.by + by * s;
            self.float.mon.to_ml(px.round() as i32, py.round() as i32)
        };
        let fm = self.sc.face_m();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (u, v) in [(0.0, 0.0), (crate::ui::phone::W, 0.0), (0.0, crate::ui::phone::H), (crate::ui::phone::W, crate::ui::phone::H)] {
            let (x, y) = fm.project(u, v);
            let q = to_ml(x + SIDE, y.min(BH));
            x0 = x0.min(q.x);
            y0 = y0.min(q.y);
            x1 = x1.max(q.x);
            y1 = y1.max(q.y);
        }
        let a = to_ml(0.0, 0.0);
        let b = to_ml(BW, BH);
        (R { left: x0, top: y0, width: x1 - x0, height: y1 - y0 }, R { left: a.x, top: a.y, width: b.x - a.x, height: b.y - a.y })
    }

    /// Physical screen points: where the press started and where the pointer is now.
    pub(in crate::ui) fn float_begin_out(&mut self, from: (i32, i32), now: (i32, i32)) {
        if !self.fsim() {
            let (wx, wy) = self.start_origin();
            let mut r = RECT::default();
            unsafe {
                let _ = GetWindowRect(self.host.hwnd, &mut r);
            }
            self.float.mon = self.fmon_at((r.left + r.right) / 2, wy.max(r.top) + 10);
            let _ = wx;
        }
        self.float.reduce_motion = crate::ui::app::reduce_motion();
        let (src, panel) = self.start_geometry();
        let a = self.float.mon.to_ml(from.0, from.1);
        let b = self.float.mon.to_ml(now.0, now.1);
        self.float.ptr = b;
        if let Some(m) = &self.float.mirror {
            m.hide();
        }
        self.float.begin_out(src, panel, a.x, a.y);
        self.float_window();
        self.float.overlay = true;
        self.float.wrect = None;
        self.float_redraw();
        self.float_place_window(true);
        if let Some(vis) = &self.float.vis {
            let _ = vis.root.StopAnimation(&HSTRING::from("Opacity"));
            let _ = vis.root.SetOpacity(1.0);
            let _ = vis.phone.SetClip(None::<&windows::UI::Composition::CompositionClip>);
        }
        self.float.vanishing = false;
        // Start dims while dragging; the vacated phone dims more
        let _ = self.sc.bloom.SetOpacity(0.35);
        let _ = self.sc.enter.SetOpacity(0.5);
        if !self.fsim() {
            unsafe {
                let _ = SetCapture(self.float.hwnd);
            }
        }
        self.float_sync_bar();
        self.float_after();
        self.kick();
    }

    // ------------------------------------------------------------ pointer on the floating phone

    pub(in crate::ui) fn float_pointer(&mut self, q: P, hover: bool) {
        if self.float.d.is_some() {
            self.float.pointer_move(q);
            self.kick();
            return;
        }
        if !hover || !self.float.open {
            return;
        }
        let l = self.float.local(q);
        let retry = self.float.mstate.retry();
        let t = match self.float.hit_local(l.x, l.y) {
            Some(FT::Surface) if retry => Some(FT::Surface), // the state screen's "Try again"
            Some(FT::Grip) | Some(FT::Surface) | Some(FT::Ph(Ph::Face)) | Some(FT::Ph(Ph::Stack)) | None => None,
            other => other,
        };
        if t != self.float.hover {
            self.float.hover = t.clone();
            self.float_redraw();
        }
        self.ftip_hover(t); // polish (R2-6c)
    }

    pub(in crate::ui) fn float_down(&mut self, q: P) {
        self.ftip_reset();
        if self.float.d.is_some() {
            return;
        }
        let l = self.float.local(q);
        let t = self.float.hit_local(l.x, l.y);
        if t == Some(FT::Grip) {
            self.float.grip_down(q);
            self.float.hover = None;
            self.float_set_overlay(true);
            self.float_redraw();
            self.kick();
            return;
        }
        self.float.pressed = t;
        self.float_redraw();
    }

    pub(in crate::ui) fn float_up(&mut self, q: P) {
        if self.float.d.as_ref().map(|d| d.kind != Kind::Settle).unwrap_or(false) {
            self.float.release(Some(q));
            self.float_after();
            self.kick();
            return;
        }
        let pressed = self.float.pressed.take();
        let l = self.float.local(q);
        let t = self.float.hit_local(l.x, l.y);
        if let (Some(a), Some(b)) = (&pressed, &t) {
            if a == b {
                if !matches!(a, FT::Ph(Ph::ReplyBox(_))) {
                    self.float.focus = Some(a.clone());
                    self.float.focus_vis = false;
                }
                let local = l;
                self.float_activate(a.clone(), local);
                return;
            }
        }
        self.float_redraw();
    }

    fn float_wheel(&mut self, q: P, delta: f32) {
        let l = self.float.local(q);
        if matches!(self.float.hit_local(l.x, l.y), Some(FT::Ph(_))) && self.float.s.mode == Mode::Hub {
            let s = (self.float.scroll - delta / 120.0 * 48.0).clamp(0.0, self.float.scroll_max);
            if s != self.float.scroll {
                self.float.scroll = s;
                self.float_redraw();
            }
        }
    }

    pub(in crate::ui) fn float_activate(&mut self, t: FT, local: P) {
        match t {
            FT::Mode(m) => {
                self.float.s.mode = m;
                if m == Mode::Hub {
                    self.float.s.land = false;
                }
                self.float_layout_changed();
            }
            FT::Top => {
                self.float.s.top = !self.float.s.top;
                self.float_redraw();
                self.float_place_window(false);
                self.float_save();
            }
            FT::Size => {
                self.float.s.size = (self.float.s.size + 1) % 3;
                self.float_layout_changed();
            }
            FT::Back => self.float_close(),
            FT::Rotate => {
                self.float.s.land = !self.float.s.land;
                self.float_layout_changed();
            }
            FT::Key(k) => {
                let key = match k {
                    "back" => PhoneKey::Back,
                    "home" => PhoneKey::Home,
                    "recents" => PhoneKey::Recents,
                    "vol_down" => PhoneKey::VolDown,
                    _ => PhoneKey::VolUp,
                };
                self.act(PhoneAction::Key(key));
                self.float_redraw();
            }
            FT::Shot => {
                if self.effect("float screenshot".into()) {
                    return;
                }
                if let Some(m) = &self.float.mirror {
                    m.capture_to_clipboard(None);
                }
            }
            FT::Surface => {
                // the native state screen (the live page takes its own clicks): a click retries when that helps
                let _ = local;
                if self.float.mstate.retry() {
                    self.float_mirror_destroy();
                    self.float_sync_mirror();
                }
                self.float_redraw();
            }
            FT::Ph(x) => self.float_phone_action(x),
            FT::Grip => {}
        }
    }

    fn float_phone_action(&mut self, x: Ph) {
        match x {
            Ph::TabAlerts => {
                self.float.tab = Tab::Alerts;
                self.float.scroll = 0.0;
            }
            Ph::TabApps => {
                self.float.tab = Tab::Apps;
                self.float.scroll = 0.0;
            }
            Ph::Mirror if self.float.mirror_ok => {
                self.float.s.mode = Mode::Mirror;
                return self.float_layout_changed();
            }
            Ph::Mirror => {}
            Ph::App(pkg) if !self.float.mirror_ok => self.act(PhoneAction::OpenApp(pkg)), // no WebView2: launch it on the phone
            Ph::App(pkg) => {
                self.float.s.mode = Mode::Mirror;
                if Some(&pkg) != self.float.pkg.as_ref() {
                    self.float.pkg = Some(pkg);
                    self.float_mirror_destroy();
                }
                return self.float_layout_changed();
            }
            Ph::Reply(k) => {
                self.sc.m.replying = Some(k.clone());
                self.sc.m.reply_text.clear();
                self.float.caret = true;
                self.float.focus = Some(FT::Ph(Ph::ReplyBox(k)));
                self.float.focus_vis = true;
                if !self.fsim() {
                    unsafe {
                        let _ = SetTimer(self.float.hwnd, T_FCARET, 530, None);
                    }
                }
            }
            Ph::Stack | Ph::Face | Ph::ReplyBox(_) => {}
            Ph::Send(k) => self.float_send(k),
            other => self.phone_action(other),
        }
        self.float_redraw();
    }

    fn float_send(&mut self, k: String) {
        self.send_reply(k.clone());
        self.float.focus = Some(FT::Ph(Ph::Open(k)));
        if !self.fsim() {
            unsafe {
                let _ = KillTimer(self.float.hwnd, T_FCARET);
            }
        }
    }

    // ------------------------------------------------------------ keyboard

    fn float_key(&mut self, vk: VIRTUAL_KEY) -> bool {
        self.ftip_reset();
        let ctrl = key_down(VK_CONTROL);
        let shift = key_down(VK_SHIFT);
        if ctrl && shift && vk == VK_P {
            self.float_close();
            return true;
        }
        if let Some(k) = self.sc.m.replying.clone() {
            match vk {
                VK_ESCAPE => {
                    self.sc.m.replying = None;
                    self.float.focus = Some(FT::Ph(Ph::Reply(k)));
                    if !self.fsim() {
                        unsafe {
                            let _ = KillTimer(self.float.hwnd, T_FCARET);
                        }
                    }
                }
                VK_RETURN => self.float_send(k),
                VK_BACK => {
                    self.sc.m.reply_text.pop();
                    self.float.caret = true;
                }
                _ => return false,
            }
            self.float_redraw();
            return true;
        }
        match vk {
            VK_TAB => {
                let all = self.float.focusables();
                if all.is_empty() {
                    return true;
                }
                let i = self.float.focus.as_ref().and_then(|f| all.iter().position(|x| x == f));
                let n = all.len();
                let j = match (i, shift) {
                    (None, false) => 0,
                    (None, true) => n - 1,
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                };
                self.float.focus = Some(all[j].clone());
                self.float.focus_vis = true;
                self.float_redraw();
                true
            }
            VK_RETURN | VK_SPACE => {
                if let (Some(t), true) = (self.float.focus.clone(), self.float.focus_vis) {
                    self.float_activate(t, p(0.0, 0.0));
                }
                true
            }
            VK_ESCAPE => {
                if self.float.focus_vis {
                    self.float.focus_vis = false;
                    self.float_redraw();
                }
                true
            }
            _ => false,
        }
    }

    fn float_char(&mut self, c: u32) {
        if self.sc.m.replying.is_none() || c < 0x20 || c == 0x7f {
            return;
        }
        if let Some(ch) = char::from_u32(c) {
            self.sc.m.reply_text.push(ch);
            self.float.caret = true;
            self.float_redraw();
        }
    }

    // ------------------------------------------------------------ frames

    /// One frame (WM_FRAME). True while the float still animates.
    pub(in crate::ui) fn float_frame(&mut self) -> bool {
        if self.float.d.is_none() && self.float.v.wob == 0.0 {
            return false;
        }
        let now = self.float.now();
        let moving = self.float.frame(now);
        self.float_after();
        moving || self.float.d.is_some()
    }

    /// Push this frame to Composition and perform the engine's side effects.
    pub(in crate::ui) fn float_after(&mut self) {
        {
            let g = &self.sc.g;
            let f = &mut self.float;
            if let Some(w) = f.magnet_want.take() {
                f.set_magnet_glow(g, w);
            }
            f.redraw_body(g);
            f.push_goo(g);
            f.place();
        }
        self.float_follow();
        let evs = std::mem::take(&mut self.float.events);
        for e in evs {
            match e {
                Ev::CloseStart => {
                    self.hide_now(); // the phone left: Start goes at once (it is dimmed under the drag)
                    if self.qa {
                        let _ = self.sc.bloom.SetIsVisible(false);
                    }
                }
                Ev::Unvacate => {
                    let _ = self.sc.bloom.SetOpacity(1.0);
                    let _ = self.sc.enter.SetOpacity(1.0);
                    self.sc.hold = false;
                    self.pressed = None;
                }
                Ev::Save => self.float_save(),
                Ev::Settled => {
                    self.float.overlay = false;
                    self.float_redraw();
                    self.float_place_window(true);
                    if !self.fsim() && !self.float.hwnd.is_invalid() {
                        unsafe {
                            let _ = SetTimer(self.float.hwnd, T_FCLOCK, 1000, None);
                        }
                    }
                    self.float_sync_mirror();
                    self.float_sync_bar();
                }
                Ev::Close => self.float_close_with(false), // it already went home through the liquid
                Ev::BarChanged => self.float_sync_bar(),
            }
        }
    }

    // ------------------------------------------------------------ mirror (sys::mirror, R2-3)

    fn float_mirror_rect(&self) -> RECT {
        let f = &self.float;
        let l = f.lay();
        let d = f.mon.dpi;
        // compact: the phone sits a fixed margin inside its window (place())
        let (ox, oy) = if f.compact { (MX, MT) } else { (f.v.px - f.org.x, f.v.py - f.org.y) };
        let x = ((ox + l.screen.left) * d).round() as i32;
        let y = ((oy + l.screen.top) * d).round() as i32;
        RECT { left: x, top: y, right: x + (l.screen.width * d).round() as i32, bottom: y + (l.screen.height * d).round() as i32 }
    }

    fn float_mirror_bounds(&mut self) {
        let r = self.float_mirror_rect();
        let l = self.float.lay();
        let rad = ((if l.base_w > l.base_h { 28.0 } else { 34.0 }) * self.float.mon.dpi) as i32;
        let live = self.float.mstate.live();
        if let Some(m) = &self.float.mirror {
            m.set_bounds(r);
            super::mirror::round(m.hwnd(), r.right - r.left, r.bottom - r.top, rad, live);
            m.parent_moved();
        }
    }

    /// A new mirror state: the page is revealed only while Live, every other state is our own screen.
    fn float_mstate(&mut self, st: MState) {
        if st == self.float.mstate {
            return;
        }
        if self.qa {
            eprintln!("qa: mirror state {:?} -> {st:?}", self.float.mstate);
        }
        let reveal = st.live() != self.float.mstate.live();
        self.float.mstate = st;
        if reveal {
            self.float_mirror_bounds();
            if self.float.mstate.live() {
                if let Some(m) = &self.float.mirror {
                    m.focus(); // typing goes to the phone while the mirror shows
                }
            }
        }
        self.float_redraw();
    }

    fn float_mirror_destroy(&mut self) {
        if let Some(m) = self.float.mirror.take() {
            m.destroy();
        }
        self.float.mgen = self.float.mgen.wrapping_add(1);
        self.float.mstate = MState::Off;
        self.float.mpage = false;
        if !self.fsim() && !self.float.hwnd.is_invalid() {
            unsafe {
                let _ = KillTimer(self.float.hwnd, T_FPAGE);
            }
        }
    }

    /// The WebView2 exists only while Mirror is shown on an open floating phone.
    fn float_sync_mirror(&mut self) {
        let want = self.float.open && self.float.s.mode == Mode::Mirror;
        if !want {
            if self.float.mirror.is_some() || self.float.mstate != MState::Off {
                self.float_mirror_destroy();
            }
            return;
        }
        if self.fsim() || self.float.hwnd.is_invalid() {
            return;
        }
        if self.float.mirror.is_none() && !self.float.mstate.retry() {
            if !sys::mirror::available() {
                return self.float_mstate(MState::Failed("WebView2 is not installed".into()));
            }
            // the phone is not linked to this PC: say so (and retry by itself once it is, float_refresh)
            if !self.float.qa_agent && self.sc.m.phone.link == sys::phone::Link::Offline {
                return self.float_mstate(MState::Offline(String::new()));
            }
            let r = self.float_mirror_rect();
            let Ok(m) = sys::mirror::Mirror::create(self.float.hwnd, r) else {
                return self.float_mstate(MState::Failed("Could not create the mirror".into()));
            };
            self.float.mgen = self.float.mgen.wrapping_add(1);
            let gen = self.float.mgen;
            let main = if self.qa { self.float.hwnd.0 as isize } else { self.host.hwnd.0 as isize };
            m.on_event(Box::new(move |e| {
                MEV.with(|q| q.borrow_mut().push((gen, e)));
                unsafe {
                    let _ = PostMessageW(HWND(main as _), WM_FLOAT_MIRROR, WPARAM(0), LPARAM(0));
                }
            }));
            self.float.mirror = Some(m);
            self.float.mpage = false;
            self.float.mstate = MState::Connecting("Asking PCTracker".into());
            let qa_log = self.effect("float mirror panel_open".into()) && !self.float.qa_agent;
            if !qa_log { self.hub.request_panel(PanelView::Mirror, self.float.pkg.clone(), Box::new(move |r| {
                *PANEL.lock().unwrap() = Some((gen, r));
                unsafe {
                    let _ = PostMessageW(HWND(main as _), WM_FLOAT_PANEL, WPARAM(0), LPARAM(0));
                }
            })); }
            self.float_mirror_bounds();
            self.float_redraw();
        }
        if let Some(m) = &self.float.mirror {
            m.show(); // the page itself stays clipped away (empty region) until it reports live
        }
    }

    fn float_panel_result(&mut self) {
        let Some((gen, r)) = PANEL.lock().unwrap().take() else { return };
        if self.qa {
            eprintln!("qa: panel result gen {gen} (current {}): {r:?}", self.float.mgen);
        }
        if gen != self.float.mgen {
            return;
        }
        match (r, &self.float.mirror) {
            (Ok(url), Some(m)) => {
                if let Err(e) = m.navigate(&url) {
                    sys::life::log(&format!("mirror: {e}"));
                    return self.float_mstate(MState::Failed("Could not open the phone's screen".into()));
                }
                return self.float_mstate(MState::Connecting("Opening the phone's screen".into()));
            }
            (Err(e), _) => {
                sys::life::log(&format!("mirror: panel handshake failed: {e}"));
                if let Some(m) = self.float.mirror.take() {
                    m.destroy();
                }
                return self.float_mstate(MState::Failed("PCTracker on this PC did not answer".into()));
            }
            _ => {}
        }
        self.float_redraw();
    }

    fn float_mirror_events(&mut self) {
        let evs: Vec<(u32, MirrorEvent)> = MEV.with(|q| std::mem::take(&mut *q.borrow_mut()));
        for (gen, e) in evs {
            if self.qa {
                eprintln!("qa: mirror event gen {gen} (current {}): {e:?}", self.float.mgen);
            }
            if gen != self.float.mgen {
                continue;
            }
            match e {
                MirrorEvent::Ready | MirrorEvent::Blocked(_) => {}
                MirrorEvent::Navigated { ok, url } => {
                    if !url.starts_with("http") {
                        continue;
                    }
                    if !ok {
                        self.float_mstate(MState::Failed("Could not reach PCTracker on this PC".into()));
                    } else if !self.float.mpage && !self.fsim() && !self.float.hwnd.is_invalid() {
                        // loaded; the page reveals itself by reporting "live" (never on load: it may be connecting)
                        unsafe {
                            let _ = SetTimer(self.float.hwnd, T_FPAGE, PAGE_WAIT_MS, None);
                        }
                    }
                }
                MirrorEvent::Message(json) => {
                    if let Some((st, size)) = MState::from_page_size(&json) {
                        self.float.mpage = true;
                        self.float_mstate(st);
                        // fit the frame to the phone (edge to edge); a rotated phone turns the frame
                        if let Some((w, h)) = size {
                            let r = screen_ratio(w, h);
                            let land = w > h;
                            if (r - self.float.s.ratio).abs() > 0.01 || land != self.float.s.land {
                                self.float.s.ratio = r;
                                self.float.s.land = land;
                                self.float_layout_changed();
                            }
                        }
                    }
                }
                MirrorEvent::ProcessFailed => {
                    if let Some(m) = self.float.mirror.take() {
                        m.destroy();
                    }
                    self.float_mstate(MState::Failed("The mirror stopped unexpectedly".into()));
                }
                MirrorEvent::Failed(msg) => {
                    sys::life::log(&format!("mirror: {msg}"));
                    if let Some(m) = self.float.mirror.take() {
                        m.destroy();
                    }
                    self.float_mstate(MState::Failed("The mirror is not available".into()));
                }
            }
        }
        self.float_redraw();
    }
}
