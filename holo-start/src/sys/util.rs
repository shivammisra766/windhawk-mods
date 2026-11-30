//! Small shared helpers for the sys modules (not part of the UI contract).
use std::io::Write;
use std::path::Path;

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Security::Cryptography::{
    BCryptGenRandom, BCryptHash, BCRYPT_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};

/// NUL-terminated UTF-16.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn pcwstr(w: &[u16]) -> PCWSTR {
    PCWSTR(w.as_ptr())
}

/// Initialise COM (STA) once per thread. If the thread already runs another apartment, that one is used.
pub fn com_init() {
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    DONE.with(|d| {
        if !d.get() {
            // RPC_E_CHANGED_MODE (thread is MTA) is fine: shell APIs work there too.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            d.set(true);
        }
    });
}

/// Take ownership of a CoTaskMem PWSTR and free it.
pub fn take_pwstr(p: windows::core::PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as _)) };
    s
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Cryptographically random bytes (BCryptGenRandom, system RNG).
pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    let st = unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if st.is_err() {
        // Should never happen; fall back to a time/address mix so we still produce something unique.
        let seed = now_ms() as u64 ^ (&b as *const _ as u64);
        for (i, x) in b.iter_mut().enumerate() {
            *x = (seed.rotate_left((i % 64) as u32) >> 8) as u8 ^ i as u8;
        }
    }
    b
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn random_hex(nbytes: usize) -> String {
    hex(&random_bytes(nbytes))
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut out = [0u8; 32];
    let st = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) };
    if st.is_err() {
        return String::new();
    }
    hex(&out)
}

/// Write `data` to `path` atomically: unique temp file in the same folder (name not ending in .json), then rename.
pub fn atomic_write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no parent"))?;
    let tmp = dir.join(format!(".{}.tmp", random_hex(8)));
    let res = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Premultiply straight-alpha BGRA in place.
pub fn premultiply(bgra: &mut [u8]) {
    for px in bgra.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 255 {
            continue;
        }
        for c in &mut px[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
}

/// Decode an image (PNG/JPEG/...) from memory to a `px` x `px` premultiplied BGRA bitmap (aspect kept, centred).
pub fn decode_image(bytes: &[u8], px: u32) -> Option<super::apps::Bitmap> {
    use windows::Graphics::Imaging::*;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    if bytes.is_empty() || px == 0 || px > 1024 {
        return None;
    }
    let r = (|| -> windows::core::Result<super::apps::Bitmap> {
        let stream = InMemoryRandomAccessStream::new()?;
        let w = DataWriter::CreateDataWriter(&stream)?;
        w.WriteBytes(bytes)?;
        w.StoreAsync()?.get()?;
        w.FlushAsync()?.get()?;
        w.DetachStream()?;
        stream.Seek(0)?;
        let dec = BitmapDecoder::CreateAsync(&stream)?.get()?;
        let (sw, sh) = (dec.OrientedPixelWidth()?.max(1), dec.OrientedPixelHeight()?.max(1));
        let scale = (px as f64 / sw as f64).min(px as f64 / sh as f64);
        let (tw, th) = (((sw as f64 * scale).round() as u32).clamp(1, px), ((sh as f64 * scale).round() as u32).clamp(1, px));
        let t = BitmapTransform::new()?;
        t.SetScaledWidth(tw)?;
        t.SetScaledHeight(th)?;
        t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
        let data = dec
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &t,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::ColorManageToSRgb,
            )?
            .get()?;
        let raw = data.DetachPixelData()?.to_vec();
        Ok(center(raw, tw, th, px))
    })();
    r.ok()
}

/// Place a tw x th BGRA image into the centre of a transparent px x px canvas.
pub fn center(raw: Vec<u8>, tw: u32, th: u32, px: u32) -> super::apps::Bitmap {
    if tw == px && th == px && raw.len() == (px * px * 4) as usize {
        return super::apps::Bitmap { width: px, height: px, bgra: raw };
    }
    let mut out = vec![0u8; (px * px * 4) as usize];
    let (ox, oy) = ((px - tw.min(px)) / 2, (px - th.min(px)) / 2);
    for y in 0..th.min(px) {
        let src = (y * tw * 4) as usize;
        let dst = (((y + oy) * px + ox) * 4) as usize;
        let n = (tw.min(px) * 4) as usize;
        if src + n <= raw.len() {
            out[dst..dst + n].copy_from_slice(&raw[src..src + n]);
        }
    }
    super::apps::Bitmap { width: px, height: px, bgra: out }
}

pub fn hstring(s: &str) -> HSTRING {
    HSTRING::from(s)
}
