//! QA states for the floating phone (D12: rendered off-screen, nothing appears, no files written, no bar messages).
//! They drive the real engine and App glue with synthetic pointer input on a fixed clock:
//!   drag-stretch drag-snapped drag-cancel   the liquid drag-out from Start (mid-stretch, just snapped, pulling home)
//!   float-hub float-mirror float-land       the floating phone (Hub, Mirror placeholder, Mirror landscape)
//!   float-small float-large                 S / L sizes (Hub)
//!   float-hung float-hung-ringing           hanging from the island (its pill exactly over the bar's)
//!   float-pull float-magnet                 pulling the hung phone down (neck), a floating phone in the magnet zone
use windows::core::Interface;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::liquid::p;
use super::{Mode, Mon};
use crate::ui::app::App;
use crate::ui::capture;
use crate::ui::phone;
use crate::ui::scene::SIDE;

pub const STATES: [&str; 14] = [
    "drag-stretch", "drag-snapped", "drag-cancel", "float-hub", "float-mirror", "float-land", "float-small", "float-large", "float-hung",
    "float-hung-ringing", "float-pull", "float-magnet", "float-reduced", "float-tip",
];

pub fn handles(state: &str) -> bool { STATES.contains(&state) }

fn step(a: &mut App, frames: usize) {
    for _ in 0..frames {
        let t = a.float.qa_now.unwrap_or(0.0) + 16.7;
        a.float.qa_now = Some(t);
        a.float_frame();
    }
}

/// Start window client px (QA: the window is the screen) as an LPARAM.
fn lp(x: f32, y: f32) -> isize { ((y as i32 as isize) << 16) | (x as i32 as isize & 0xffff) }

/// Drag the pointer from a to b over `n` frames (one move per frame).
fn drag(a: &mut App, from: (f32, f32), to: (f32, f32), n: usize) {
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let q = p(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
        a.float_pointer(q, false);
        step(a, 1);
    }
}

pub fn shoot(state: &str, out: &str, w: i32, h: i32, args: &[String]) -> Result<(), String> {
    let base = if state == "float-hung-ringing" { "call-ringing" } else { "home" };
    let (host, sc, hub) = crate::ui::qa::setup(base, w, h, args)?;
    let hwnd = host.hwnd;
    let mut a = App::new_qa(host, sc, hub);
    a.float.mon = Mon { rect: RECT { left: 0, top: 0, right: w, bottom: h }, dpi: 1.0 };
    a.float.fake_bar = true;
    a.float.qa_now = Some(1000.0);
    a.float.reduce_motion = state == "float-reduced";
    let start_closed = !state.starts_with("drag-");
    if start_closed {
        let _ = a.sc.bloom.SetIsVisible(false);
    } else {
        a.qa_open(false);
        a.qa_frames(400.0); // round 3: every open blooms; these states start from an open Start
    }
    match state {
        "drag-stretch" | "drag-snapped" | "drag-cancel" => {
            // press on the phone's body (above its header: not a control) and pull it down-left
            let s = a.sc.g.scale;
            let (fx, fy) = a.sc.face_m().project(phone::W / 2.0, 30.0);
            let (px, py) = (a.sc.bx + (fx + SIDE) * s, a.sc.by + fy * s);
            a.qa_message(WM_LBUTTONDOWN, 1, lp(px, py));
            a.qa_message(WM_MOUSEMOVE, 1, lp(px - 12.0, py + 2.0));
            if a.float.d.is_none() {
                return Err("the press on the phone body did not start a drag-out".into());
            }
            match state {
                "drag-stretch" => {
                    drag(&mut a, (px - 12.0, py + 2.0), (px - 330.0, py + 40.0), 24);
                    step(&mut a, 2);
                }
                "drag-snapped" => {
                    drag(&mut a, (px - 12.0, py + 2.0), (px - 330.0, py + 40.0), 24);
                    drag(&mut a, (px - 330.0, py + 40.0), (px - 470.0, py + 60.0), 8);
                    let snapped_at = a.float.d.as_ref().and_then(|d| d.snap.map(|s| s.t0));
                    if snapped_at.is_none() {
                        drag(&mut a, (px - 470.0, py + 60.0), (px - 560.0, py + 70.0), 6);
                    }
                    step(&mut a, 4);
                }
                _ => {
                    drag(&mut a, (px - 12.0, py + 2.0), (px - 230.0, py + 30.0), 20);
                    drag(&mut a, (px - 230.0, py + 30.0), (px - 120.0, py + 10.0), 6);
                    a.float_up(p(px - 120.0, py + 10.0));
                    step(&mut a, 6);
                }
            }
        }
        "float-tip" => {
            // polish (R2-6c): the "Always on top" tooltip under the pin button
            a.float.s.x = 174;
            a.float.s.y = 216;
            a.float_open(Some(Mode::Hub), None, false);
            a.tips.f_on = Some(super::FT::Top);
            a.ftip_show();
        }
        "float-hub" | "float-small" | "float-large" | "float-reduced" => {
            a.float.s.size = match state { "float-small" => 0, "float-large" => 2, _ => 1 };
            a.float.s.x = 174;
            a.float.s.y = 216;
            a.float_open(Some(Mode::Hub), None, false);
        }
        "float-mirror" | "float-land" => {
            a.float.s.land = state == "float-land";
            a.float.s.x = 174;
            a.float.s.y = 160;
            a.float_open(Some(Mode::Mirror), None, false);
        }
        "float-hung" | "float-hung-ringing" => {
            a.float.s.hung = true;
            a.float_open(Some(Mode::Hub), None, false);
        }
        "float-pull" => {
            a.float.s.hung = true;
            a.float_open(Some(Mode::Hub), None, false);
            let (x0, y0) = (a.float.v.px + 40.0, 24.0);
            a.float_down(p(x0, y0));
            drag(&mut a, (x0, y0), (x0 + 6.0, y0 + 58.0), 14);
            step(&mut a, 3);
        }
        "float-magnet" => {
            a.float.s.x = 900;
            a.float.s.y = 260;
            a.float_open(Some(Mode::Hub), None, false);
            let (x0, y0) = (a.float.v.px + 40.0, a.float.v.py + 24.0);
            a.float_down(p(x0, y0));
            let tx = w as f32 / 2.0 - 100.0;
            drag(&mut a, (x0, y0), (tx, 60.0), 20);
            step(&mut a, 20);
        }
        _ => return Err(format!("unknown float state {state}")),
    }
    a.float.place();
    if !a.log.is_empty() {
        println!("float qa log: {}", a.log.join("; "));
    }
    if let Some(d) = &a.float.d {
        println!("float qa: drag {:?} attached={} snap={} magnet={}", d.kind, d.attached, d.snap.is_some(), d.magnet);
    }
    println!("float qa: open={} hung={} mode={:?} view=({:.0},{:.0}) s={:.2} lay={:.0}x{:.0}", a.float.open, a.float.s.hung, a.float.s.mode, a.float.v.px, a.float.v.py, a.float.v.s, a.float.lay().w, a.float.lay().h);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    capture::pump(300);
    let (cw, ch, px) = capture::grab(&a.sc.g, &a.sc.root.cast().unwrap()).map_err(|e| format!("capture: {e:?}"))?;
    capture::save_png(out, cw, ch, &px).map_err(|e| format!("png: {e:?}"))?;
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    Ok(())
}
