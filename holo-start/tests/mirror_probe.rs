//! WebView2 mirror host probe (R2-3), the `--qa-mirror-probe` equivalent. IGNORED by default (starts WebView2
//! processes for a few seconds). Nothing appears on screen: the parent is a no-activate tool window placed outside
//! every monitor. Uses a temp data dir and a local HTTP server on 127.0.0.1 (no network, no PCTracker).
//!   cargo test --test mirror_probe -- --ignored --nocapture --test-threads=1
#[path = "../src/sys/mod.rs"]
#[allow(unused)]
mod sys;

use std::cell::RefCell;
use std::io::{Read, Write};
use std::rc::Rc;
use std::time::{Duration, Instant};

use sys::mirror::{Mirror, MirrorEvent, MirrorState};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HWND, RECT, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::WindowsAndMessaging::*;

fn pump_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < limit {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    done()
}

/// Serves one small page for every request; the page tries to leave the allowed origin.
fn serve() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut s = s;
            let mut buf = [0u8; 4096];
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = s.read(&mut buf);
            let body = "<!doctype html><html><body style='background:#123'>mirror probe\
                <iframe src='http://127.0.0.2:9/frame'></iframe>\
                <script>setTimeout(function(){location.href='http://example.invalid/away'},300)</script></body></html>";
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
        }
    });
    port
}

fn offscreen_parent() -> HWND {
    unsafe {
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!("holo mirror probe"),
            WS_POPUP | WS_CLIPCHILDREN,
            -20000,
            -20000,
            420,
            860,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE); // shown, but outside every monitor
        h
    }
}

fn process_exits(pid: u32, limit: Duration) -> bool {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return true }; // already gone
        let start = Instant::now();
        let mut gone = false;
        while start.elapsed() < limit {
            if WaitForSingleObject(h, 50) == WAIT_OBJECT_0 {
                gone = true;
                break;
            }
            pump_until(Duration::from_millis(1), || false);
        }
        let _ = CloseHandle(h);
        gone
    }
}

#[test]
#[ignore]
fn mirror_probe() {
    let data = std::env::temp_dir().join(format!("holo-mirror-probe-{}", std::process::id()));
    sys::paths::set_data_dir(data.clone());
    println!("loader candidates: {:?}", sys::mirror::loader_candidates());
    println!("runtime: {:?}", sys::mirror::runtime_version());
    assert!(sys::mirror::available(), "WebView2 loader/runtime not available");

    let parent = offscreen_parent();
    let t0 = Instant::now();

    // 1. created and destroyed before it is ready: must not crash or leak a window.
    let early = Mirror::create(parent, RECT { left: 0, top: 0, right: 100, bottom: 100 }).unwrap();
    let early_host = early.hwnd();
    early.destroy();
    assert!(!unsafe { IsWindow(early_host) }.as_bool());

    // 2. full cycle
    let m = Mirror::create(parent, RECT { left: 10, top: 40, right: 410, bottom: 840 }).unwrap();
    let ev: Rc<RefCell<Vec<MirrorEvent>>> = Rc::default();
    let e2 = ev.clone();
    m.on_event(Box::new(move |e| e2.borrow_mut().push(e)));
    m.navigate("about:blank").unwrap(); // queued until ready
    assert!(m.navigate("https://example.com/").is_err());
    assert!(m.navigate("http://127.0.0.1.evil.example:80/").is_err());
    assert!(pump_until(Duration::from_secs(20), || m.state() != MirrorState::Creating), "never became ready");
    assert_eq!(m.state(), MirrorState::Ready, "events: {:?}", ev.borrow());
    println!("ready after {} ms, browser pid {:?}", t0.elapsed().as_millis(), m.browser_pid());
    assert!(pump_until(Duration::from_secs(10), || ev.borrow().iter().any(|e| matches!(e, MirrorEvent::Navigated { ok: true, .. }))),
        "about:blank did not load: {:?}", ev.borrow());

    let port = serve();
    let url = format!("http://127.0.0.1:{port}/open?t=probe&view=mirror");
    m.set_bounds(RECT { left: 10, top: 40, right: 410, bottom: 840 });
    m.navigate(&url).unwrap();
    let away = |e: &MirrorEvent| matches!(e, MirrorEvent::Blocked(u) if u.starts_with("http://example.invalid"));
    assert!(pump_until(Duration::from_secs(10), || ev.borrow().iter().any(away)), "redirect not blocked: {:?}", ev.borrow());
    assert!(ev.borrow().iter().any(|e| matches!(e, MirrorEvent::Navigated { ok: true, url: u } if u.starts_with(&url))), "{:?}", ev.borrow());
    let frame_blocked = ev.borrow().iter().any(|e| matches!(e, MirrorEvent::Blocked(u) if u.contains("127.0.0.2")));
    println!("events: {:?}", ev.borrow());
    assert!(frame_blocked, "foreign iframe not blocked");

    // 3. screenshot (PNG bytes only: the clipboard is the user's)
    let png: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::default();
    let p2 = png.clone();
    m.capture_png(Box::new(move |b| *p2.borrow_mut() = Some(b)));
    assert!(pump_until(Duration::from_secs(10), || png.borrow().is_some()), "capture never completed");
    let bytes = png.borrow_mut().take().unwrap().expect("capture failed");
    let dib = sys::mirror::png_to_dib(&bytes).expect("PNG did not decode");
    let (w, h) = (u32::from_le_bytes(dib[4..8].try_into().unwrap()), u32::from_le_bytes(dib[8..12].try_into().unwrap()));
    println!("capture: {} bytes PNG, {w}x{h}", bytes.len());
    assert!(w >= 300 && h >= 600, "capture size {w}x{h}");

    // 4. destroy: the browser process must exit
    let pid = m.browser_pid().expect("pid");
    m.destroy();
    let t1 = Instant::now();
    assert!(process_exits(pid, Duration::from_secs(10)), "msedgewebview2 {pid} still running 10 s after destroy");
    println!("browser process {pid} exited {} ms after destroy", t1.elapsed().as_millis());

    unsafe {
        let _ = DestroyWindow(parent);
    }
    let _ = std::fs::remove_dir_all(&data);
}
