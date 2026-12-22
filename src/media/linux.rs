//! Linux: what's playing, through MPRIS, the D-Bus interface players and browsers offer for
//! media keys. Volume goes through the sound server (audio/linux.rs).

use super::{Ask, NOW, Now, palette_of};
use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedValue;

const PREFIX: &str = "org.mpris.MediaPlayer2.";

fn player<'a>(bus: &Connection, name: &str) -> Option<Proxy<'a>> {
    zbus::blocking::proxy::Builder::new(bus)
        .destination(name.to_string())
        .ok()?
        .path("/org/mpris/MediaPlayer2")
        .ok()?
        .interface("org.mpris.MediaPlayer2.Player")
        .ok()?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .ok()
}

/// The player to show: one that is playing, else the one shown last, else any that is paused.
fn current<'a>(bus: &Connection, last: &str) -> Option<(String, Proxy<'a>, String)> {
    let names: Vec<String> = bus.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "ListNames", &()).ok()?.body().deserialize().ok()?;
    let mut best: Option<(u8, String, Proxy<'a>, String)> = None;
    for n in names.into_iter().filter(|n| n.starts_with(PREFIX) && !n.ends_with(".playerctld")) {
        let Some(p) = player(bus, &n) else { continue };
        let Ok(status) = p.get_property::<String>("PlaybackStatus") else { continue };
        let rank = match status.as_str() {
            "Playing" if n == last => 4,
            "Playing" => 3,
            "Paused" if n == last => 2,
            "Paused" => 1,
            _ => continue,
        };
        if best.as_ref().is_none_or(|(r, ..)| rank > *r) {
            best = Some((rank, n, p, status));
        }
    }
    best.map(|(_, n, p, s)| (n, p, s))
}

fn text(m: &HashMap<String, OwnedValue>, k: &str) -> String {
    let Some(v) = m.get(k) else { return String::new() };
    if let Ok(s) = v.downcast_ref::<String>() {
        return s;
    }
    // artists are a list
    v.try_clone().ok().and_then(|v| Vec::<String>::try_from(v).ok()).map(|l| l.join(", ")).unwrap_or_default()
}

/// The cover, as a file the player already saved or the address it names (as Spotify does).
fn cover(url: &str) -> Option<Vec<u8>> {
    if let Some(p) = url.strip_prefix("file://") {
        let path = unescape(p);
        return std::fs::metadata(&path).ok().filter(|m| m.is_file() && m.len() < 20 << 20).and_then(|_| std::fs::read(&path).ok());
    }
    if let Some((_, b64)) = url.strip_prefix("data:image/").and_then(|r| r.split_once(";base64,")) {
        return base64(b64);
    }
    if !url.starts_with("https://") {
        return None;
    }
    let o = std::process::Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--max-time", "6", "--max-filesize", "10000000", "--", url])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    o.status.success().then_some(o.stdout)
}

fn unescape(p: &str) -> std::path::PathBuf {
    use std::os::unix::ffi::OsStringExt;
    let b = p.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| p.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    std::ffi::OsString::from_vec(out).into()
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for c in s.bytes().filter(|c| *c != b'=' && !c.is_ascii_whitespace()) {
        let v = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|x| *x == c)?;
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Four strong colours from the cover, shrunk to 24x24 first as on Windows.
fn cover_palette(bytes: &[u8]) -> Option<[[u8; 3]; 4]> {
    let img = image::load_from_memory(bytes).ok()?;
    Some(palette_of(&img.thumbnail_exact(24, 24).to_rgba8()))
}

pub fn run(rx: Receiver<Ask>) {
    let mut bus: Option<Connection> = None;
    let mut last = String::new();
    let mut cover_key = String::new();
    loop {
        // answer requests at once; otherwise look again every second
        let req = rx.recv_timeout(Duration::from_millis(1000));
        if matches!(req, Err(std::sync::mpsc::RecvTimeoutError::Disconnected)) {
            return;
        }
        if bus.is_none() {
            bus = zbus::blocking::connection::Builder::session().ok().and_then(|b| b.method_timeout(Duration::from_secs(2)).build().ok());
        }
        let found = bus.as_ref().and_then(|b| current(b, &last));
        if let Ok(r) = req {
            let go = |m: &str| {
                if let Some((_, p, _)) = &found {
                    let _ = p.call_method(m, &());
                }
            };
            match r {
                Ask::PlayPause => go("PlayPause"),
                Ask::Next => go("Next"),
                Ask::Previous => go("Previous"),
                Ask::Volume(v) => crate::audio::ask_volume(Some(v), None),
                Ask::Mute(m) => crate::audio::ask_volume(None, Some(m)),
            }
        }
        let mut n = Now::default();
        if let Some((v, m)) = crate::audio::speaker() {
            (n.volume, n.muted) = (v, m);
        }
        let old = NOW.get().unwrap().lock().unwrap().palette;
        n.palette = old;
        if let Some((name, p, status)) = found {
            last = name;
            n.has = true;
            n.playing = status == "Playing";
            if let Ok(m) = p.get_property::<HashMap<String, OwnedValue>>("Metadata") {
                n.title = text(&m, "xesam:title");
                n.artist = text(&m, "xesam:artist");
                let art = text(&m, "mpris:artUrl");
                let k = format!("{}\u{1}{}\u{1}{art}", n.title, n.artist);
                if k != cover_key {
                    cover_key = k;
                    n.palette = cover(&art).and_then(|b| cover_palette(&b)).or(old);
                }
            }
        }
        *NOW.get().unwrap().lock().unwrap() = n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_addresses() {
        assert_eq!(unescape("/tmp/a%20b%C3%A9.png"), std::path::PathBuf::from("/tmp/a bé.png"));
        assert_eq!(unescape("/tmp/100%"), std::path::PathBuf::from("/tmp/100%"));
        assert_eq!(base64("aGVsbG8=").unwrap(), b"hello");
        assert!(cover("http://example.com/a.png").is_none());
    }

    #[test]
    fn colours_from_a_cover() {
        let mut img = image::RgbaImage::new(64, 64);
        for (x, _, p) in img.enumerate_pixels_mut() {
            *p = image::Rgba(if x < 40 { [220, 20, 20, 255] } else { [20, 40, 220, 255] });
        }
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let p = cover_palette(png.get_ref()).unwrap();
        assert!(p[0][0] > 200 && p[0][2] < 60, "{p:?}");
        assert!(p[1][2] > 200 && p[1][0] < 60, "{p:?}");
    }
}
