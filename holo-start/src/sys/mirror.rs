//! Phone mirroring host (round 2, R2-3): a WebView2 that shows the PCTracker agent's phone page inside a child HWND
//! of one of our windows (the floating phone).
//!
//! Lifetime rule: create the Mirror only while the mirror view is visible and `destroy()` it (or drop it) when the
//! view is hidden. Destroying closes the controller and releases the environment, so no msedgewebview2.exe stays
//! running. `show()`/`hide()` are only for short transient hiding (e.g. while dragging).
//!
//! Threading: everything here must be called on the UI thread that owns `parent` (an STA thread with a message
//! loop). Creation is asynchronous: `create` returns at once, the WebView appears once WebView2 has started
//! (~150-600 ms); calls made before that (navigate, set_bounds, show/hide) are remembered and applied when ready.
//! Event callbacks run on the same UI thread from the message loop.
//!
//! Security: only `about:blank` and the origin of the URL passed to `navigate` (which must be
//! `http://127.0.0.1:<port>/...`) may load, in the main frame or any iframe; new windows (window.open, target=_blank)
//! are refused; dev tools, the default context menu, zoom control and the status bar are off.
//!
//! Composition note: the host is a normal child HWND. If the parent draws with a DesktopWindowTarget created with
//! isTopmost = true, the composition tree covers child windows; create the target with isTopmost = false (or leave
//! a hole) where the mirror must be visible.
//!
//! The runtime loader `WebView2Loader.dll` (x64) is loaded at first use from `<exe dir>\webview2\` (installed copy:
//! `D:\apps\HoloStart\bin\webview2\`); debug builds fall back to the crate's `install\webview2\`.
//! COM vtables are declared by hand (no webview2-com crate: it needs a newer `windows`). User data folder:
//! `paths::data_dir()\webview2`.
#![allow(unused_must_use)] // HRESULTs of best-effort WebView2 setters are ignored on purpose
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut, NonNull};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;

use windows::core::{GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, E_NOINTERFACE, E_POINTER, HANDLE, HWND, LPARAM, LRESULT, RECT, S_OK, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, IsWindow, MoveWindow, RegisterClassExW, ShowWindow,
    SW_HIDE, SW_SHOWNA, WINDOW_EX_STYLE, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_VISIBLE,
};

use super::util::{com_init, pcwstr, wide};

/// What the host reports through `Mirror::on_event` (on the UI thread).
#[derive(Clone, Debug, PartialEq)]
pub enum MirrorEvent {
    /// The WebView exists and is attached to the host window (queued navigate/bounds were applied).
    Ready,
    /// A main-frame navigation finished. `ok` false = network/HTTP error (e.g. agent not listening, ticket expired).
    Navigated { ok: bool, url: String },
    /// A navigation (main frame, iframe or popup) to a URL outside the allowed origin was cancelled.
    Blocked(String),
    /// The WebView2 browser/renderer process died; destroy the Mirror and create it again to retry.
    ProcessFailed,
    /// Creation failed (runtime or loader missing, ...); the Mirror is unusable, destroy it.
    Failed(String),
    /// The page posted a message (`chrome.webview.postMessage(obj)`), as JSON. Only from the allowed origin.
    Message(String),
}

/// Current state of a Mirror.
#[derive(Clone, Debug, PartialEq)]
pub enum MirrorState { Creating, Ready, Failed(String), Destroyed }

// ---------------------------------------------------------------------------------------------------------------
// Minimal raw COM (vtable slot numbers from WebView2.h, SDK copy in phone-hub third-party; IUnknown = 0..2).

const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const IID_ENV_DONE: GUID = GUID::from_u128(0x4e8a3389_c9d8_4bd2_b6b5_124fee6cc14d);
const IID_CTRL_DONE: GUID = GUID::from_u128(0x6c4819f3_c9b7_4260_8127_c9f5bde7f68c);
const IID_CONTROLLER2: GUID = GUID::from_u128(0xc979903e_d4ca_4228_92eb_47ee3fa96eab);
const IID_NAV_STARTING: GUID = GUID::from_u128(0x9adbe429_f36d_432b_9ddc_f8881fbd76e3);
const IID_NAV_COMPLETED: GUID = GUID::from_u128(0xd33a35bf_1c49_4f98_93ab_006e0533fe1c);
const IID_NEW_WINDOW: GUID = GUID::from_u128(0xd4c185fe_c81c_4989_97af_2d3fa7ab5651);
const IID_CAPTURE_DONE: GUID = GUID::from_u128(0x697e05e9_3d8f_45fa_96f4_8ffe1ededaf5);
const IID_PROCESS_FAILED: GUID = GUID::from_u128(0x79e0aea4_990b_42d9_aa1d_0fcc2e5bc7f1);
const IID_WEB_MESSAGE: GUID = GUID::from_u128(0x57213f19_00e6_49fa_8e07_898ea01ecbd2);

// ICoreWebView2Environment
const ENV_CREATE_CONTROLLER: usize = 3;
// ICoreWebView2Controller (+2)
const CTRL_PUT_VISIBLE: usize = 4;
const CTRL_PUT_BOUNDS: usize = 6;
const CTRL_MOVE_FOCUS: usize = 12;
const CTRL_NOTIFY_PARENT_MOVED: usize = 23;
const CTRL_CLOSE: usize = 24;
const CTRL_GET_WEBVIEW: usize = 25;
const CTRL2_PUT_BACKGROUND: usize = 27;
// ICoreWebView2
const WV_GET_SETTINGS: usize = 3;
const WV_GET_SOURCE: usize = 4;
const WV_NAVIGATE: usize = 5;
const WV_ADD_NAV_STARTING: usize = 7;
const WV_ADD_NAV_COMPLETED: usize = 15;
const WV_ADD_FRAME_NAV_STARTING: usize = 17;
const WV_ADD_PROCESS_FAILED: usize = 25;
const WV_CAPTURE_PREVIEW: usize = 30;
const WV_ADD_WEB_MESSAGE: usize = 34;
const WV_GET_BROWSER_PID: usize = 37;
const WV_ADD_NEW_WINDOW: usize = 44;
// ICoreWebView2Settings
const SET_PUT_STATUS_BAR: usize = 10;
const SET_PUT_DEVTOOLS: usize = 12;
const SET_PUT_CONTEXT_MENUS: usize = 14;
const SET_PUT_HOST_OBJECTS: usize = 16;
const SET_PUT_ZOOM_CONTROL: usize = 18;
// ICoreWebView2NavigationStartingEventArgs
const NSA_GET_URI: usize = 3;
const NSA_PUT_CANCEL: usize = 8;
// ICoreWebView2NavigationCompletedEventArgs
const NCA_GET_IS_SUCCESS: usize = 3;
// ICoreWebView2WebMessageReceivedEventArgs
const WMA_GET_SOURCE: usize = 3;
const WMA_GET_JSON: usize = 4;
// ICoreWebView2NewWindowRequestedEventArgs
const NWA_GET_URI: usize = 3;
const NWA_PUT_HANDLED: usize = 6;

type FnAddRef = unsafe extern "system" fn(*mut c_void) -> u32;
type FnQi = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
type FnHr0 = unsafe extern "system" fn(*mut c_void) -> HRESULT;
type FnPtr = unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT;
type FnBool = unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT;
type FnAdd = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> HRESULT;

/// An owned COM interface pointer (Release on drop).
struct Com(NonNull<c_void>);

impl Com {
    /// Take ownership of a pointer returned through an out parameter.
    unsafe fn owned(p: *mut c_void) -> Option<Com> {
        NonNull::new(p).map(Com)
    }
    /// AddRef a borrowed pointer (handler arguments).
    unsafe fn borrowed(p: *mut c_void) -> Option<Com> {
        let c = NonNull::new(p).map(Com)?;
        c.slot::<FnAddRef>(1)(c.raw());
        Some(c)
    }
    fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }
    unsafe fn slot<F: Copy>(&self, i: usize) -> F {
        let vt = *(self.raw() as *const *const usize);
        std::mem::transmute_copy::<usize, F>(&*vt.add(i))
    }
    fn qi(&self, iid: &GUID) -> Option<Com> {
        let mut out = null_mut();
        unsafe {
            if self.slot::<FnQi>(0)(self.raw(), iid, &mut out).is_ok() {
                Com::owned(out)
            } else {
                None
            }
        }
    }
    fn call0(&self, i: usize) -> HRESULT {
        unsafe { self.slot::<FnHr0>(i)(self.raw()) }
    }
    fn put_bool(&self, i: usize, v: bool) -> HRESULT {
        unsafe { self.slot::<FnBool>(i)(self.raw(), BOOL::from(v)) }
    }
    /// get_X(T**) returning an interface.
    fn get_com(&self, i: usize) -> Option<Com> {
        let mut out = null_mut();
        unsafe {
            if self.slot::<FnPtr>(i)(self.raw(), &mut out as *mut _ as *mut c_void).is_ok() {
                Com::owned(out)
            } else {
                None
            }
        }
    }
    /// get_X(LPWSTR*) (CoTaskMem string).
    fn get_string(&self, i: usize) -> String {
        let mut p = PWSTR::null();
        unsafe {
            if self.slot::<FnPtr>(i)(self.raw(), &mut p as *mut _ as *mut c_void).is_ok() && !p.is_null() {
                let s = p.to_string().unwrap_or_default();
                windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const c_void));
                s
            } else {
                String::new()
            }
        }
    }
    /// add_X(handler, token): registers a handler object (we keep no reference of our own).
    fn add_handler(&self, i: usize, handler: *mut c_void) -> HRESULT {
        let mut token = 0i64;
        let hr = unsafe { self.slot::<FnAdd>(i)(self.raw(), handler, &mut token) };
        unsafe { h_release(handler) };
        hr
    }
}

impl Clone for Com {
    fn clone(&self) -> Self {
        unsafe { self.slot::<FnAddRef>(1)(self.raw()) };
        Com(self.0)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { self.slot::<FnAddRef>(2)(self.raw()) };
    }
}

/// Handler callbacks (all WebView2 handler interfaces have one Invoke method with one of these shapes).
enum Cb {
    /// Invoke(HRESULT, IUnknown-derived result)
    HrPtr(Box<dyn Fn(HRESULT, *mut c_void)>),
    /// Invoke(sender, args)
    PtrPtr(Box<dyn Fn(*mut c_void, *mut c_void)>),
    /// Invoke(HRESULT)
    Hr(Box<dyn Fn(HRESULT)>),
}

/// A heap COM object implementing one handler interface. Created with refcount 1 (owned by the creator).
#[repr(C)]
struct Handler {
    vtbl: *const [usize; 4],
    tbl: [usize; 4],
    refs: AtomicU32,
    iid: GUID,
    cb: Cb,
}

fn new_handler(iid: GUID, cb: Cb) -> *mut c_void {
    let invoke = match cb {
        Cb::HrPtr(_) => h_invoke_hr_ptr as *const () as usize,
        Cb::PtrPtr(_) => h_invoke_ptr_ptr as *const () as usize,
        Cb::Hr(_) => h_invoke_hr as *const () as usize,
    };
    let b = Box::new(Handler {
        vtbl: null(),
        tbl: [h_qi as *const () as usize, h_addref as *const () as usize, h_release as *const () as usize, invoke],
        refs: AtomicU32::new(1),
        iid,
        cb,
    });
    let p = Box::into_raw(b);
    unsafe { (*p).vtbl = &(*p).tbl };
    p as *mut c_void
}

unsafe extern "system" fn h_qi(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() || iid.is_null() {
        return E_POINTER;
    }
    let h = &*(this as *const Handler);
    if *iid == IID_IUNKNOWN || *iid == h.iid {
        h.refs.fetch_add(1, Ordering::SeqCst);
        *out = this;
        S_OK
    } else {
        *out = null_mut();
        E_NOINTERFACE
    }
}

unsafe extern "system" fn h_addref(this: *mut c_void) -> u32 {
    (*(this as *const Handler)).refs.fetch_add(1, Ordering::SeqCst) + 1
}

unsafe extern "system" fn h_release(this: *mut c_void) -> u32 {
    let n = (*(this as *const Handler)).refs.fetch_sub(1, Ordering::SeqCst) - 1;
    if n == 0 {
        drop(Box::from_raw(this as *mut Handler));
    }
    n
}

fn guarded(f: impl FnOnce()) {
    // A panic must never unwind into WebView2 (extern "system"): log it like any other panic and go on.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
}

unsafe extern "system" fn h_invoke_hr_ptr(this: *mut c_void, hr: HRESULT, p: *mut c_void) -> HRESULT {
    if let Cb::HrPtr(f) = &(*(this as *const Handler)).cb {
        guarded(|| f(hr, p));
    }
    S_OK
}

unsafe extern "system" fn h_invoke_ptr_ptr(this: *mut c_void, a: *mut c_void, b: *mut c_void) -> HRESULT {
    if let Cb::PtrPtr(f) = &(*(this as *const Handler)).cb {
        guarded(|| f(a, b));
    }
    S_OK
}

unsafe extern "system" fn h_invoke_hr(this: *mut c_void, hr: HRESULT) -> HRESULT {
    if let Cb::Hr(f) = &(*(this as *const Handler)).cb {
        guarded(|| f(hr));
    }
    S_OK
}

// ---------------------------------------------------------------------------------------------------------------
// Loader

type CreateEnvFn = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;
type GetVersionFn = unsafe extern "system" fn(PCWSTR, *mut PWSTR) -> HRESULT;

struct Loader {
    create: CreateEnvFn,
    version: Option<GetVersionFn>,
}

/// Where WebView2Loader.dll is looked for, in order.
pub fn loader_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        v.push(dir.join("webview2").join("WebView2Loader.dll"));
        v.push(dir.join("bin").join("webview2").join("WebView2Loader.dll"));
    }
    #[cfg(debug_assertions)]
    v.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("install").join("webview2").join("WebView2Loader.dll"));
    v
}

fn loader() -> Option<&'static Loader> {
    static L: OnceLock<Option<Loader>> = OnceLock::new();
    L.get_or_init(|| {
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH};
        let path = loader_candidates().into_iter().find(|p| p.is_file())?;
        let w = wide(&path.to_string_lossy());
        // Full path only (never the DLL search path); the module stays loaded for the life of the process.
        let m = unsafe { LoadLibraryExW(pcwstr(&w), HANDLE::default(), LOAD_WITH_ALTERED_SEARCH_PATH) }.ok()?;
        let create = unsafe { GetProcAddress(m, windows::core::s!("CreateCoreWebView2EnvironmentWithOptions")) }?;
        let version = unsafe { GetProcAddress(m, windows::core::s!("GetAvailableCoreWebView2BrowserVersionString")) };
        Some(Loader {
            create: unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateEnvFn>(create) },
            version: version.map(|f| unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, GetVersionFn>(f) }),
        })
    })
    .as_ref()
}

/// The installed WebView2 runtime version (None if the loader or the runtime is missing).
pub fn runtime_version() -> Option<String> {
    let f = loader()?.version?;
    let mut p = PWSTR::null();
    unsafe {
        if f(PCWSTR::null(), &mut p).is_err() || p.is_null() {
            return None;
        }
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const c_void));
        s.filter(|s| !s.is_empty())
    }
}

/// True if WebView2Loader.dll was found and a WebView2 runtime is installed (cheap after the first call).
pub fn available() -> bool {
    static A: OnceLock<bool> = OnceLock::new();
    *A.get_or_init(|| runtime_version().is_some())
}

// ---------------------------------------------------------------------------------------------------------------
// Origin rules (pure, tested)

/// The origin `http://127.0.0.1:<port>` of an allowed mirror URL, None if `url` is not such a URL.
pub fn local_origin(url: &str) -> Option<String> {
    const P: &str = "http://127.0.0.1:";
    if url.len() < P.len() || !url[..P.len()].eq_ignore_ascii_case(P) {
        return None;
    }
    let rest = &url[P.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 5 || digits.starts_with('0') {
        return None;
    }
    let port: u32 = digits.parse().ok()?;
    if !(1..=65535).contains(&port) {
        return None;
    }
    match rest[digits.len()..].chars().next() {
        None | Some('/') | Some('?') | Some('#') => Some(format!("{P}{port}")),
        _ => None,
    }
}

/// True if `url` may load when `origin` (from `local_origin`) is the allowed origin. `about:blank` is always allowed.
pub fn is_allowed(url: &str, origin: Option<&str>) -> bool {
    let lower = url.to_ascii_lowercase();
    if lower == "about:blank" || lower.starts_with("about:blank#") || lower.starts_with("about:blank?") {
        return true;
    }
    match (origin, local_origin(url)) {
        (Some(o), Some(u)) => o.eq_ignore_ascii_case(&u),
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The host

struct Inner {
    host: HWND,
    env: Option<Com>,
    ctrl: Option<Com>,
    wv: Option<Com>,
    state: MirrorState,
    visible: bool,
    origin: Option<String>,
    pending_url: Option<String>,
    events: Option<Rc<dyn Fn(MirrorEvent)>>,
    pid: Option<u32>,
}

type Shared = Rc<RefCell<Inner>>;

fn emit(w: &Weak<RefCell<Inner>>, ev: MirrorEvent) {
    let Some(rc) = w.upgrade() else { return };
    let cb = rc.borrow().events.clone();
    if let Some(cb) = cb {
        cb(ev);
    }
}

fn fail(w: &Weak<RefCell<Inner>>, msg: String) {
    if let Some(rc) = w.upgrade() {
        rc.borrow_mut().state = MirrorState::Failed(msg.clone());
    }
    emit(w, MirrorEvent::Failed(msg));
}

/// A WebView2 host living in a child window of `parent`. Not Send: keep it on the UI thread.
pub struct Mirror {
    inner: Shared,
}

const HOST_CLASS: &str = "HoloStart.Mirror";

unsafe extern "system" fn host_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(h, msg, wp, lp)
}

fn register_class() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| unsafe {
        use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
        let name = wide(HOST_CLASS);
        let hinst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(host_proc),
            hInstance: windows::Win32::Foundation::HINSTANCE::from(hinst),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: pcwstr(&name),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
}

fn client_rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(h, &mut r);
    }
    r
}

impl Mirror {
    /// Create the host as a child window of `parent` covering `rect` (parent client coordinates, physical px),
    /// visible, and start WebView2 asynchronously. Err only if the child window cannot be created; a missing
    /// loader/runtime is reported as `MirrorEvent::Failed` (delivered when `on_event` is set; check `available()`
    /// first to hide the Mirror button).
    pub fn create(parent: HWND, rect: RECT) -> windows::core::Result<Mirror> {
        com_init();
        register_class();
        let name = wide(HOST_CLASS);
        let host = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                pcwstr(&name),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                rect.left,
                rect.top,
                (rect.right - rect.left).max(1),
                (rect.bottom - rect.top).max(1),
                parent,
                None,
                windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default(),
                None,
            )?
        };
        let inner = Rc::new(RefCell::new(Inner {
            host,
            env: None,
            ctrl: None,
            wv: None,
            state: MirrorState::Creating,
            visible: true,
            origin: None,
            pending_url: None,
            events: None,
            pid: None,
        }));
        let m = Mirror { inner };
        m.start();
        Ok(m)
    }

    fn start(&self) {
        let w = Rc::downgrade(&self.inner);
        let Some(l) = loader() else {
            fail(&w, "WebView2Loader.dll not found (bin\\webview2)".into());
            return;
        };
        let udf = super::paths::data_dir().join("webview2");
        let _ = std::fs::create_dir_all(&udf);
        let udf_w = wide(&udf.to_string_lossy());
        let w2 = w.clone();
        let handler = new_handler(IID_ENV_DONE, Cb::HrPtr(Box::new(move |hr, env| on_env(&w2, hr, env))));
        let hr = unsafe { (l.create)(PCWSTR::null(), pcwstr(&udf_w), null_mut(), handler) };
        unsafe { h_release(handler) };
        if hr.is_err() {
            fail(&w, format!("WebView2 runtime unavailable ({:#010x})", hr.0 as u32));
        }
    }

    /// Receive events (replaces any previous callback). Set it right after `create` so `Ready` is not missed
    /// (if creation already failed, `Failed` is delivered at once from inside this call).
    pub fn on_event(&self, cb: Box<dyn Fn(MirrorEvent)>) {
        let cb: Rc<dyn Fn(MirrorEvent)> = Rc::from(cb);
        let st = {
            let mut i = self.inner.borrow_mut();
            i.events = Some(cb.clone());
            i.state.clone()
        };
        if let MirrorState::Failed(m) = st {
            cb(MirrorEvent::Failed(m));
        }
    }

    /// The child window hosting the WebView (z-order/clip it like any child; WS_CLIPSIBLINGS is set).
    pub fn hwnd(&self) -> HWND {
        self.inner.borrow().host
    }

    /// Move/resize the host (parent client coordinates, physical px). The WebView fills it.
    pub fn set_bounds(&self, rect: RECT) {
        let (host, ctrl) = {
            let i = self.inner.borrow();
            (i.host, i.ctrl.clone())
        };
        unsafe {
            let _ = MoveWindow(host, rect.left, rect.top, (rect.right - rect.left).max(1), (rect.bottom - rect.top).max(1), true);
        }
        if let Some(c) = ctrl {
            put_bounds(&c, client_rect(host));
        }
    }

    /// Call when the top-level window moved (keeps WebView2 popups/IME in place).
    pub fn parent_moved(&self) {
        if let Some(c) = self.inner.borrow().ctrl.clone() {
            c.call0(CTRL_NOTIFY_PARENT_MOVED);
        }
    }

    /// Show the host after `hide` (transient).
    pub fn show(&self) {
        self.set_visible(true);
    }

    /// Hide the host without destroying WebView2 (transient; destroy when the mirror view closes).
    pub fn hide(&self) {
        self.set_visible(false);
    }

    fn set_visible(&self, on: bool) {
        let (host, ctrl) = {
            let mut i = self.inner.borrow_mut();
            i.visible = on;
            (i.host, i.ctrl.clone())
        };
        unsafe {
            let _ = ShowWindow(host, if on { SW_SHOWNA } else { SW_HIDE });
        }
        if let Some(c) = ctrl {
            c.put_bool(CTRL_PUT_VISIBLE, on);
        }
    }

    /// Give keyboard focus to the page.
    pub fn focus(&self) {
        if let Some(c) = self.inner.borrow().ctrl.clone() {
            unsafe { c.slot::<unsafe extern "system" fn(*mut c_void, i32) -> HRESULT>(CTRL_MOVE_FOCUS)(c.raw(), 0) };
        }
    }

    /// Navigate to `url`, which must be `about:blank` or `http://127.0.0.1:<port>/...` (e.g. the URL returned by
    /// `phone::PhoneHub::request_panel`). The URL's origin becomes the only allowed origin. Err(reason) for any
    /// other URL (nothing is loaded).
    pub fn navigate(&self, url: &str) -> Result<(), String> {
        let origin = local_origin(url);
        if origin.is_none() && !is_allowed(url, None) {
            return Err(format!("refused: only http://127.0.0.1:<port> or about:blank ({url})"));
        }
        let wv = {
            let mut i = self.inner.borrow_mut();
            if matches!(i.state, MirrorState::Failed(_) | MirrorState::Destroyed) {
                return Err("mirror is not usable".into());
            }
            if origin.is_some() {
                i.origin = origin;
            }
            if i.wv.is_none() {
                i.pending_url = Some(url.to_string());
                return Ok(());
            }
            i.wv.clone()
        };
        if let Some(wv) = wv {
            let u = wide(url);
            let hr = unsafe { wv.slot::<FnPtr>(WV_NAVIGATE)(wv.raw(), u.as_ptr() as *mut c_void) };
            if hr.is_err() {
                return Err(format!("Navigate failed ({:#010x})", hr.0 as u32));
            }
        }
        Ok(())
    }

    /// Screenshot of the page as PNG bytes (None on failure / not ready). `done` runs on the UI thread.
    pub fn capture_png(&self, done: Box<dyn FnOnce(Option<Vec<u8>>)>) {
        let Some(wv) = self.inner.borrow().wv.clone() else {
            done(None);
            return;
        };
        let Some(stream) = (unsafe { windows::Win32::UI::Shell::SHCreateMemStream(None) }) else {
            done(None);
            return;
        };
        let s2 = stream.clone();
        let done = RefCell::new(Some(done));
        let handler = new_handler(
            IID_CAPTURE_DONE,
            Cb::Hr(Box::new(move |hr| {
                let Some(d) = done.borrow_mut().take() else { return };
                d(if hr.is_ok() { read_stream(&s2) } else { None });
            })),
        );
        use windows::core::Interface;
        type FnCapture = unsafe extern "system" fn(*mut c_void, i32, *mut c_void, *mut c_void) -> HRESULT;
        let hr = unsafe { wv.slot::<FnCapture>(WV_CAPTURE_PREVIEW)(wv.raw(), 0, stream.as_raw(), handler) };
        if hr.is_err() {
            // the handler was not called and will not be: run it ourselves
            unsafe {
                h_invoke_hr(handler, hr);
            }
        }
        unsafe { h_release(handler) };
    }

    /// Screenshot to the clipboard (registered "PNG" format + CF_DIB). `done(ok)` runs on the UI thread.
    pub fn capture_to_clipboard(&self, done: Option<Box<dyn FnOnce(bool)>>) {
        let host = self.hwnd();
        self.capture_png(Box::new(move |png| {
            let ok = png.map(|p| set_clipboard_png(host, &p)).unwrap_or(false);
            if let Some(d) = done {
                d(ok);
            }
        }));
    }

    pub fn state(&self) -> MirrorState {
        self.inner.borrow().state.clone()
    }

    /// The WebView2 browser process id once Ready (diagnostics / tests).
    pub fn browser_pid(&self) -> Option<u32> {
        self.inner.borrow().pid
    }

    /// Close WebView2 and destroy the host window (same as dropping the Mirror). The WebView2 processes exit
    /// shortly after (about 1 s).
    pub fn destroy(self) {}
}

impl Drop for Mirror {
    fn drop(&mut self) {
        let (ctrl, wv, env, host) = {
            let mut i = self.inner.borrow_mut();
            i.state = MirrorState::Destroyed;
            i.events = None;
            (i.ctrl.take(), i.wv.take(), i.env.take(), i.host)
        };
        drop(wv);
        if let Some(c) = ctrl {
            c.call0(CTRL_CLOSE);
        }
        drop(env);
        unsafe {
            if IsWindow(host).as_bool() {
                let _ = DestroyWindow(host);
            }
        }
    }
}

fn put_bounds(c: &Com, r: RECT) {
    unsafe { c.slot::<unsafe extern "system" fn(*mut c_void, RECT) -> HRESULT>(CTRL_PUT_BOUNDS)(c.raw(), r) };
}

fn on_env(w: &Weak<RefCell<Inner>>, hr: HRESULT, env: *mut c_void) {
    let Some(rc) = w.upgrade() else { return }; // destroyed meanwhile: dropping nothing starts nothing
    if hr.is_err() || env.is_null() {
        drop(rc);
        fail(w, format!("WebView2 environment failed ({:#010x})", hr.0 as u32));
        return;
    }
    let Some(env) = (unsafe { Com::borrowed(env) }) else { return };
    let host = {
        let mut i = rc.borrow_mut();
        i.env = Some(env.clone());
        i.host
    };
    drop(rc);
    let w2 = w.clone();
    let handler = new_handler(IID_CTRL_DONE, Cb::HrPtr(Box::new(move |hr, c| on_controller(&w2, hr, c))));
    type FnCreateCtrl = unsafe extern "system" fn(*mut c_void, HWND, *mut c_void) -> HRESULT;
    let hr = unsafe { env.slot::<FnCreateCtrl>(ENV_CREATE_CONTROLLER)(env.raw(), host, handler) };
    unsafe { h_release(handler) };
    if hr.is_err() {
        fail(w, format!("WebView2 controller failed ({:#010x})", hr.0 as u32));
    }
}

fn on_controller(w: &Weak<RefCell<Inner>>, hr: HRESULT, ctrl: *mut c_void) {
    let ctrl = if hr.is_ok() { unsafe { Com::borrowed(ctrl) } } else { None };
    let Some(rc) = w.upgrade() else {
        if let Some(c) = ctrl {
            c.call0(CTRL_CLOSE); // the Mirror was destroyed while WebView2 started
        }
        return;
    };
    let Some(ctrl) = ctrl else {
        drop(rc);
        fail(w, format!("WebView2 controller failed ({:#010x})", hr.0 as u32));
        return;
    };
    let (host, visible) = {
        let i = rc.borrow();
        (i.host, i.visible)
    };
    drop(rc);
    // Dark background before the page paints (no white flash).
    if let Some(c2) = ctrl.qi(&IID_CONTROLLER2) {
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct Color { a: u8, r: u8, g: u8, b: u8 }
        unsafe {
            c2.slot::<unsafe extern "system" fn(*mut c_void, Color) -> HRESULT>(CTRL2_PUT_BACKGROUND)(
                c2.raw(),
                Color { a: 255, r: 0, g: 0, b: 0 },
            )
        };
    }
    put_bounds(&ctrl, client_rect(host));
    ctrl.put_bool(CTRL_PUT_VISIBLE, visible);
    let Some(wv) = ctrl.get_com(CTRL_GET_WEBVIEW) else {
        ctrl.call0(CTRL_CLOSE);
        fail(w, "WebView2: no CoreWebView2".into());
        return;
    };
    if let Some(s) = wv.get_com(WV_GET_SETTINGS) {
        s.put_bool(SET_PUT_DEVTOOLS, false);
        s.put_bool(SET_PUT_CONTEXT_MENUS, false);
        s.put_bool(SET_PUT_STATUS_BAR, false);
        s.put_bool(SET_PUT_ZOOM_CONTROL, false);
        s.put_bool(SET_PUT_HOST_OBJECTS, false);
    }
    // Origin lock: main frame and iframes.
    for slot in [WV_ADD_NAV_STARTING, WV_ADD_FRAME_NAV_STARTING] {
        let w2 = w.clone();
        let h = new_handler(
            IID_NAV_STARTING,
            Cb::PtrPtr(Box::new(move |_sender, args| {
                let Some(args) = (unsafe { Com::borrowed(args) }) else { return };
                let uri = args.get_string(NSA_GET_URI);
                let origin = w2.upgrade().and_then(|rc| rc.borrow().origin.clone());
                if !is_allowed(&uri, origin.as_deref()) {
                    args.put_bool(NSA_PUT_CANCEL, true);
                    emit(&w2, MirrorEvent::Blocked(uri));
                }
            })),
        );
        wv.add_handler(slot, h);
    }
    // No popups at all.
    {
        let w2 = w.clone();
        let h = new_handler(
            IID_NEW_WINDOW,
            Cb::PtrPtr(Box::new(move |_sender, args| {
                let Some(args) = (unsafe { Com::borrowed(args) }) else { return };
                let uri = args.get_string(NWA_GET_URI);
                args.put_bool(NWA_PUT_HANDLED, true);
                emit(&w2, MirrorEvent::Blocked(uri));
            })),
        );
        wv.add_handler(WV_ADD_NEW_WINDOW, h);
    }
    {
        let w2 = w.clone();
        let h = new_handler(
            IID_NAV_COMPLETED,
            Cb::PtrPtr(Box::new(move |sender, args| {
                let Some(args) = (unsafe { Com::borrowed(args) }) else { return };
                let mut ok = BOOL(0);
                unsafe { args.slot::<FnPtr>(NCA_GET_IS_SUCCESS)(args.raw(), &mut ok as *mut _ as *mut c_void) };
                let url = unsafe { Com::borrowed(sender) }.map(|s| s.get_string(WV_GET_SOURCE)).unwrap_or_default();
                emit(&w2, MirrorEvent::Navigated { ok: ok.as_bool(), url });
            })),
        );
        wv.add_handler(WV_ADD_NAV_COMPLETED, h);
    }
    {
        // the page's state reports (bare mirror page); anything not from the allowed origin is dropped
        let w2 = w.clone();
        let h = new_handler(
            IID_WEB_MESSAGE,
            Cb::PtrPtr(Box::new(move |_sender, args| {
                let Some(args) = (unsafe { Com::borrowed(args) }) else { return };
                let src = args.get_string(WMA_GET_SOURCE);
                let origin = w2.upgrade().and_then(|rc| rc.borrow().origin.clone());
                if origin.is_none() || local_origin(&src) != origin {
                    return;
                }
                let json = args.get_string(WMA_GET_JSON);
                if json.len() <= 4096 {
                    emit(&w2, MirrorEvent::Message(json));
                }
            })),
        );
        wv.add_handler(WV_ADD_WEB_MESSAGE, h);
    }
    {
        let w2 = w.clone();
        let h = new_handler(IID_PROCESS_FAILED, Cb::PtrPtr(Box::new(move |_, _| emit(&w2, MirrorEvent::ProcessFailed))));
        wv.add_handler(WV_ADD_PROCESS_FAILED, h);
    }
    let mut pid = 0u32;
    unsafe { wv.slot::<FnPtr>(WV_GET_BROWSER_PID)(wv.raw(), &mut pid as *mut _ as *mut c_void) };
    let Some(rc) = w.upgrade() else {
        ctrl.call0(CTRL_CLOSE);
        return;
    };
    let pending = {
        let mut i = rc.borrow_mut();
        i.ctrl = Some(ctrl);
        i.wv = Some(wv.clone());
        i.pid = (pid != 0).then_some(pid);
        i.state = MirrorState::Ready;
        i.pending_url.take()
    };
    drop(rc);
    emit(w, MirrorEvent::Ready);
    if let Some(url) = pending {
        let u = wide(&url);
        unsafe { wv.slot::<FnPtr>(WV_NAVIGATE)(wv.raw(), u.as_ptr() as *mut c_void) };
    }
}

fn read_stream(s: &windows::Win32::System::Com::IStream) -> Option<Vec<u8>> {
    use windows::Win32::System::Com::{STREAM_SEEK_END, STREAM_SEEK_SET};
    unsafe {
        let mut size = 0u64;
        s.Seek(0, STREAM_SEEK_END, Some(&mut size as *mut u64)).ok()?;
        if size == 0 || size > 256 << 20 {
            return None;
        }
        s.Seek(0, STREAM_SEEK_SET, None).ok()?;
        let mut buf = vec![0u8; size as usize];
        let mut got = 0u32;
        s.Read(buf.as_mut_ptr() as *mut c_void, size as u32, Some(&mut got as *mut u32)).ok().ok()?;
        buf.truncate(got as usize);
        buf.starts_with(b"\x89PNG").then_some(buf)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Clipboard (declared here: the crate's windows features do not include DataExchange/Memory).

#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(owner: HWND) -> BOOL;
    fn EmptyClipboard() -> BOOL;
    fn CloseClipboard() -> BOOL;
    fn SetClipboardData(format: u32, mem: *mut c_void) -> *mut c_void;
    fn RegisterClipboardFormatW(name: PCWSTR) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(mem: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(mem: *mut c_void) -> BOOL;
    fn GlobalFree(mem: *mut c_void) -> *mut c_void;
}

const GMEM_MOVEABLE: u32 = 0x0002;
const CF_DIB: u32 = 8;

fn global_copy(data: &[u8]) -> Option<*mut c_void> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, data.len());
        if h.is_null() {
            return None;
        }
        let p = GlobalLock(h);
        if p.is_null() {
            GlobalFree(h);
            return None;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p as *mut u8, data.len());
        GlobalUnlock(h);
        Some(h)
    }
}

/// PNG -> packed bottom-up 32 bpp DIB (BITMAPINFOHEADER + pixels), via WIC.
pub fn png_to_dib(png: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    com_init();
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = windows::Win32::UI::Shell::SHCreateMemStream(Some(png))?;
        let dec = f.CreateDecoderFromStream(&stream, null(), WICDecodeMetadataCacheOnDemand).ok()?;
        let frame = dec.GetFrame(0).ok()?;
        let src = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, &frame).ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        src.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > 16384 || h > 16384 {
            return None;
        }
        let stride = w as usize * 4;
        let mut px = vec![0u8; stride * h as usize];
        src.CopyPixels(null(), stride as u32, &mut px).ok()?;
        let mut out = Vec::with_capacity(40 + px.len());
        for v in [40u32, w, h] {
            out.extend_from_slice(&v.to_le_bytes()); // biSize, biWidth, biHeight (> 0: bottom-up)
        }
        out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
        out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
        out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
        out.extend_from_slice(&(px.len() as u32).to_le_bytes()); // biSizeImage
        out.extend_from_slice(&[0u8; 16]); // ppm x/y, clrUsed, clrImportant
        for row in px.chunks_exact(stride).rev() {
            out.extend_from_slice(row);
        }
        Some(out)
    }
}

/// Put `png` on the clipboard as "PNG" and CF_DIB. False if the clipboard stayed busy or memory failed.
pub fn set_clipboard_png(owner: HWND, png: &[u8]) -> bool {
    let dib = png_to_dib(png);
    unsafe {
        let mut open = false;
        for _ in 0..10 {
            if OpenClipboard(owner).as_bool() {
                open = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !open {
            return false;
        }
        EmptyClipboard();
        let mut ok = false;
        let fmt = RegisterClipboardFormatW(windows::core::w!("PNG"));
        if fmt != 0 {
            if let Some(h) = global_copy(png) {
                if SetClipboardData(fmt, h).is_null() {
                    GlobalFree(h);
                } else {
                    ok = true;
                }
            }
        }
        if let Some(h) = dib.as_deref().and_then(global_copy) {
            if SetClipboardData(CF_DIB, h).is_null() {
                GlobalFree(h);
            } else {
                ok = true;
            }
        }
        CloseClipboard();
        ok
    }
}
