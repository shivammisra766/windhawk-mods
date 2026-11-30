//! UI (owned by the UI builder): window, Composition scene, input, QA screenshots.
mod a11y;
mod access;
mod app;
mod capture;
mod drag;
mod float;
mod gfx;
mod host;
mod math;
mod menu;
mod model;
mod phone;
mod qa;
mod scene;
mod wings;

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
    }
    if args.iter().any(|a| a.starts_with("--qa-")) {
        std::process::exit(qa::main(&args));
    }
    app::main();
}
