//! The Win32 host: window class, creation, the compositor on this thread, DesktopWindowTarget.
use windows::core::{w, Interface, PCWSTR, HSTRING};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Compositor;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Host {
    pub _dq: DispatcherQueueController,
    pub comp: Compositor,
    pub hwnd: HWND,
    pub target: DesktopWindowTarget,
}

pub fn dispatcher() -> DispatcherQueueController {
    unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })
        .unwrap()
    }
}

/// Create the window. `qa` = off-screen, never activated, different class (other tools must not find it).
pub fn create(class: &str, qa: bool, wndproc: WNDPROC, x: i32, y: i32, w: i32, h: i32) -> windows::core::Result<Host> {
    let dq = dispatcher();
    let comp = Compositor::new()?;
    unsafe {
        let inst = GetModuleHandleW(None)?;
        let cls = HSTRING::from(class);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: wndproc,
            hInstance: inst.into(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let mut ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        if qa {
            ex |= WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
        }
        let hwnd = CreateWindowExW(ex, PCWSTR(cls.as_ptr()), w!("Start"), WS_POPUP, x, y, w, h, None, None, inst, None)?;
        let interop: ICompositorDesktopInterop = comp.cast()?;
        let target = interop.CreateDesktopWindowTarget(hwnd, true)?;
        Ok(Host { _dq: dq, comp, hwnd, target })
    }
}

/// A point outside every monitor (right of the virtual screen) for the QA window.
pub fn offscreen_origin() -> (i32, i32) {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        (vx + vw + 400, vy)
    }
}
