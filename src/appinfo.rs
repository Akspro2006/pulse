//! Apps' display names and icons, for game profiles ("VALORANT" with its icon instead of
//! "valorant.exe").
//! Windows (appinfo/win.rs): read from the exe file itself.
//! Linux (appinfo/linux.rs): from the app's .desktop entry and the icon theme.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as platform;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;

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
    let (name, icon) = platform::lookup(exe, path.as_deref());
    let info = AppInfo { name: name.unwrap_or_else(|| crate::insights::pretty(exe)), icon };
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

/// Cuts the square's corners to a rounded rectangle, with smooth (anti-aliased) edges.
#[cfg_attr(not(windows), allow(dead_code))]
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
