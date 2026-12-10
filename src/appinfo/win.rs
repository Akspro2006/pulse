//! Windows side of appinfo.rs: the name from the exe's version information
//! (FileDescription, then ProductName), the icon from the exe at 64 px with rounded corners.

use super::{SIZE, round_corners};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::UI::Shell::SHDefExtractIconW;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

/// Display name and RGBA icon (SIZE x SIZE) of the exe at `path`, when known.
pub fn lookup(_exe: &str, path: Option<&str>) -> (Option<String>, Option<Vec<u8>>) {
    (path.and_then(version_name), path.and_then(|p| icon_rgba(p, 0)).or_else(generic_icon))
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

