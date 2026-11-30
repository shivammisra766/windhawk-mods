//! QA capture: Windows.Graphics.Capture of a composition visual -> PNG (WIC). Nothing is shown on screen:
//! the QA window sits outside every monitor and never activates.
use windows::core::{Interface, HSTRING};
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::UI::Composition::Visual;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::WinRT::Direct3D11::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::gfx::Gfx;

pub fn pump(ms: u64) {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    unsafe {
        let mut msg = MSG::default();
        while std::time::Instant::now() < end {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

/// Capture `visual` (must be in a live tree) and return straight BGRA rows (w, h, data).
pub fn grab(g: &Gfx, visual: &Visual) -> windows::core::Result<(u32, u32, Vec<u8>)> {
    grab_item(g, GraphicsCaptureItem::CreateFromVisual(visual)?)
}

fn window_item(hwnd: HWND) -> windows::core::Result<GraphicsCaptureItem> {
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    unsafe { interop.CreateForWindow(hwnd) }
}

/// A running window capture (QA frame strips): `next` returns the newest frame DWM produced since the last call.
pub struct WinCap {
    pool: Direct3D11CaptureFramePool,
    session: windows::Graphics::Capture::GraphicsCaptureSession,
    dev: IDirect3DDevice,
    size: windows::Graphics::SizeInt32,
}
impl WinCap {
    pub fn new(g: &Gfx, hwnd: HWND) -> windows::core::Result<WinCap> {
        let item = window_item(hwnd)?;
        let size = item.Size()?;
        let dev: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&g.dxgi)?.cast()? };
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&dev, DirectXPixelFormat::B8G8R8A8UIntNormalized, 3, size)?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        session.StartCapture()?;
        Ok(WinCap { pool, session, dev, size })
    }
    /// The newest frame (None if DWM produced none since the last call).
    pub fn next(&mut self, g: &Gfx) -> Option<(u32, u32, Vec<u8>)> {
        let mut last = None;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            last = Some(f);
        }
        let f = last?;
        let cs = f.ContentSize().ok()?;
        if cs.Width != self.size.Width || cs.Height != self.size.Height {
            self.size = cs;
            let _ = self.pool.Recreate(&self.dev, DirectXPixelFormat::B8G8R8A8UIntNormalized, 3, cs);
        }
        let (w, h, mut px) = read_frame(g, &f).ok()?;
        // the texture may be larger than the content right after a resize: crop
        let (cw, ch) = ((cs.Width as u32).min(w), (cs.Height as u32).min(h));
        if cw != w || ch != h {
            let mut out = vec![0u8; (cw * ch * 4) as usize];
            for y in 0..ch as usize {
                out[y * cw as usize * 4..(y + 1) * cw as usize * 4].copy_from_slice(&px[y * w as usize * 4..y * w as usize * 4 + cw as usize * 4]);
            }
            px = out;
        }
        Some((cw, ch, px))
    }
}
impl Drop for WinCap {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

fn read_frame(g: &Gfx, frame: &windows::Graphics::Capture::Direct3D11CaptureFrame) -> windows::core::Result<(u32, u32, Vec<u8>)> {
    let surf = frame.Surface()?;
    let access: IDirect3DDxgiInterfaceAccess = surf.cast()?;
    let tex: ID3D11Texture2D = unsafe { access.GetInterface()? };
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { tex.GetDesc(&mut desc) };
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    desc.MiscFlags = 0;
    let mut staging = None;
    unsafe { g.d3d.CreateTexture2D(&desc, None, Some(&mut staging))? };
    let staging = staging.unwrap();
    unsafe { g.d3d_ctx.CopyResource(&staging, &tex) };
    let (w, h) = (desc.Width, desc.Height);
    let mut out = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        g.d3d_ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        for y in 0..h as usize {
            let src = std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), (w * 4) as usize);
            out[y * (w * 4) as usize..(y + 1) * (w * 4) as usize].copy_from_slice(src);
        }
        g.d3d_ctx.Unmap(&staging, 0);
    }
    Ok((w, h, out))
}

fn grab_item(g: &Gfx, item: GraphicsCaptureItem) -> windows::core::Result<(u32, u32, Vec<u8>)> {
    let size = item.Size()?;
    let dev: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&g.dxgi)?.cast()? };
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&dev, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
    let session = pool.CreateCaptureSession(&item)?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    session.StartCapture()?;
    let t0 = std::time::Instant::now();
    let mut got = None;
    let mut seen = 0;
    while t0.elapsed().as_millis() < 5000 {
        pump(30);
        if let Ok(f) = pool.TryGetNextFrame() {
            seen += 1;
            got = Some(f);
            if seen >= 2 {
                break; // second frame: everything has settled
            }
        }
    }
    let frame = got.ok_or_else(|| windows::core::Error::new(E_FAIL, "no capture frame"))?;
    let surf = frame.Surface()?;
    let access: IDirect3DDxgiInterfaceAccess = surf.cast()?;
    let tex: ID3D11Texture2D = unsafe { access.GetInterface()? };
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { tex.GetDesc(&mut desc) };
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    desc.MiscFlags = 0;
    let mut staging = None;
    unsafe { g.d3d.CreateTexture2D(&desc, None, Some(&mut staging))? };
    let staging = staging.unwrap();
    unsafe { g.d3d_ctx.CopyResource(&staging, &tex) };
    let (w, h) = (desc.Width, desc.Height);
    let mut out = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        g.d3d_ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        for y in 0..h as usize {
            let src = std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), (w * 4) as usize);
            out[y * (w * 4) as usize..(y + 1) * (w * 4) as usize].copy_from_slice(src);
        }
        g.d3d_ctx.Unmap(&staging, 0);
    }
    let _ = session.Close();
    let _ = pool.Close();
    Ok((w, h, out))
}

pub fn save_png(path: &str, w: u32, h: u32, bgra: &[u8]) -> windows::core::Result<()> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        if let Some(dir) = std::path::Path::new(path).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let stream = f.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let enc = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.unwrap();
        frame.Initialize(None)?;
        frame.SetSize(w, h)?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt)?;
        frame.WritePixels(h, w * 4, bgra)?;
        frame.Commit()?;
        enc.Commit()?;
    }
    Ok(())
}

/// Load an image file (wallpaper) as premultiplied BGRA scaled to fit `max_w` wide.
pub fn load_image(path: &std::path::Path, max_w: u32) -> Option<crate::sys::apps::Bitmap> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let dec = f.CreateDecoderFromFilename(&HSTRING::from(path.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        let fr = dec.GetFrame(0).ok()?;
        let (mut w, mut h) = (0, 0);
        fr.GetSize(&mut w, &mut h).ok()?;
        let tw = max_w.min(w).max(1);
        let th = ((h as f32) * tw as f32 / w as f32).round().max(1.0) as u32;
        let sc = f.CreateBitmapScaler().ok()?;
        sc.Initialize(&fr, tw, th, WICBitmapInterpolationModeFant).ok()?;
        let conv = f.CreateFormatConverter().ok()?;
        conv.Initialize(&sc, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut buf = vec![0u8; (tw * th * 4) as usize];
        conv.CopyPixels(std::ptr::null(), tw * 4, &mut buf).ok()?;
        Some(crate::sys::apps::Bitmap { width: tw, height: th, bgra: buf })
    }
}
