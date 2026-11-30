//! QA modes (D12): render a state off-screen and save a PNG. Nothing appears on screen, no hook, no single
//! instance, no writes outside the output path (pins/phone actions are never saved in QA).
//!   --qa-shot <state> <out.png> [WxH]   states: home library jump-S end keys call-ringing call-live dnd-on offline
//!                                        reconnecting morph-mid pointer-open apps menu power account reply empty
//!                                        hover sent
//!   --qa-phone <island.json>             phone fixture (island.json format); default = the prototype's sample phone
//!   --qa-pctracker <dir>                 read the phone hub from a PCTracker folder copy
//!   --qa-pins none|<name,name,...>       pins by app name (default: the prototype's 18)
//!   --qa-wallpaper <image>               backdrop + phone screen image (default: the current desktop wallpaper)
use windows::core::Interface;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::app::{self, media_scale};
use super::capture;
use super::gfx::*;
use super::host;
use super::menu::Menu;
use super::model::*;
use super::scene::{Scene, BW};
use crate::sys;
use crate::sys::phone::{CallState, Link, PhoneHub};

/// Polish (R2-6c): the App a `uia` step lends to the window procedure while a UIA client walks it.
static QA_APP: std::sync::atomic::AtomicPtr<app::App> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

unsafe extern "system" fn qa_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if m == WM_GETOBJECT || m == super::a11y::WM_A11Y {
        let p = QA_APP.load(std::sync::atomic::Ordering::SeqCst);
        if !p.is_null() {
            if let Some(r) = (*p).qa_dispatch(h, m, w, l) {
                return r;
            }
        }
    }
    DefWindowProcW(h, m, w, l)
}

const PROTO_PINS: [&str; 18] = [
    "File Explorer", "Brave", "Microsoft Edge", "Terminal", "Visual Studio Code", "Cursor", "Claude", "ChatGPT", "PF Chat",
    "Telegram Desktop", "Discord", "Docker Desktop", "Postman", "Steam", "Stremio", "VLC media player", "Word", "Excel",
];

pub fn ws(tag: &str) {
    if std::env::var("HOLO_MEM").is_err() {
        return;
    }
    unsafe {
        use windows::Win32::System::ProcessStatus::*;
        let mut pmc = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
        let _ = GetProcessMemoryInfo(windows::Win32::System::Threading::GetCurrentProcess(), &mut pmc, pmc.cb);
        eprintln!("mem {tag}: ws {:.1} MB, private {:.1} MB, gpu {:.1} MB", pmc.WorkingSetSize as f64 / 1048576.0, pmc.PagefileUsage as f64 / 1048576.0, gpu_mb());
    }
}

fn arg(args: &[String], k: &str, n: usize) -> Option<String> { args.iter().position(|a| a == k).and_then(|i| args.get(i + n).cloned()) }

pub fn main(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--qa-mirror-live") {
        return super::float::qa_real::run_mirror(args); // the real float window + WebView2 against a (fake) agent
    }
    if args.iter().any(|a| a == "--qa-float-real") {
        return super::float::qa_real::run(args); // the real float window path, off-screen
    }
    let Some(state) = arg(args, "--qa-shot", 1) else {
        eprintln!("usage: holo-start --qa-shot <state> <out.png> [WxH] [--qa-phone f.json] [--qa-pctracker dir] [--qa-pins none|a,b]");
        return 2;
    };
    let out = arg(args, "--qa-shot", 2).unwrap_or_else(|| "qa.png".into());
    let (w, h) = arg(args, "--qa-shot", 3)
        .and_then(|s| s.split_once('x').and_then(|(a, b)| Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?))))
        .unwrap_or((1536, 864));
    let r = match arg(args, "--qa-keys", 1) {
        Some(script) => keys(&script, &out, w, h, args),
        None if super::float::qa::handles(&state) => super::float::qa::shoot(&state, &out, w, h, args), // round 2
        None if ANIM_STATES.contains(&state.as_str()) => anim_shot(&state, &out, w, h, args), // round 3
        None => shoot(&state, &out, w, h, args),
    };
    match r {
        Ok(()) => {
            println!("saved {out} ({state}, {w}x{h})");
            0
        }
        Err(e) => {
            eprintln!("qa failed: {e}");
            1
        }
    }
}

pub(super) fn setup(state: &str, w: i32, h: i32, args: &[String]) -> Result<(host::Host, Scene, PhoneHub), String> {
    let now = app::now_ms();
    // phone source
    let (hub, sample) = if let Some(dir) = arg(args, "--qa-pctracker", 1) {
        sys::paths::set_pctracker_dir(dir.clone().into());
        (PhoneHub::start_at(dir.into(), Box::new(|| {})), false)
    } else if let Some(f) = arg(args, "--qa-phone", 1) {
        let text = std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?;
        let st = sys::phone::parse_island(&text, 0, &Default::default()).ok_or("fixture is not island.json")?;
        let (_, apps) = sample_phone(now);
        (PhoneHub::fixture(st, apps), false)
    } else {
        let (st, apps) = sample_phone(now);
        (PhoneHub::fixture(st, apps), true)
    };
    ws("start");
    let apps = sys::apps::enumerate();
    ws("enumerate");
    let pins: Vec<String> = match arg(args, "--qa-pins", 1).as_deref() {
        Some("none") => Vec::new(),
        Some(list) => list.split(',').filter_map(|n| apps.iter().find(|a| a.name.eq_ignore_ascii_case(n.trim())).map(|a| a.id.clone())).collect(),
        None if state == "empty" => Vec::new(),
        None => PROTO_PINS.iter().filter_map(|n| apps.iter().find(|a| a.name == *n).map(|a| a.id.clone())).collect(),
    };
    let mut model = app::new_model(apps, pins, &hub, sample);
    ws("model");
    if sample {
        model.clock = "20:18".into();
        model.date = "Monday, November 30".into();
    }
    match state {
        "call-ringing" => {
            model.phone.call = CallState::Ringing;
            if model.phone.caller.is_empty() {
                model.phone.caller = "Amma".into();
            }
        }
        "call-live" => {
            model.phone.call = CallState::Active;
            if model.phone.caller.is_empty() {
                model.phone.caller = "Amma".into();
            }
            model.phone.call_started_ms = Some(now - 83_000);
        }
        "call-dismissed" => {
            // call guard: the user pressed End, the phone (missing its idle event) still reports the same live call
            model.phone.call = CallState::Active;
            model.phone.caller = "Amma".into();
            model.phone.call_started_ms = Some(now - 83_000);
            model.guard_report(now - 5_000);
            model.hide_call();
            model.phone.call = CallState::Active;
            model.phone.caller = "Amma".into();
            model.phone.call_started_ms = Some(now - 83_000);
            model.guard_report(now);
        }
        "call-unknown" => {
            // call guard: live, no caller name, no status change for > 2 min while the link keeps updating
            model.phone.link = Link::Connected;
            model.phone.call = CallState::Active;
            model.phone.caller.clear();
            model.phone.call_started_ms = Some(now - 200_000);
            model.guard_report(now - 130_000);
            model.guard_tick(now);
        }
        "dnd-on" => model.phone.dnd = true,
        "offline" => model.phone.link = Link::Offline,
        "reconnecting" => model.phone.link = Link::Reconnecting,
        "apps" => model.tab = Tab::Apps,
        "reply" | "sent" => {
            if let Some(n) = model.phone.notifs.iter().find(|n| n.can_reply) {
                let k = n.key.clone();
                if state == "reply" {
                    model.replying = Some(k);
                    model.reply_text = "On my way, will call in 10".into();
                } else {
                    model.sent.insert(k, "On my way, will call in 10".into());
                }
            }
        }
        _ => {}
    }

    let (ox, oy) = host::offscreen_origin();
    let host = host::create("HoloStart.QA", true, Some(qa_proc), ox, oy, w, h).map_err(|e| e.to_string())?;
    let g = Gfx::new(host.comp.clone()).map_err(|e| e.to_string())?;
    ws("gfx");
    let media = media_scale(h as f32);
    let wp = match arg(args, "--qa-wallpaper", 1) {
        Some(f) => capture::load_image(std::path::Path::new(&f), 1000),
        None => app::wallpaper(),
    };
    // backdrop: the desktop wallpaper (cover), so the bloom reads as it does on the desktop
    let backdrop = g.sprite(w as f32, h as f32, |p| {
        p.fill(0.0, 0.0, w as f32, h as f32, 0.0, Rgba::hex(0x1b2a8a));
        if let Some(b) = &wp {
            let sc = (w as f32 / b.width as f32).max(h as f32 / b.height as f32);
            let (bw, bh) = (b.width as f32 * sc, b.height as f32 * sc);
            p.bitmap(b, (w as f32 - bw) / 2.0, (h as f32 - bh) / 2.0, bw, bh, 1.0);
        }
    });
    let reply_state = model.replying.clone();
    let mut sc = Scene::new(g, model, media, media, wp, Default::default());
    ws("scene");
    sc.load_icons_sync();
    ws("icons");
    sc.root.Children().unwrap().InsertAtBottom(&backdrop).unwrap();
    sc.root.SetSize(v2(w as f32, h as f32)).unwrap();
    sc.bx = (w as f32 - BW * media) / 2.0;
    sc.by = 0.0;
    app::place_bloom(&sc);
    host.target.SetRoot(&sc.root).unwrap();
    sc.reset_view();
    sc.m.replying = reply_state;
    sc.redraw_all();
    Ok((host, sc, hub))
}

/// --qa-keys "<steps>": drive the real App logic (keyboard model, clicks, actions) off-screen, side effects logged.
/// Steps (comma separated): open | popen | Down Up Left Right Enter Space Esc PgDn PgUp Home End Tab Apps |
/// c:<chars> | click:x;y | rclick:x;y | wheel:x;y;delta | hover:x;y   (x;y in bloom CSS px)
fn keys(script: &str, out: &str, w: i32, h: i32, args: &[String]) -> Result<(), String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let (host, sc, hub) = setup("home", w, h, args)?;
    let hwnd = host.hwnd;
    let mut a = app::App::new_qa(host, sc, hub);
    let lp = |a: &app::App, x: f32, y: f32| -> isize {
        let px = (a.sc.bx + x * a.sc.g.scale) as i32;
        let py = (a.sc.by + y * a.sc.g.scale) as i32;
        ((py as isize) << 16) | (px as isize & 0xffff)
    };
    for step in script.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let n0 = a.log.len();
        let (k, arg) = step.split_once(':').unwrap_or((step, ""));
        let xy: Vec<f32> = arg.split(';').filter_map(|v| v.parse().ok()).collect();
        let vk = |v: VIRTUAL_KEY| v.0 as usize;
        match k {
            "open" => a.qa_open(false),
            "popen" => a.qa_open(true),
            "Down" => a.qa_message(WM_KEYDOWN, vk(VK_DOWN), 0),
            "Up" => a.qa_message(WM_KEYDOWN, vk(VK_UP), 0),
            "Left" => a.qa_message(WM_KEYDOWN, vk(VK_LEFT), 0),
            "Right" => a.qa_message(WM_KEYDOWN, vk(VK_RIGHT), 0),
            "Enter" => a.qa_message(WM_KEYDOWN, vk(VK_RETURN), 0),
            "Space" => a.qa_message(WM_KEYDOWN, vk(VK_SPACE), 0),
            "Esc" => a.qa_message(WM_KEYDOWN, vk(VK_ESCAPE), 0),
            "PgDn" => a.qa_message(WM_KEYDOWN, vk(VK_NEXT), 0),
            "PgUp" => a.qa_message(WM_KEYDOWN, vk(VK_PRIOR), 0),
            "Home" => a.qa_message(WM_KEYDOWN, vk(VK_HOME), 0),
            "End" => a.qa_message(WM_KEYDOWN, vk(VK_END), 0),
            "Tab" => a.qa_message(WM_KEYDOWN, vk(VK_TAB), 0),
            "Back" => a.qa_message(WM_KEYDOWN, vk(VK_BACK), 0),
            "Apps" => a.qa_message(WM_KEYDOWN, vk(VK_APPS), 0),
            "c" => {
                for ch in arg.chars() {
                    a.qa_message(WM_CHAR, ch as usize, 0);
                }
            }
            "click" | "rclick" if xy.len() == 2 => {
                let l = lp(&a, xy[0], xy[1]);
                a.qa_message(WM_MOUSEMOVE, 0, l);
                if k == "click" {
                    a.qa_message(WM_LBUTTONDOWN, 1, l);
                    a.qa_message(WM_LBUTTONUP, 0, l);
                } else {
                    a.qa_message(WM_RBUTTONUP, 0, l);
                }
            }
            // polish (R2-6b): pointer drags and held modifiers
            "down" if xy.len() == 2 => {
                let l = lp(&a, xy[0], xy[1]);
                a.qa_message(WM_MOUSEMOVE, 0, l);
                a.qa_message(WM_LBUTTONDOWN, 1, l);
            }
            "move" if xy.len() == 2 => {
                let l = lp(&a, xy[0], xy[1]);
                a.qa_message(WM_MOUSEMOVE, 1, l);
            }
            "up" if xy.len() == 2 => {
                let l = lp(&a, xy[0], xy[1]);
                a.qa_message(WM_LBUTTONUP, 0, l);
            }
            "mods" => a.qa_mods = arg.parse().unwrap_or(0),
            "uia" => uia_probe(&mut a, hwnd, arg),
            "hover" if xy.len() == 2 => {
                let l = lp(&a, xy[0], xy[1]);
                a.qa_message(WM_MOUSEMOVE, 0, l);
            }
            "wheel" if xy.len() == 3 => {
                // WM_MOUSEWHEEL carries screen coordinates
                let mut p = POINT { x: (a.sc.bx + xy[0] * a.sc.g.scale) as i32, y: (a.sc.by + xy[1] * a.sc.g.scale) as i32 };
                unsafe {
                    let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut p);
                }
                let d = (xy[2] as i16 as u16 as usize) << 16;
                a.qa_message(WM_MOUSEWHEEL, d, ((p.y as isize) << 16) | (p.x as isize & 0xffff));
            }
            _ => return Err(format!("bad step {step}")),
        }
        // settle animations (scroll/tilt, the bloom opening / collapsing) as the frame loop would
        a.qa_frames(400.0);
        for _ in 0..90 {
            a.sc.step(16.7);
        }
        let new: Vec<String> = a.log[n0..].to_vec();
        println!("{step:>14} -> focus {:?}{}{}", a.sc.focus.as_ref().map(|t| describe(&a.sc, t)), if a.sc.menu.is_some() { " [menu]" } else { "" }, if new.is_empty() { String::new() } else { format!("  {{{}}}", new.join("; ")) });
    }
    a.sc.entrance_clear();
    a.sc.paint_tilt();
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    capture::pump(300);
    let (cw, ch, px) = capture::grab(&a.sc.g, &a.sc.root.cast().unwrap()).map_err(|e| format!("capture: {e:?}"))?;
    capture::save_png(out, cw, ch, &px).map_err(|e| format!("png: {e:?}"))?;
    Ok(())
}

/// Round 3 motion states, rendered at `--qa-t <ms>` on their timeline (60 Hz steps of the real frame code):
///   open-anim      Start opening by pointer (320 ms); add --qa-kbd for the Win key's faster bloom (240 ms)
///   close-anim     Start collapsing back into the island (t ms after the close; done at 180)
///   reopen-anim    closed at 90 ms into the collapse, then reopened: t ms after the reopen (it turns around)
///   launch-anim    the first tile launched: it lifts with a glow (compositor, 180 ms), then Start collapses
/// Reduced motion: --qa-reduce (fades only).
pub const ANIM_STATES: [&str; 4] = ["open-anim", "close-anim", "reopen-anim", "launch-anim"];

fn anim_shot(state: &str, out: &str, w: i32, h: i32, args: &[String]) -> Result<(), String> {
    let t: f32 = arg(args, "--qa-t", 1).and_then(|s| s.parse().ok()).unwrap_or(100.0);
    let kbd = args.iter().any(|a| a == "--qa-kbd");
    let (host, mut sc, hub) = setup("home", w, h, args)?;
    if args.iter().any(|a| a == "--qa-reduce") {
        sc.reduce_motion = true;
    }
    let hwnd = host.hwnd;
    let mut a = app::App::new_qa(host, sc, hub);
    match state {
        "open-anim" => {
            a.qa_open(!kbd);
            a.qa_frames(t);
        }
        "close-anim" => {
            a.qa_open(true);
            a.qa_frames(400.0);
            a.qa_hide();
            a.qa_frames(t);
        }
        "reopen-anim" => {
            a.qa_open(true);
            a.qa_frames(400.0);
            a.qa_hide();
            a.qa_frames(90.0);
            a.qa_open(!kbd);
            a.qa_frames(t);
        }
        _ => {
            a.qa_open(true);
            a.qa_frames(400.0);
            let first = a.sc.first_tile().ok_or("no tile")?;
            a.activate(&first, false);
            a.qa_frames(t);
        }
    }
    println!("anim {state} t={t}: closing={} log: {}", a.qa_closing(), a.log.join("; "));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    capture::pump(300);
    let (cw, ch, px) = capture::grab(&a.sc.g, &a.sc.root.cast().unwrap()).map_err(|e| format!("capture: {e:?}"))?;
    capture::save_png(out, cw, ch, &px).map_err(|e| format!("png: {e:?}"))?;
    Ok(())
}

fn describe(sc: &Scene, t: &Target) -> String {
    match t {
        Target::Tile(..) => sc.app_of(t).map(|i| format!("tile {}", sc.m.apps[i].name)).unwrap_or_default(),
        other => format!("{other:?}"),
    }
}

fn shoot(state: &str, out: &str, w: i32, h: i32, args: &[String]) -> Result<(), String> {
    let (host, mut sc, _hub) = setup(state, w, h, args)?;
    let first = sc.first_tile();
    sc.set_focus(first.clone(), false);

    match state {
        "library" => sc.scroll_to(880.0, true),
        "jump-S" => {
            sc.jump_to('S');
            sc.y = sc.ty;
            sc.paint_flow();
        }
        "end" => {
            let m = sc.lay.max;
            sc.scroll_to(m, true);
        }
        "keys" => {
            // a visible focus ring on a library tile, as after arrow moves in the prototype
            let t = sc.lay.rows.iter().enumerate().find_map(|(ri, r)| {
                if r.kind != super::wings::RowKind::Lib {
                    return None;
                }
                r.cells.iter().position(|c| matches!(c.kind, super::wings::CellKind::App(_)) && c.phi < 0.0 && c.k == 1).map(|ci| Target::Tile(ri, ci))
            });
            if let Some(Target::Tile(r, _)) = &t {
                sc.reveal(*r);
                sc.y = sc.ty;
                sc.paint_flow();
            }
            sc.set_focus(t, true);
        }
        "hover" => {
            if let Some(t) = first.clone() {
                sc.set_hover(Some(t));
            }
        }
        "tip" => {
            // polish (R2-6c): the Power button's tooltip
            sc.set_hover(Some(Target::Power));
            sc.show_tip("Power", &Target::Power);
        }
        "drag-pin" | "drag-lib" => {
            // polish (R2-6b): a lifted tile over pinned slot 2, the neighbours making room
            let src = if state == "drag-pin" {
                pin_cell(&sc, 0)
            } else {
                let y = sc.lay.lib_y;
                sc.scroll_to(y, true);
                sc.lay.rows.iter().enumerate().find_map(|(ri, r)| {
                    if r.kind != super::wings::RowKind::Lib || !super::wings::row_live(r.pos, sc.ty) {
                        return None;
                    }
                    let ci = r.cells.iter().position(|c| matches!(c.kind, super::wings::CellKind::App(i) if !sc.m.is_pinned(i)))?;
                    Some(Target::Tile(ri, ci))
                })
            };
            if let Some(t) = src {
                let (x0, y0) = sc.center_of(&t).unwrap();
                sc.set_focus(None, false);
                sc.drag_begin(&t, x0, y0);
                for _ in 0..60 {
                    sc.step(16.7); // a library drag rolls the favourites back in first
                }
                let (x1, y1) = pin_cell(&sc, 2).and_then(|t| sc.center_of(&t)).unwrap_or((x0, y0));
                for i in 1..=12 {
                    let f = i as f32 / 12.0;
                    sc.drag_move(x0 + (x1 + 30.0 - x0) * f, y0 + (y1 + 20.0 - y0) * f);
                    sc.step(16.7);
                }
                for _ in 0..60 {
                    sc.step(16.7);
                }
                println!("drag: to {:?} order {:?}", sc.drag.as_ref().and_then(|d| d.to), sc.drag_order().map(|o| o.iter().filter_map(|id| sc.m.by_id(id)).map(|i| sc.m.apps[i].name.clone()).collect::<Vec<_>>()));
            }
        }
        "menu" => {
            if let Some(t) = first.clone() {
                let (x, y) = sc.center_of(&t).unwrap_or((300.0, 300.0));
                let i = sc.app_of(&t).unwrap();
                let pk = sc.m.apps[i].packaged;
                sc.set_focus(Some(t), true);
                sc.open_menu(Menu::app(i, true, pk), x, y, Some(i), true);
            }
        }
        "power" | "account" => {
            let t = if state == "power" { Target::Power } else { Target::Me };
            let (x, _) = sc.center_of(&t).unwrap();
            let items = if state == "power" { Menu::power() } else { Menu::account() };
            let mx = if state == "power" { x - 170.0 } else { sc.console_x() + super::scene::SIDE };
            sc.open_menu(items, mx - if state == "power" { 48.0 } else { 0.0 }, 700.0 - 20.0 - 48.0 - 120.0, None, false);
        }
        "reply" => {
            if let Some(k) = sc.m.replying.clone() {
                sc.set_focus(Some(Target::Phone(Ph::ReplyBox(k))), true);
            }
        }
        _ => {}
    }
    sc.paint_tilt();
    sc.redraw_face();
    if state == "probe" || state == "library" || state == "keys" {
        // hit-test self check: every focusable's projected centre must hit that same target
        let all = sc.focusables();
        let mut bad = 0;
        for t in &all {
            if let Some((x, y)) = sc.center_of(t) {
                let h = sc.hit(x, y);
                if h.as_ref() != Some(t) {
                    bad += 1;
                    eprintln!("probe: {t:?} centre ({x:.0},{y:.0}) hits {h:?}");
                }
            }
        }
        unsafe {
            use windows::Win32::System::ProcessStatus::*;
            let mut pmc = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
            let _ = GetProcessMemoryInfo(windows::Win32::System::Threading::GetCurrentProcess(), &mut pmc, pmc.cb);
            println!("probe: working set {:.1} MB, private {:.1} MB", pmc.WorkingSetSize as f64 / 1048576.0, pmc.PagefileUsage as f64 / 1048576.0);
        }
        println!("probe: {} targets, {} mismatches; outside (5,5) -> {:?}; shape (100,40) -> {:?}", all.len(), bad, sc.hit(5.0, 760.0), sc.hit(100.0, 40.0));
    }
    if state == "mem" {
        mem_report(&mut sc);
    }
    if state == "morph-mid" {
        sc.entrance_at(150.0);
    } else if state == "pointer-open" {
        sc.aim(300.0, 250.0, false);
        for _ in 0..200 {
            sc.step(16.7);
        }
    }
    unsafe {
        let _ = ShowWindow(host.hwnd, SW_SHOWNOACTIVATE);
    }
    capture::pump(300);
    let (cw, ch, px) = capture::grab(&sc.g, &sc.root.cast().unwrap()).map_err(|e| format!("capture: {e:?}"))?;
    capture::save_png(out, cw, ch, &px).map_err(|e| format!("png: {e:?}"))?;
    unsafe {
        let _ = DestroyWindow(host.hwnd);
    }
    Ok(())
}

fn private_mb() -> (f64, f64) {
    unsafe {
        use windows::Win32::System::ProcessStatus::*;
        let mut pmc = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
        let _ = GetProcessMemoryInfo(windows::Win32::System::Threading::GetCurrentProcess(), &mut pmc, pmc.cb);
        (pmc.WorkingSetSize as f64 / 1048576.0, pmc.PagefileUsage as f64 / 1048576.0)
    }
}

/// Polish (memory): `--qa-shot mem out.png` = open state, a burst of use (hover, scroll, face redraws), the hide path
/// (trims). The QA backdrop sprite is dropped so the numbers match the real app's. HOLO_MEM_OP=face|rail|console|island|scroll|none.
fn mem_report(sc: &mut Scene) {
    let _ = sc.root.Children().unwrap().RemoveAll();
    sc.root.Children().unwrap().InsertAtTop(&sc.bloom).unwrap();
    capture::pump(200);
    let p = |tag: &str| {
        let (ws, pv) = private_mb();
        println!("mem {tag:>8}: working set {ws:6.1} MB, private {pv:6.1} MB, gpu {:5.1} MB", gpu_mb());
    };
    p("open");
    let all = sc.focusables();
    let op = std::env::var("HOLO_MEM_OP").unwrap_or_default();
    for round in 0..6 {
        match op.as_str() {
            "face" => (0..40).for_each(|_| sc.redraw_face()),
            "rail" => (0..40).for_each(|_| sc.redraw_rail(true)),
            "console" => (0..40).for_each(|_| sc.redraw_console()),
            "island" => (0..40).for_each(|_| sc.redraw_island()),
            "scroll" => (0..40).for_each(|i| sc.scroll_to(i as f32 * 25.0, true)),
            "none" => {}
            _ => {
                for t in all.iter().take(40) {
                    sc.set_hover(Some(t.clone()));
                }
                sc.scroll_to(if round % 2 == 0 { 900.0 } else { 0.0 }, true);
                sc.redraw_all();
            }
        }
        capture::pump(30);
    }
    sc.set_hover(None);
    p("used");
    // the app's hide path: trim right away, and again once the compositor committed the last frame (T_TRIM)
    sc.release_hidden();
    capture::pump(300);
    sc.release_hidden();
    capture::pump(300);
    p("hidden");
}

/// This process's GPU memory use (adapter 0, local segment = shared system memory on an iGPU).
pub fn gpu_mb() -> f64 {
    unsafe {
        use windows::Win32::Graphics::Dxgi::*;
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return 0.0 };
        let Ok(ad) = f.EnumAdapters1(0) else { return 0.0 };
        let Ok(ad) = ad.cast::<IDXGIAdapter3>() else { return 0.0 };
        let mut a = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        let _ = ad.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut a);
        a.CurrentUsage as f64 / 1048576.0
    }
}

/// The drum cell showing pinned app number `j`.
fn pin_cell(sc: &Scene, j: usize) -> Option<Target> {
    let id = sc.m.pinned.get(j)?;
    let a = sc.m.by_id(id)?;
    sc.lay.rows.iter().enumerate().find_map(|(ri, r)| {
        if r.kind != super::wings::RowKind::Pin {
            return None;
        }
        r.cells.iter().position(|c| c.kind == super::wings::CellKind::App(a)).map(|ci| Target::Tile(ri, ci))
    })
}

/// Polish (R2-6c): `uia[:<automation id>]` = a real UI Automation client (another thread) walks the window: prints
/// the root, the element count, every element (role, name, bounds) and invokes `<automation id>` (default rail:S).
fn uia_probe(a: &mut app::App, hwnd: HWND, invoke: &str) {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Accessibility::*;
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    a.a11y_sync(hwnd);
    QA_APP.store(a as *mut app::App, std::sync::atomic::Ordering::SeqCst);
    let h = hwnd.0 as isize;
    let target = if invoke.is_empty() { "rail:S".to_string() } else { invoke.to_string() };
    let th = std::thread::spawn(move || -> Result<Vec<String>, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let ua: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
            let root = ua.ElementFromHandle(HWND(h as _)).map_err(|e| e.to_string())?;
            let mut out = vec![format!("root {:?}", root.CurrentName().map(|b| b.to_string()).unwrap_or_default())];
            let kids = root.FindAll(TreeScope_Children, &ua.CreateTrueCondition().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let n = kids.Length().unwrap_or(0);
            let mut named = 0;
            let mut sized = 0;
            for i in 0..n {
                let e = kids.GetElement(i).map_err(|e| e.to_string())?;
                let name = e.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                let id = e.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
                let ct = e.CurrentControlType().map(|c| c.0).unwrap_or(0);
                let r = e.CurrentBoundingRectangle().unwrap_or_default();
                let off = e.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false);
                if !name.is_empty() {
                    named += 1;
                }
                if r.right > r.left && r.bottom > r.top {
                    sized += 1;
                }
                let role = match ct { 50000 => "button", 50007 => "listitem", 50019 => "tab", 50011 => "menuitem", 50004 => "edit", _ => "?" };
                out.push(format!("  {role:9} {name:?} [{id}] {},{} {}x{}{}", r.left, r.top, r.right - r.left, r.bottom - r.top, if off { " offscreen" } else { "" }));
                if id == target {
                    if let Ok(ip) = e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                        out.push(format!("  -> invoke {id}: {:?}", ip.Invoke().map_err(|e| e.message())));
                    }
                }
            }
            out.insert(1, format!("elements {n}, named {named}, with bounds {sized}"));
            Ok(out)
        }
    });
    while !th.is_finished() {
        capture::pump(5);
    }
    capture::pump(50); // the posted WM_A11Y
    QA_APP.store(std::ptr::null_mut(), std::sync::atomic::Ordering::SeqCst);
    match th.join() {
        Ok(Ok(lines)) => {
            for l in lines {
                println!("uia: {l}");
            }
        }
        Ok(Err(e)) => println!("uia: client failed: {e}"),
        Err(_) => println!("uia: client panicked"),
    }
}
