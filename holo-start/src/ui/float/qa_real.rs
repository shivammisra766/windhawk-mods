//! `--qa-float-real [N] [--qa-dir dir]`: the REAL floating-phone path, off-screen (D12).
//! Unlike the --qa-shot float states (which render the float tree into the QA root), this creates the real
//! HoloStart.Phone window (QA class HoloStart.QAPhone) and its own DesktopWindowTarget on a fake monitor placed
//! outside every real one, lends the App to the window procedure (real timers / capture changes / moves reach it),
//! and drives the drag sequence through the same functions the pointer handlers call, one WM_FRAME per vsync:
//!   press on Start's phone, move out past the snap, release floating; grip -> magnet zone -> hangs; short pull
//!   springs back; long pull tears free; floating -> island docks; Put back; drag-out cancelled on Start;
//!   Mirror open/close (WebView2 child) if the runtime is installed.
//! N iterations (default 1). A vectored exception handler logs any access violation with the step it happened in
//! and the module+offset return addresses on the faulting stack. Nothing is written outside --qa-dir (default
//! %TEMP%\holo-qa-float-real): data_dir and the PCTracker root point there; no bar messages, no settings, no focus.
use std::sync::Mutex;

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::engine::Kind;
use super::liquid::{p, P};
use super::{Mode, Mon, FT};
use crate::sys;
use crate::ui::app::{self, App, WM_FRAME};
use crate::ui::phone;
use crate::ui::scene::SIDE;

static CRUMB: Mutex<String> = Mutex::new(String::new());
fn crumb(s: String) {
    if let Ok(mut c) = CRUMB.try_lock() {
        *c = s;
    }
}

fn module_of(addr: usize) -> String {
    unsafe {
        let mut h = HMODULE::default();
        let f = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        if GetModuleHandleExW(f, windows::core::PCWSTR(addr as *const u16), &mut h).is_err() {
            return String::new();
        }
        let mut buf = [0u16; 260];
        let n = GetModuleFileNameW(h, &mut buf) as usize;
        let name = String::from_utf16_lossy(&buf[..n]);
        let name = name.rsplit('\\').next().unwrap_or("").to_string();
        format!("{name}+0x{:x}", addr - h.0 as usize)
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn AddVectoredExceptionHandler(first: u32, h: unsafe extern "system" fn(*mut *mut u8) -> i32) -> *mut u8;
}

/// EXCEPTION_POINTERS { EXCEPTION_RECORD*, CONTEXT* } read raw (no extra windows-crate features): record = code u32 @0,
/// address @16, NumberParameters u32 @24, ExceptionInformation[] @32; AMD64 CONTEXT: Rsp @0x98, Rip @0xF8.
unsafe extern "system" fn veh(info: *mut *mut u8) -> i32 {
    let rec = *info;
    let ctx = *info.add(1);
    let code = *(rec as *const u32);
    if !matches!(code, 0xc0000005 | 0xc0000374 | 0xc0000409 | 0xc000001d) {
        return 0; // EXCEPTION_CONTINUE_SEARCH
    }
    let at = *(rec.add(16) as *const usize);
    let np = *(rec.add(24) as *const u32);
    let ei = rec.add(32) as *const usize;
    let rsp = *(ctx.add(0x98) as *const usize);
    let rip = *(ctx.add(0xF8) as *const usize);
    let step = CRUMB.try_lock().map(|c| c.clone()).unwrap_or_default();
    let mut s = format!("VEH: exception 0x{code:08x} at {} (rip {rip:x}) during [{step}]", module_of(at));
    if np >= 2 {
        s += &format!(" access {} 0x{:x}", *ei, *ei.add(1));
    }
    s += "\n  stack:";
    let sp = rsp as *const usize;
    let mut k = 0;
    for i in 0..2048 {
        let v = *sp.add(i);
        if v > 0x10000 {
            let m = module_of(v);
            if !m.is_empty() {
                s += &format!("\n    [rsp+{:x}] {m}", i * 8);
                k += 1;
                if k >= 32 {
                    break;
                }
            }
        }
    }
    eprintln!("{s}");
    0
}

fn lp(x: f32, y: f32) -> isize { ((y.round() as i32 as isize) << 16) | (x.round() as i32 as isize & 0xffff) }

/// One frame the way the app does it: wait for the compositor's vsync, then WM_FRAME, then the queue.
fn frame() -> bool {
    unsafe {
        let _ = windows::Win32::Graphics::Dwm::DwmFlush();
    }
    let moving = app::qa_with(|a| {
        a.qa_message(WM_FRAME, 0, 0);
        a.float.d.is_some() || a.float.v.wob != 0.0 && a.float.now() - a.float.v.wob < 700.0
    });
    pump();
    moving
}

/// Dispatch what the windows really received (timers, capture changes, WebView2) through the app's wndproc.
fn pump() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn pump_for(ms: u64) {
    let t = std::time::Instant::now();
    while t.elapsed().as_millis() < ms as u128 {
        pump();
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
}

/// Frames until nothing moves (or `max` ms).
fn settle(max: u64) {
    let t = std::time::Instant::now();
    while frame() && t.elapsed().as_millis() < max as u128 {}
}

/// A pointer message to the float window at ML point q, in its client px (as Windows would send it).
fn fmsg(msg: u32, wp: usize, q: P) {
    app::qa_with(|a| {
        let h = a.float.hwnd;
        let (o, d) = (a.float.org, a.float.mon.dpi);
        let _ = a.qa_dispatch(h, msg, WPARAM(wp), LPARAM(lp((q.x - o.x) * d, (q.y - o.y) * d)));
    });
}

/// Drag the pointer (button down) across the float window from a to b, one move per frame.
fn fdrag(a: P, b: P, n: usize) -> P {
    for i in 1..=n {
        let t = i as f32 / n as f32;
        fmsg(WM_MOUSEMOVE, 1, p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
        frame();
    }
    b
}

/// The centre of a float control in ML.
fn ctl(t: FT) -> Option<P> {
    app::qa_with(|a| {
        let f = &a.float;
        let (r, _) = f.hits.iter().find(|(_, x)| *x == t)?.clone();
        let l = f.local(p(0.0, 0.0));
        Some(p(r.left + r.width / 2.0 - l.x, r.top + r.height / 2.0 - l.y))
    })
}

fn click(t: FT) -> Result<(), String> {
    let q = ctl(t.clone()).ok_or(format!("no {t:?} control on the floating phone"))?;
    fmsg(WM_LBUTTONDOWN, 1, q);
    fmsg(WM_LBUTTONUP, 0, q);
    pump();
    Ok(())
}

struct St { open: bool, hung: bool, drag: Option<Kind>, wnd: bool, target: bool, visible: bool, overlay: bool }
fn st() -> St {
    app::qa_with(|a| {
        let f = &a.float;
        let wnd = !f.hwnd.is_invalid() && unsafe { IsWindow(f.hwnd).as_bool() };
        St { open: f.open, hung: f.s.hung, drag: f.d.as_ref().map(|d| d.kind), wnd, target: f.target.is_some(), visible: wnd && unsafe { IsWindowVisible(f.hwnd).as_bool() }, overlay: f.overlay }
    })
}
fn expect(what: &str, ok: bool) -> Result<(), String> { if ok { Ok(()) } else { Err(format!("unexpected state after {what}")) } }

/// Start open, pointer down on its phone's body (not a control); returns the press point (Start client px).
fn start_press() -> (f32, f32) {
    app::qa_with(|a| {
        if !a.open {
            a.qa_open(false);
            a.qa_frames(400.0);
        }
        let _ = a.sc.bloom.SetIsVisible(true);
        let s = a.sc.g.scale;
        let (fx, fy) = a.sc.face_m().project(phone::W / 2.0, 30.0);
        let (px, py) = (a.sc.bx + (fx + SIDE) * s, a.sc.by + fy * s);
        a.qa_message(WM_LBUTTONDOWN, 1, lp(px, py));
        a.qa_message(WM_MOUSEMOVE, 1, lp(px - 4.0, py + 1.0));
        a.qa_message(WM_MOUSEMOVE, 1, lp(px - 16.0, py + 2.0)); // > 10 px (logical): the float window takes the drag
        (px, py)
    })
}

fn sequence(i: usize, mirror: bool) -> Result<(), String> {
    let dpi = app::qa_with(|a| a.float.mon.dpi);
    let ml = |x: f32, y: f32| p(x / dpi, y / dpi);

    // 1. out of Start, past the snap, released floating
    crumb(format!("#{i} drag-out press"));
    let (px, py) = start_press();
    let s = st();
    expect("the press on Start's phone (drag-out did not start / no real window)", s.drag == Some(Kind::Out) && s.wnd && s.target && s.overlay)?;
    crumb(format!("#{i} drag-out move"));
    let q = fdrag(ml(px - 16.0, py + 2.0), ml(px - 330.0, py + 60.0), 24);
    let q = fdrag(q, ml(px - 600.0, py + 220.0), 16);
    crumb(format!("#{i} drag-out release"));
    fmsg(WM_LBUTTONUP, 0, q);
    settle(2500);
    let s = st();
    expect("drag-out release", s.open && !s.hung && s.drag.is_none() && s.visible && !s.overlay)?;

    // 2. grip -> magnet zone -> hangs from the island
    crumb(format!("#{i} hang"));
    let g = ctl(FT::Grip).ok_or("no grip")?;
    fmsg(WM_LBUTTONDOWN, 1, g);
    let isl = app::qa_with(|a| a.float.isl_rect());
    let q = fdrag(g, p(isl.left + isl.width / 2.0 - 20.0, isl.top + isl.height + 30.0), 30);
    fmsg(WM_LBUTTONUP, 0, q);
    settle(2500);
    let s = st();
    expect("dropping in the magnet zone", s.open && s.hung && s.drag.is_none())?;

    // 3. short pull springs back, long pull tears free
    crumb(format!("#{i} short pull"));
    let g = ctl(FT::Grip).ok_or("no grip (hung)")?;
    fmsg(WM_LBUTTONDOWN, 1, g);
    let q = fdrag(g, p(g.x + 4.0, g.y + 60.0), 10);
    fmsg(WM_LBUTTONUP, 0, q);
    settle(2500);
    expect("a short pull", st().hung)?;
    crumb(format!("#{i} tear free"));
    let g = ctl(FT::Grip).ok_or("no grip (hung)")?;
    fmsg(WM_LBUTTONDOWN, 1, g);
    let q = fdrag(g, p(g.x + 30.0, g.y + 340.0), 26);
    fmsg(WM_LBUTTONUP, 0, q);
    settle(2500);
    let s = st();
    expect("tearing free", s.open && !s.hung && s.drag.is_none())?;

    // 4. floating -> island docks it
    crumb(format!("#{i} dock back"));
    let g = ctl(FT::Grip).ok_or("no grip")?;
    fmsg(WM_LBUTTONDOWN, 1, g);
    let q = fdrag(g, p(isl.left + isl.width / 2.0 + 10.0, isl.top + isl.height + 20.0), 24);
    fmsg(WM_LBUTTONUP, 0, q);
    settle(2500);
    expect("docking back", st().hung)?;

    // 5. put back (the controls row button)
    crumb(format!("#{i} put back"));
    click(FT::Back)?;
    settle(1000);
    pump_for(300); // the fold back into the island (180 ms) ends, then the window hides
    let s = st();
    expect("put back", !s.open && !s.visible)?;

    // 6. a drag-out cancelled by dropping back on Start (the neck pulls it home)
    crumb(format!("#{i} cancel"));
    let (px, py) = start_press();
    expect("the second press", st().drag == Some(Kind::Out))?;
    let q = fdrag(ml(px - 16.0, py + 2.0), ml(px - 200.0, py + 30.0), 14);
    let q = fdrag(q, ml(px - 40.0, py + 6.0), 8);
    fmsg(WM_LBUTTONUP, 0, q);
    settle(2500);
    let s = st();
    expect("a cancelled drag-out", !s.open && s.drag.is_none() && !s.visible)?;
    app::qa_with(|a| {
        if !a.open {
            a.qa_open(false);
            a.qa_frames(400.0);
        }
    });

    // 7. Mirror (a WebView2 child of the float window) shown, dragged, hidden; then put back
    if mirror {
        crumb(format!("#{i} mirror open"));
        app::qa_with(|a| a.float_open(Some(Mode::Mirror), None, false));
        pump_for(1200);
        let has = app::qa_with(|a| a.float.mirror.is_some());
        crumb(format!("#{i} mirror drag"));
        let g = ctl(FT::Grip).ok_or("no grip (mirror)")?;
        fmsg(WM_LBUTTONDOWN, 1, g);
        let q = fdrag(g, p(g.x - 120.0, g.y + 40.0), 12);
        fmsg(WM_LBUTTONUP, 0, q);
        settle(2500);
        crumb(format!("#{i} mirror close"));
        click(FT::Mode(Mode::Hub))?;
        pump_for(200);
        let gone = app::qa_with(|a| a.float.mirror.is_none());
        expect("mirror open/close", has && gone)?;
        click(FT::Back)?;
        settle(500);
        expect("put back after mirror", !st().open)?;
    }
    crumb(format!("#{i} done"));
    Ok(())
}

pub fn run(args: &[String]) -> i32 {
    let arg = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned());
    let n: usize = arg("--qa-float-real").and_then(|s| s.parse().ok()).unwrap_or(1);
    let dpi: f32 = 1.0; // Start's QA scene is rendered at 1x; the fake monitor matches it
    let dir = std::path::PathBuf::from(arg("--qa-dir").unwrap_or_else(|| std::env::temp_dir().join("holo-qa-float-real").to_string_lossy().into_owned()));
    let _ = std::fs::create_dir_all(dir.join("data"));
    let _ = std::fs::create_dir_all(dir.join("pctracker"));
    sys::paths::set_data_dir(dir.join("data"));
    sys::paths::set_pctracker_dir(dir.join("pctracker"));
    unsafe {
        AddVectoredExceptionHandler(1, veh);
    }
    let (w, h) = (1536, 864);
    let (host, sc, hub) = match crate::ui::qa::setup("home", w, h, args) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("qa failed: {e}");
            return 1;
        }
    };
    let hwnd = host.hwnd;
    let mut a = App::new_qa(host, sc, hub);
    a.float.real = true;
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    // the fake monitor = the off-screen QA window (Start fills it like the real one fills its monitor)
    a.float.mon = Mon { rect: RECT { left: r.left, top: r.top, right: r.left + (w as f32 * dpi) as i32, bottom: r.top + (h as f32 * dpi) as i32 }, dpi };
    a.float.qa_now = None; // the real clock
    app::qa_install(a);
    let mirror = sys::mirror::available();
    println!("qa-float-real: {n} iteration(s), dpi {dpi}, mirror {}", if mirror { "yes (WebView2 runtime found)" } else { "skipped (no WebView2 runtime)" });
    let mut code = 0;
    for i in 1..=n {
        let t = std::time::Instant::now();
        match sequence(i, mirror) {
            Ok(()) => println!("  #{i} ok ({} ms)", t.elapsed().as_millis()),
            Err(e) => {
                eprintln!("  #{i} FAILED: {e}");
                code = 1;
                break;
            }
        }
    }
    let log = app::qa_with(|a| std::mem::take(&mut a.log));
    let (fw, lw) = app::qa_with(|a| (a.float.hwnd, a.float.lhwnd));
    println!("qa-float-real: effects logged: {}", log.len());
    let a = app::qa_uninstall();
    unsafe {
        if !lw.is_invalid() {
            let _ = DestroyWindow(lw);
        }
        if !fw.is_invalid() {
            let _ = DestroyWindow(fw);
        }
        let _ = DestroyWindow(hwnd);
    }
    drop(a);
    if code == 0 {
        println!("qa-float-real: all {n} iteration(s) passed");
    }
    code
}

/// `--qa-mirror-live <outdir> [--qa-dir dir] [--qa-secs N] [--qa-move]`: the real floating phone in Mirror mode,
/// off-screen, doing the REAL panel handshake against whatever answers in <qa-dir>\pctracker (the QA fake agent
/// `qa\r3\tools\fakeagent.py` serving the real pc-agent page). Saves a window capture (composition + the WebView2
/// child) every 250 ms as <outdir>\m-<ms>.png and logs every mirror state change. --qa-move: after 4 s, drag the
/// phone by its grip in a circle for 2 s capturing EVERY frame as <outdir>\mv-<n>.png (glitch hunt, item 4).
pub fn run_mirror(args: &[String]) -> i32 {
    let arg = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned());
    let Some(out) = arg("--qa-mirror-live") else { return 2 };
    let secs: f64 = arg("--qa-secs").and_then(|s| s.parse().ok()).unwrap_or(8.0);
    let mv = args.iter().any(|a| a == "--qa-move");
    let dir = std::path::PathBuf::from(arg("--qa-dir").unwrap_or_else(|| std::env::temp_dir().join("holo-qa-mirror").to_string_lossy().into_owned()));
    let _ = std::fs::create_dir_all(dir.join("data"));
    let _ = std::fs::create_dir_all(dir.join("pctracker").join("control").join("phone"));
    let _ = std::fs::create_dir_all(&out);
    sys::paths::set_data_dir(dir.join("data"));
    sys::paths::set_pctracker_dir(dir.join("pctracker"));
    let (w, h) = (1536, 864);
    let (host, sc, hub) = match crate::ui::qa::setup("home", w, h, args) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("qa failed: {e}");
            return 1;
        }
    };
    let hwnd = host.hwnd;
    let mut a = App::new_qa(host, sc, hub);
    a.float.real = true;
    a.float.qa_agent = true;
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    a.float.mon = Mon { rect: RECT { left: r.left, top: r.top, right: r.left + w, bottom: r.top + h }, dpi: 1.0 };
    a.float.qa_now = None;
    app::qa_install(a);
    app::qa_with(|a| a.float_open(Some(Mode::Mirror), None, false));
    let fw = app::qa_with(|a| a.float.hwnd);
    let mut cap = app::qa_with(|a| crate::ui::capture::WinCap::new(&a.sc.g, fw).ok());
    let t0 = std::time::Instant::now();
    let mut last_state = String::new();
    let mut next_shot = 0.0;
    let mut moved = false;
    while t0.elapsed().as_secs_f64() < secs {
        frame();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let stv = app::qa_with(|a| format!("{:?} webview={}", a.float.mstate, a.float.mirror.as_ref().map(|m| unsafe { IsWindowVisible(m.hwnd()).as_bool() }).unwrap_or(false)));
        if stv != last_state {
            println!("{ms:>6.0} ms  {stv}");
            last_state = stv;
        }
        if ms >= next_shot || ms < 400.0 {
            if ms >= next_shot {
                next_shot += 250.0;
            }
            if let Some(c) = cap.as_mut() {
                if let Some((cw, ch, px)) = app::qa_with(|a| c.next(&a.sc.g)) {
                    let _ = crate::ui::capture::save_png(&format!("{out}/m-{:05}.png", ms as u32), cw, ch, &px);
                }
            }
        }
        if mv && !moved && ms > 4000.0 {
            moved = true;
            let g = ctl(FT::Grip).unwrap_or(p(140.0, 25.0));
            fmsg(WM_LBUTTONDOWN, 1, g);
            let n = 120;
            for i in 1..=n {
                let t = i as f32 / n as f32 * std::f32::consts::TAU;
                let q = p(g.x + 160.0 * t.sin(), g.y + 90.0 * (1.0 - t.cos()));
                fmsg(WM_MOUSEMOVE, 1, q);
                frame();
                if i % 30 == 0 {
                    let mut wr = RECT::default();
                    unsafe {
                        let _ = GetWindowRect(fw, &mut wr);
                    }
                    println!("move {i}: window at ({}, {}) {}x{}", wr.left, wr.top, wr.right - wr.left, wr.bottom - wr.top);
                }
                if let Some(c) = cap.as_mut() {
                    if let Some((cw, ch, px)) = app::qa_with(|a| c.next(&a.sc.g)) {
                        let _ = crate::ui::capture::save_png(&format!("{out}/mv-{i:03}.png"), cw, ch, &px);
                    }
                }
            }
            fmsg(WM_LBUTTONUP, 0, g);
            settle(1500);
        }
    }
    if args.iter().any(|a| a == "--qa-putback") {
        // put back: the phone folds into its island, every frame captured (pb-NNN), then the window is hidden
        let _ = click(FT::Back);
        let t1 = std::time::Instant::now();
        let mut i = 0;
        while t1.elapsed().as_millis() < 600 {
            frame();
            i += 1;
            if let Some(c) = cap.as_mut() {
                if let Some((cw, ch, px)) = app::qa_with(|a| c.next(&a.sc.g)) {
                    let _ = crate::ui::capture::save_png(&format!("{out}/pb-{i:03}-{:03}ms.png", t1.elapsed().as_millis()), cw, ch, &px);
                }
            }
        }
        println!("put back: window {:?} visible after 600 ms: {}", fw, unsafe { IsWindowVisible(fw).as_bool() });
    }
    drop(cap);
    let log = app::qa_with(|a| std::mem::take(&mut a.log));
    for l in log {
        println!("effect: {l}");
    }
    let lw = app::qa_with(|a| a.float.lhwnd);
    let a = app::qa_uninstall();
    unsafe {
        if !lw.is_invalid() {
            let _ = DestroyWindow(lw);
        }
        if !fw.is_invalid() {
            let _ = DestroyWindow(fw);
        }
        let _ = DestroyWindow(hwnd);
    }
    drop(a);
    0
}
