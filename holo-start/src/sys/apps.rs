//! Installed apps: the same list as Get-StartApps (shell:AppsFolder), icons, launching.
use std::path::PathBuf;

use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Foundation::{E_INVALIDARG, HWND, SIZE};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::Shell::{
    IEnumShellItems, IShellItem, IShellItem2, IShellItemImageFactory, SHCreateItemFromParsingName,
    SHGetKnownFolderItem, SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteExW, BHID_EnumItems,
    FOLDERID_AppsFolder, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI, SEE_MASK_IDLIST, SHELLEXECUTEINFOW, SIGDN_NORMALDISPLAY,
    SIGDN_PARENTRELATIVEPARSING, SIIGBF_ICONONLY, SIIGBF_RESIZETOFIT,
};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY, SW_SHOWNORMAL};

use super::util::{com_init, take_pwstr, wide};

#[derive(Clone, Debug)]
pub struct AppEntry {
    /// Display name, e.g. "Visual Studio Code".
    pub name: String,
    /// shell:AppsFolder parsing id (AppUserModelID or the desktop app's path-style id). Unique key for pins.
    pub id: String,
    /// Target executable for desktop apps (resolved .lnk), None for packaged (Store) apps.
    pub target: Option<PathBuf>,
    /// Packaged apps cannot run as administrator.
    pub packaged: bool,
}

/// Straight BGRA, premultiplied alpha, row-major, width*height*4 bytes.
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

// System.Link.TargetParsingPath
const PKEY_LINK_TARGET: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25), pid: 2 };
// System.AppUserModel.PackageFamilyName
const PKEY_PACKAGE_FAMILY: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 17 };

/// All apps, sorted case-insensitively by name. Must not block the UI thread for long (call once at start, refresh on demand).
/// Takes ~100-300 ms (shell enumeration); returns an empty list if the shell folder cannot be read.
pub fn enumerate() -> Vec<AppEntry> {
    com_init();
    let mut out = enumerate_inner().unwrap_or_default();
    sort_apps(&mut out);
    out
}

/// Case-insensitive name order, ties broken by id (stable, deterministic).
pub fn sort_apps(v: &mut [AppEntry]) {
    v.sort_by(|a, b| {
        a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id))
    });
}

fn enumerate_inner() -> windows::core::Result<Vec<AppEntry>> {
    let mut out = Vec::with_capacity(160);
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let en: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut slot: [Option<IShellItem>; 1] = [None];
            let mut fetched = 0u32;
            if en.Next(&mut slot, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = slot[0].take() else { break };
            let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).map(take_pwstr).unwrap_or_default();
            let id = item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).map(take_pwstr).unwrap_or_default();
            if name.is_empty() || id.is_empty() {
                continue;
            }
            let (mut target_s, mut pfn) = (String::new(), String::new());
            if let Ok(i2) = item.cast::<IShellItem2>() {
                target_s = i2.GetString(&PKEY_LINK_TARGET).map(take_pwstr).unwrap_or_default();
                pfn = i2.GetString(&PKEY_PACKAGE_FAMILY).map(take_pwstr).unwrap_or_default();
            }
            let packaged = !pfn.is_empty();
            out.push(AppEntry { name, id, target: if packaged { None } else { file_target(&target_s) }, packaged });
        }
    }
    Ok(out)
}

/// Keep only real file-system targets ("C:\..." or UNC), not URLs or ::{CLSID} shell targets.
pub fn file_target(s: &str) -> Option<PathBuf> {
    let b = s.as_bytes();
    let drive = b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/');
    if drive || s.starts_with(r"\\") {
        Some(PathBuf::from(s))
    } else {
        None
    }
}

/// The app's icon rendered at exactly `px` x `px` (whole-pixel sizes only: 16, 20, 24, 32, 40, 48, 64, 96).
pub fn icon(app: &AppEntry, px: u32) -> Option<Bitmap> {
    if px == 0 || px > 512 {
        return None;
    }
    com_init();
    unsafe {
        let path = wide(&format!(r"shell:AppsFolder\{}", app.id));
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None).ok()?;
        let f: IShellItemImageFactory = item.cast().ok()?;
        let hbm = f.GetImage(SIZE { cx: px as i32, cy: px as i32 }, SIIGBF_RESIZETOFIT | SIIGBF_ICONONLY).ok()?;
        let r = hbitmap_to_bgra(hbm, px);
        let _ = DeleteObject(hbm);
        r
    }
}

/// Read a 32-bpp HBITMAP into a px x px premultiplied BGRA buffer (centred if the shell returned a smaller image).
unsafe fn hbitmap_to_bgra(hbm: HBITMAP, px: u32) -> Option<Bitmap> {
    let mut bm = BITMAP::default();
    if GetObjectW(hbm, std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as _)) == 0 {
        return None;
    }
    let (w, h) = (bm.bmWidth.max(1) as u32, bm.bmHeight.unsigned_abs().max(1));
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w as i32,
        biHeight: -(h as i32), // top-down
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let dc = GetDC(HWND::default());
    let lines = GetDIBits(dc, hbm, 0, h, Some(buf.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(HWND::default(), dc);
    if lines == 0 {
        return None;
    }
    fix_alpha(&mut buf);
    if w > px || h > px {
        return None; // RESIZETOFIT never returns larger; be safe
    }
    Some(super::util::center(buf, w, h, px))
}

/// Shell bitmaps are premultiplied when they carry alpha; legacy ones have no alpha at all (all zero) -> opaque.
/// If a pixel has a colour above its alpha the data is straight alpha -> premultiply.
pub fn fix_alpha(bgra: &mut [u8]) {
    if bgra.chunks_exact(4).all(|p| p[3] == 0) {
        for p in bgra.chunks_exact_mut(4) {
            p[3] = 255;
        }
        return;
    }
    if bgra.chunks_exact(4).any(|p| p[0] > p[3] || p[1] > p[3] || p[2] > p[3]) {
        super::util::premultiply(bgra);
    }
}

/// Decode a PNG/JPEG file (e.g. a phone app icon from PhoneApp::icon_png) into a px x px premultiplied bitmap.
pub fn image_file(path: &std::path::Path, px: u32) -> Option<Bitmap> {
    let bytes = std::fs::read(path).ok()?;
    super::util::decode_image(&bytes, px)
}

/// Launch the app (`admin` = Run as administrator: UAC prompt; ignored with an Err for packaged apps).
/// Normal launches go through the shell:AppsFolder item, exactly like Start (keeps the shortcut's arguments,
/// working folder and AUMID). Run as administrator uses the resolved target (arguments of the .lnk are lost).
/// Synchronous: with `admin` it returns after the UAC prompt is answered (Err ERROR_CANCELLED if declined).
pub fn launch(app: &AppEntry, admin: bool) -> windows::core::Result<()> {
    com_init();
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    if admin {
        if app.packaged {
            return Err(E_INVALIDARG.into());
        }
        if let Some(t) = &app.target {
            return exec_file(t, "runas");
        }
        return exec_idlist(&format!(r"shell:AppsFolder\{}", app.id), Some("runas"));
    }
    exec_idlist(&format!(r"shell:AppsFolder\{}", app.id), None)
}

fn exec_file(target: &std::path::Path, verb: &str) -> windows::core::Result<()> {
    let file = wide(&target.to_string_lossy());
    let dir = wide(&target.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default());
    let verb = wide(verb);
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut sei) }
}

fn exec_idlist(parsing: &str, verb: Option<&str>) -> windows::core::Result<()> {
    let name = wide(parsing);
    let verb_w = verb.map(wide);
    unsafe {
        let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut pidl, 0, None)?;
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_IDLIST | SEE_MASK_FLAG_NO_UI,
            lpVerb: verb_w.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null()),
            lpIDList: pidl as _,
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let r = ShellExecuteExW(&mut sei);
        CoTaskMemFree(Some(pidl as _));
        r
    }
}

/// Open File Explorer with the app's target selected.
pub fn open_location(app: &AppEntry) -> windows::core::Result<()> {
    com_init();
    let Some(t) = &app.target else { return Err(E_INVALIDARG.into()) };
    let name = wide(&t.to_string_lossy());
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut pidl, 0, None)?;
        let r = SHOpenFolderAndSelectItems(pidl, None, 0);
        CoTaskMemFree(Some(pidl as _));
        r
    }
}
