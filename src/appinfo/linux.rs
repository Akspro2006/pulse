//! Linux side of appinfo.rs: an app's name and icon come from its .desktop entry
//! (~/.local/share/applications, then each of $XDG_DATA_DIRS, Flatpak's exports included),
//! and the icon file from the icon theme (the desktop's own theme, then hicolor, then
//! /usr/share/pixmaps), PNG or SVG.

use super::SIZE;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct Entry {
    /// file name without ".desktop", lower case (e.g. "org.mozilla.firefox")
    id: String,
    name: String,
    icon: String,
    /// the program Exec / TryExec runs, as written (a name or a full path)
    exec: Vec<String>,
    wm_class: String,
}

/// Display name and RGBA icon (SIZE x SIZE) of a program, by its file name (`exe`, any case,
/// ".exe" ignored) or its full path.
pub fn lookup(exe: &str, path: Option<&str>) -> (Option<String>, Option<Vec<u8>>) {
    let key = exe.to_ascii_lowercase();
    let key = key.strip_suffix(".exe").unwrap_or(&key).to_string();
    let Some(e) = find(&key, path) else { return (None, generic_icon()) };
    let icon = (!e.icon.is_empty()).then(|| load_icon(&e.icon)).flatten().or_else(generic_icon);
    (Some(e.name.clone()).filter(|n| !n.is_empty()), icon)
}

fn find<'a>(key: &str, path: Option<&str>) -> Option<&'a Entry> {
    let entries = entries();
    let base = |p: &str| p.rsplit('/').next().unwrap_or(p).to_ascii_lowercase();
    // the exact program first, then by name, then by window class or file name
    path.and_then(|p| entries.iter().find(|e| e.exec.iter().any(|x| x == p)))
        .or_else(|| entries.iter().find(|e| e.exec.iter().any(|x| base(x) == key)))
        .or_else(|| entries.iter().find(|e| e.wm_class == key))
        .or_else(|| entries.iter().find(|e| e.id == key || e.id.ends_with(&format!(".{key}"))))
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// $XDG_DATA_HOME, then $XDG_DATA_DIRS (with their defaults), then Flatpak's exports.
fn data_dirs() -> Vec<PathBuf> {
    let mut v = vec![std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(".local/share"))];
    let dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    v.extend(dirs.split(':').filter(|d| d.starts_with('/')).map(PathBuf::from));
    v.push(home().join(".local/share/flatpak/exports/share"));
    v.push("/var/lib/flatpak/exports/share".into());
    v.push("/var/lib/snapd/desktop".into());
    let mut seen = Vec::new();
    v.retain(|d| {
        let new = !seen.contains(d);
        seen.push(d.clone());
        new
    });
    v
}

/// Every application entry on the system, read once. An entry in an earlier folder hides
/// one with the same name in a later folder, as the menus do.
fn entries() -> &'static [Entry] {
    static E: OnceLock<Vec<Entry>> = OnceLock::new();
    E.get_or_init(|| {
        let mut out: Vec<Entry> = Vec::new();
        for d in data_dirs() {
            let mut files = Vec::new();
            collect(&d.join("applications"), &mut files, 0);
            for f in files {
                let Some(id) = f.file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()) else { continue };
                if out.iter().any(|e| e.id == id) {
                    continue;
                }
                if let Some(e) = parse(&f, id) {
                    out.push(e);
                }
            }
        }
        out
    })
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() && depth < 2 {
            collect(&p, out, depth + 1);
        } else if p.extension().is_some_and(|x| x == "desktop") {
            out.push(p);
        }
    }
}

/// The [Desktop Entry] group of an application entry; None for links, hidden entries and
/// entries without a program.
fn parse(file: &Path, id: String) -> Option<Entry> {
    let text = std::fs::read_to_string(file).ok()?;
    let mut in_main = false;
    let (mut name, mut icon, mut exec, mut try_exec, mut wm_class, mut kind) = (String::new(), String::new(), String::new(), String::new(), String::new(), String::new());
    let mut hidden = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim().to_string();
        match k.trim() {
            "Name" => name = v,
            "Icon" => icon = v,
            "Exec" => exec = v,
            "TryExec" => try_exec = v,
            "StartupWMClass" => wm_class = v.to_ascii_lowercase(),
            "Type" => kind = v,
            "Hidden" => hidden = v == "true",
            _ => {}
        }
    }
    if hidden || kind != "Application" || (exec.is_empty() && try_exec.is_empty()) {
        return None;
    }
    let mut progs = Vec::new();
    if let Some(p) = program(&exec) {
        progs.push(p);
    }
    if !try_exec.is_empty() {
        progs.push(try_exec);
    }
    Some(Entry { id, name, icon, exec: progs, wm_class })
}

/// The program an Exec line runs: its first word, past "env VAR=value" and quotes.
/// "flatpak run org.app.Id" and the like name the launcher, which the id match covers.
fn program(exec: &str) -> Option<String> {
    let mut words = exec.split_whitespace().map(|w| w.trim_matches('"'));
    let mut w = words.next()?;
    if w == "env" || w.ends_with("/env") {
        w = words.find(|w| !w.contains('=') && !w.starts_with('-'))?;
    }
    Some(w.to_string())
}

// ---------------------------------------------------------------------- icons
fn icon_theme() -> Option<String> {
    let o = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "icon-theme"]).output().ok()?;
    let t = String::from_utf8_lossy(&o.stdout).trim().trim_matches('\'').to_string();
    (o.status.success() && !t.is_empty()).then_some(t)
}

fn icon_bases() -> &'static [PathBuf] {
    static B: OnceLock<Vec<PathBuf>> = OnceLock::new();
    B.get_or_init(|| {
        let mut v = vec![home().join(".icons")];
        v.extend(data_dirs().into_iter().map(|d| d.join("icons")));
        v
    })
}

fn themes() -> &'static [String] {
    static T: OnceLock<Vec<String>> = OnceLock::new();
    T.get_or_init(|| {
        let mut v: Vec<String> = icon_theme().into_iter().collect();
        for t in ["hicolor", "Adwaita", "breeze"] {
            if !v.iter().any(|x| x == t) {
                v.push(t.into());
            }
        }
        v
    })
}

/// The PNG or SVG file for an icon name, nearest to SIZE px (a bigger one first: it scales down cleanly).
fn icon_file(name: &str) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Path::new(name).is_file().then(|| PathBuf::from(name));
    }
    const SIZES: [&str; 11] = ["64x64", "64", "96x96", "128x128", "72x72", "256x256", "scalable", "48x48", "48", "512x512", "32x32"];
    let files = [format!("{name}.png"), format!("{name}.svg")];
    for theme in themes() {
        for base in icon_bases() {
            let t = base.join(theme);
            if !t.is_dir() {
                continue;
            }
            for size in SIZES {
                for cat in ["apps", "legacy", "mimetypes"] {
                    // themes lay folders out as size/category or category/size
                    for dir in [t.join(size).join(cat), t.join(cat).join(size), t.join(format!("{size}@2")).join(cat)] {
                        if let Some(p) = files.iter().map(|f| dir.join(f)).find(|p| p.is_file()) {
                            return Some(p);
                        }
                    }
                }
            }
        }
    }
    data_dirs().iter().flat_map(|d| files.iter().map(move |f| d.join("pixmaps").join(f))).find(|p| p.is_file())
}

fn load_icon(name: &str) -> Option<Vec<u8>> {
    let path = icon_file(name)?;
    let img = slint::Image::load_from_path(&path).ok()?;
    let buf = img.to_rgba8()?;
    Some(scale(buf.as_bytes(), buf.width() as usize, buf.height() as usize))
}

/// The plain "program" icon, for apps without one of their own.
fn generic_icon() -> Option<Vec<u8>> {
    static G: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    G.get_or_init(|| load_icon("application-x-executable")).clone()
}

/// Scales RGBA to SIZE x SIZE, centred, keeping the aspect ratio: each output pixel averages
/// the source pixels it covers (alpha-weighted, so edges don't darken).
fn scale(src: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; SIZE * SIZE * 4];
    if w == 0 || h == 0 {
        return out;
    }
    let f = SIZE as f32 / w.max(h) as f32;
    let (ow, oh) = (((w as f32 * f).round() as usize).clamp(1, SIZE), ((h as f32 * f).round() as usize).clamp(1, SIZE));
    let (ox, oy) = ((SIZE - ow) / 2, (SIZE - oh) / 2);
    for y in 0..oh {
        let (y0, y1) = (y * h / oh, ((y + 1) * h / oh).max(y * h / oh + 1).min(h));
        for x in 0..ow {
            let (x0, x1) = (x * w / ow, ((x + 1) * w / ow).max(x * w / ow + 1).min(w));
            let mut acc = [0f32; 4];
            let mut n = 0f32;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let p = &src[(sy * w + sx) * 4..(sy * w + sx) * 4 + 4];
                    let a = p[3] as f32;
                    acc[0] += p[0] as f32 * a;
                    acc[1] += p[1] as f32 * a;
                    acc[2] += p[2] as f32 * a;
                    acc[3] += a;
                    n += 1.0;
                }
            }
            let o = ((y + oy) * SIZE + x + ox) * 4;
            if acc[3] > 0.0 {
                for c in 0..3 {
                    out[o + c] = (acc[c] / acc[3]).round().clamp(0.0, 255.0) as u8;
                }
                out[o + 3] = (acc[3] / n).round() as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_icons_are_drawn() {
        let file = std::env::temp_dir().join(format!("pulse-icon-{}.svg", std::process::id()));
        std::fs::write(&file, r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#00ff00"/></svg>"##).unwrap();
        let px = load_icon(file.to_str().unwrap());
        let _ = std::fs::remove_file(&file);
        let px = px.expect("an icon");
        let mid = (SIZE / 2 * SIZE + SIZE / 2) * 4;
        assert_eq!(px[mid..mid + 4], [0, 255, 0, 255]);
    }
}
