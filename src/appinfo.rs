//! Apps' display names and icons, for game profiles ("VALORANT" with its icon instead of
//! "valorant.exe"). Read from the exe file itself: the name from its version information
//! (FileDescription, then ProductName), the icon at 64 px with rounded corners.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::UI::Shell::SHDefExtractIconW;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

/// Icon size in pixels.
pub const SIZE: usize = 64;

#[derive(Clone)]
pub struct AppInfo {
    pub name: String,
    /// RGBA, SIZE x SIZE, corners already rounded; None when the exe has no icon
    pub icon: Option<Vec<u8>>,
}

fn paths() -> &'static Mutex<HashMap<String, String>> {
    static P: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    P.get_or_init(Default::default)
}

fn cache() -> &'static Mutex<HashMap<String, AppInfo>> {
    static C: OnceLock<Mutex<HashMap<String, AppInfo>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// Notes where an exe lives (seen in front, or saved with a game profile).
pub fn remember(exe: &str, path: &str) {
    if exe.is_empty() || path.is_empty() {
        return;
    }
    let mut p = paths().lock().unwrap();
    if p.get(exe).map(|x| x.as_str()) != Some(path) {
        p.insert(exe.to_string(), path.to_string());
        cache().lock().unwrap().remove(exe);
    }
}

pub fn path_of(exe: &str) -> Option<String> {
    paths().lock().unwrap().get(exe).cloned()
}

/// Name and icon of an app by its lower-case file name; cached.
pub fn get(exe: &str) -> AppInfo {
    if let Some(i) = cache().lock().unwrap().get(exe) {
        return i.clone();
    }
    let path = path_of(exe);
    let info = AppInfo {
        name: path.as_deref().and_then(version_name).unwrap_or_else(|| crate::insights::pretty(exe)),
        icon: path.as_deref().and_then(|p| icon_rgba(p, 0)).or_else(generic_icon),
    };
    cache().lock().unwrap().insert(exe.to_string(), info.clone());
    info
}

pub fn name(exe: &str) -> String {
    get(exe).name
}

/// The icon as a Slint image (empty when there is none).
pub fn slint_icon(exe: &str) -> slint::Image {
    match get(exe).icon {
        Some(px) => {
            let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&px, SIZE as u32, SIZE as u32);
            slint::Image::from_rgba8(buf)
        }
        None => slint::Image::default(),
    }
}

/// The icon as a PNG file (for the phone).
pub fn png(exe: &str) -> Option<Vec<u8>> {
    get(exe).icon.map(|px| encode_png(&px, SIZE as u32, SIZE as u32))
}

fn version_name(path: &str) -> Option<String> {
    unsafe {
        let p = HSTRING::from(path);
        let size = GetFileVersionInfoSizeW(&p, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&p, None, size, data.as_mut_ptr() as *mut _).ok()?;
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let mut langs: Vec<String> = Vec::new();
        if VerQueryValueW(data.as_ptr() as *const _, &HSTRING::from(r"\VarFileInfo\Translation"), &mut ptr, &mut len).as_bool() && len >= 4 {
            let pairs = std::slice::from_raw_parts(ptr as *const u16, len as usize / 2);
            for c in pairs.chunks(2) {
                langs.push(format!("{:04x}{:04x}", c[0], c[1]));
            }
        }
        langs.extend(["040904b0".to_string(), "040904e4".to_string()]);
        for field in ["FileDescription", "ProductName"] {
            for l in &langs {
                let q = HSTRING::from(format!(r"\StringFileInfo\{l}\{field}"));
                if VerQueryValueW(data.as_ptr() as *const _, &q, &mut ptr, &mut len).as_bool() && len > 1 {
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr as *const u16, len as usize));
                    let s = s.trim_end_matches('\0').trim().to_string();
                    // some exes describe themselves by file name or a long sentence: skip those
                    if !s.is_empty() && s.len() <= 40 && !s.to_lowercase().ends_with(".exe") {
                        return Some(s);
                    }
                }
            }
        }
        None
    }
}

/// Windows' plain "application" icon, for apps whose exe isn't known yet.
fn generic_icon() -> Option<Vec<u8>> {
    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    icon_rgba(&format!(r"{sys}\System32\shell32.dll"), 2)
}

fn icon_rgba(path: &str, index: i32) -> Option<Vec<u8>> {
    unsafe {
        let mut large = HICON::default();
        let p = HSTRING::from(path);
        // ask for SIZE px (low word: large icon size)
        if SHDefExtractIconW(PCWSTR(p.as_ptr()), index, 0, Some(&mut large), None, SIZE as u32).is_err() || large.is_invalid() {
            return None;
        }
        let px = hicon_pixels(large);
        let _ = DestroyIcon(large);
        let mut px = px?;
        round_corners(&mut px, SIZE, SIZE as f32 * 0.22);
        Some(px)
    }
}

/// RGBA pixels of an icon, scaled to SIZE.
unsafe fn hicon_pixels(icon: HICON) -> Option<Vec<u8>> {
    unsafe {
        let mut ii = ICONINFO::default();
        GetIconInfo(icon, &mut ii).ok()?;
        let dc = CreateCompatibleDC(None);
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIZE as i32,
                biHeight: -(SIZE as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // draw the icon onto a 32-bit DIB: handles any source size and format
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        let mut out = None;
        if let Some(dib) = dib {
            let old = SelectObject(dc, dib.into());
            if windows::Win32::UI::WindowsAndMessaging::DrawIconEx(dc, 0, 0, icon, SIZE as i32, SIZE as i32, 0, None, windows::Win32::UI::WindowsAndMessaging::DI_NORMAL).is_ok() {
                let _ = GdiFlush();
                let src = std::slice::from_raw_parts(bits as *const u8, SIZE * SIZE * 4);
                let has_alpha = src.chunks(4).any(|p| p[3] != 0);
                let mut px = vec![0u8; SIZE * SIZE * 4];
                // icons without an alpha channel: everything drawn is opaque
                let mask = if has_alpha { None } else { mask_bits(dc, &mut bmi, ii.hbmMask) };
                for (i, p) in src.chunks(4).enumerate() {
                    let a = if has_alpha {
                        p[3]
                    } else {
                        match &mask {
                            Some(m) if m[i * 4] != 0 => 0,
                            _ => 255,
                        }
                    };
                    // premultiplied BGRA -> straight RGBA
                    let un = |c: u8| if a == 0 { 0 } else { ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
                    let (b, g, r) = if has_alpha { (un(p[0]), un(p[1]), un(p[2])) } else { (p[0], p[1], p[2]) };
                    px[i * 4..i * 4 + 4].copy_from_slice(&[r, g, b, a]);
                }
                out = Some(px);
            }
            SelectObject(dc, old);
            let _ = DeleteObject(dib.into());
        }
        let _ = DeleteDC(dc);
        if !ii.hbmColor.is_invalid() {
            let _ = DeleteObject(ii.hbmColor.into());
        }
        if !ii.hbmMask.is_invalid() {
            let _ = DeleteObject(ii.hbmMask.into());
        }
        out
    }
}

/// The icon's AND mask, stretched to SIZE (white = transparent).
unsafe fn mask_bits(dc: HDC, bmi: &mut BITMAPINFO, mask: HBITMAP) -> Option<Vec<u8>> {
    unsafe {
        if mask.is_invalid() {
            return None;
        }
        let mut bm = BITMAP::default();
        GetObjectW(mask.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _));
        if bm.bmWidth <= 0 {
            return None;
        }
        // monochrome icons stack the AND and XOR masks; take the top half
        let h = if bm.bmHeight == bm.bmWidth * 2 { bm.bmWidth } else { bm.bmHeight };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(Some(dc), bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let src_dc = CreateCompatibleDC(Some(dc));
        let old_src = SelectObject(src_dc, mask.into());
        let old = SelectObject(dc, dib.into());
        let _ = StretchBlt(dc, 0, 0, SIZE as i32, SIZE as i32, Some(src_dc), 0, 0, bm.bmWidth, h, SRCCOPY);
        let _ = GdiFlush();
        let v = std::slice::from_raw_parts(bits as *const u8, SIZE * SIZE * 4).to_vec();
        SelectObject(dc, old);
        SelectObject(src_dc, old_src);
        let _ = DeleteDC(src_dc);
        let _ = DeleteObject(dib.into());
        Some(v)
    }
}

/// Cuts the square's corners to a rounded rectangle, with smooth (anti-aliased) edges.
fn round_corners(px: &mut [u8], size: usize, r: f32) {
    for y in 0..size {
        for x in 0..size {
            // distance outside the rounded rectangle, sampled at the pixel centre
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let cx = fx.clamp(r, size as f32 - r);
            let cy = fy.clamp(r, size as f32 - r);
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() - r;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover < 1.0 {
                let a = &mut px[(y * size + x) * 4 + 3];
                *a = (*a as f32 * cover).round() as u8;
            }
        }
    }
}

/// A minimal PNG encoder: RGBA, uncompressed (stored) zlib blocks. Icons are 16 KB raw.
fn encode_png(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    }
    let mut raw = Vec::with_capacity((w * h * 4 + h) as usize);
    for row in rgba.chunks(w as usize * 4) {
        raw.push(0); // no filter
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, b) in blocks.iter().enumerate() {
        z.push(if i + 1 == blocks.len() { 1 } else { 0 });
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}
