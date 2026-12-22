//! Linux desktops: which app is in front, which windows are open, closing one, and placing
//! Pulse's own windows. Every desktop tells programs this in its own way:
//!   - X11 (and games on Wayland, which nearly all run through XWayland): desktop/x11.rs
//!   - KDE Plasma on Wayland: a small KWin script reports to Pulse over D-Bus (desktop/kwin.rs)
//!   - GNOME on Wayland: Pulse's shell extension answers over D-Bus (packaging/linux/gnome)
//!   - Hyprland and Sway: their own sockets
//! Only the process, the window's class and an id are used; window titles are never read.

pub mod kwin;
pub mod x11;

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Desktop {
    X11,
    Kde,
    Gnome,
    Hyprland,
    Sway,
    /// another Wayland desktop: only XWayland windows can be seen
    Wayland,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Win {
    pub pid: u32,
    /// window class / app id, lower case
    pub class: String,
    /// what close() needs: the desktop's own id for the window
    pub id: String,
    /// the window's X11 id, when it has one (0: a Wayland window)
    pub x11: u32,
}

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

pub fn desktop() -> Desktop {
    static D: OnceLock<Desktop> = OnceLock::new();
    *D.get_or_init(|| {
        let names = env("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
        let d = if env("WAYLAND_DISPLAY").is_none() && env("XDG_SESSION_TYPE").as_deref() != Some("wayland") {
            Desktop::X11
        } else if env("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            Desktop::Hyprland
        } else if env("SWAYSOCK").is_some() {
            Desktop::Sway
        } else if names.contains("kde") {
            Desktop::Kde
        } else if names.contains("gnome") {
            Desktop::Gnome
        } else {
            Desktop::Wayland
        };
        crate::log(&format!("desktop: {d:?} ({names})"));
        d
    })
}

pub fn start() {
    match desktop() {
        Desktop::Kde => kwin::start(),
        Desktop::Gnome => {
            std::thread::spawn(gnome_enable);
        }
        _ => {}
    }
}

/// The window in front. Kept for a moment: several parts of Pulse ask on every reading.
pub fn active() -> Option<Win> {
    static LAST: Mutex<Option<(Instant, Option<Win>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some((at, w)) = last.as_ref() {
        if at.elapsed() < Duration::from_millis(300) {
            return w.clone();
        }
    }
    let w = match desktop() {
        Desktop::X11 | Desktop::Wayland => x11::active(),
        Desktop::Kde => kwin::active().or_else(x11::active),
        Desktop::Gnome => gnome_active().or_else(x11::active),
        Desktop::Hyprland => hypr("j/activewindow").and_then(|v| hypr_win(&v)),
        Desktop::Sway => sway_windows().into_iter().find(|(_, focused)| *focused).map(|(w, _)| w),
    };
    *last = Some((Instant::now(), w.clone()));
    w
}

/// Every app window.
pub fn windows() -> Vec<Win> {
    match desktop() {
        Desktop::X11 | Desktop::Wayland => x11::windows(),
        Desktop::Kde => kwin::windows().unwrap_or_else(x11::windows),
        Desktop::Gnome => gnome_windows().unwrap_or_else(x11::windows),
        Desktop::Hyprland => hypr("j/clients").and_then(|v| v.as_array().map(|a| a.iter().filter_map(hypr_win).collect())).unwrap_or_default(),
        Desktop::Sway => sway_windows().into_iter().map(|(w, _)| w).collect(),
    }
}

/// Asks a window to close, as its close button would, so it can still ask to save.
pub fn close(w: &Win) {
    if w.id.is_empty() {
        x11::close(w.x11);
        return;
    }
    match desktop() {
        Desktop::Kde => kwin::close(&w.id),
        Desktop::Gnome => {
            let _ = gnome_call("Close", &w.id);
        }
        Desktop::Hyprland => {
            let _ = hypr_raw(&format!("dispatch closewindow address:{}", w.id));
        }
        Desktop::Sway => {
            let _ = sway(0, &format!("[con_id={}] kill", w.id));
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------- processes
/// The program behind a window, as Pulse names apps: its file name in lower case. Windows
/// games (Wine, Proton) go by their own .exe, not Wine's; scripts by their window's class.
/// Second: the program's full path, for its name and icon.
pub fn program(w: &Win) -> Option<(String, String)> {
    let dir = PathBuf::from("/proc").join(w.pid.to_string());
    let args = std::fs::read(dir.join("cmdline")).unwrap_or_default();
    let args: Vec<String> = args.split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
    let exe = std::fs::read_link(dir.join("exe")).ok().map(|p| p.to_string_lossy().trim_end_matches(" (deleted)").to_string());
    name_of(exe.as_deref(), &args, &w.class)
}

fn name_of(exe: Option<&str>, args: &[String], class: &str) -> Option<(String, String)> {
    let base = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or(p).to_lowercase();
    // letters the phone app and game profiles accept
    let clean = |s: &str| -> String { s.chars().filter(|c| c.is_ascii_alphanumeric() || "._- +".contains(*c)).take(70).collect::<String>().trim().to_string() };
    let path = exe.map(str::to_string).or_else(|| args.first().cloned()).unwrap_or_default();
    let prog = base(&path);
    if prog.starts_with("wine") || prog.contains("preloader") || args.first().is_some_and(|a| a.to_lowercase().ends_with(".exe")) {
        if let Some(game) = args.iter().find(|a| a.to_lowercase().ends_with(".exe")) {
            return Some((clean(&base(game)), game.clone()));
        }
    }
    let generic = ["python", "gjs", "java", "electron", "node", "perl", "ruby", "bash", "sh", "bwrap", "mono", "dotnet", "qemu"];
    let is_generic = generic.iter().any(|g| prog == *g || prog.strip_prefix(g).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit() || c == '-')));
    if (prog.is_empty() || is_generic) && !class.is_empty() {
        return Some((clean(&class.to_lowercase()), path));
    }
    let name = clean(&prog);
    (!name.is_empty()).then_some((name, path))
}

// ---------------------------------------------------------------------- Hyprland
fn hypr_raw(cmd: &str) -> Option<String> {
    let sig = env("HYPRLAND_INSTANCE_SIGNATURE")?;
    let run = env("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_default().join("hypr").join(&sig).join(".socket.sock");
    let mut s = UnixStream::connect(run).or_else(|_| UnixStream::connect(PathBuf::from("/tmp/hypr").join(&sig).join(".socket.sock"))).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
    s.write_all(cmd.as_bytes()).ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).ok()?;
    Some(out)
}

fn hypr(cmd: &str) -> Option<serde_json::Value> {
    serde_json::from_str(&hypr_raw(cmd)?).ok()
}

fn hypr_win(v: &serde_json::Value) -> Option<Win> {
    let pid = v.get("pid")?.as_i64().filter(|p| *p > 0)? as u32;
    let class = v.get("class").and_then(|c| c.as_str()).unwrap_or("").to_lowercase();
    let id = v.get("address").and_then(|c| c.as_str()).unwrap_or("").to_string();
    let xwayland = v.get("xwayland").and_then(|x| x.as_bool()).unwrap_or(false);
    // Hyprland doesn't say which X window it is; the X side knows its own active one
    let x11 = if xwayland { x11::active().filter(|w| w.pid == pid || w.class == class).map(|w| w.x11).unwrap_or(0) } else { 0 };
    Some(Win { pid, class, id, x11 })
}

// ---------------------------------------------------------------------- Sway
/// One i3-ipc request (0: run a command, 4: the window tree).
fn sway(kind: u32, body: &str) -> Option<serde_json::Value> {
    let mut s = UnixStream::connect(env("SWAYSOCK")?).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
    let mut m = b"i3-ipc".to_vec();
    m.extend_from_slice(&(body.len() as u32).to_ne_bytes());
    m.extend_from_slice(&kind.to_ne_bytes());
    m.extend_from_slice(body.as_bytes());
    s.write_all(&m).ok()?;
    let mut head = [0u8; 14];
    s.read_exact(&mut head).ok()?;
    let len = u32::from_ne_bytes(head[6..10].try_into().ok()?) as usize;
    let mut b = vec![0u8; len.min(16 << 20)];
    s.read_exact(&mut b).ok()?;
    serde_json::from_slice(&b).ok()
}

fn sway_windows() -> Vec<(Win, bool)> {
    fn walk(n: &serde_json::Value, out: &mut Vec<(Win, bool)>) {
        if let Some(pid) = n.get("pid").and_then(|p| p.as_u64()).filter(|p| *p > 0) {
            let class = n.get("app_id").and_then(|a| a.as_str()).or_else(|| n.pointer("/window_properties/class").and_then(|c| c.as_str())).unwrap_or("");
            out.push((
                Win {
                    pid: pid as u32,
                    class: class.to_lowercase(),
                    id: n.get("id").and_then(|i| i.as_i64()).map(|i| i.to_string()).unwrap_or_default(),
                    x11: n.get("window").and_then(|w| w.as_u64()).unwrap_or(0) as u32,
                },
                n.get("focused").and_then(|f| f.as_bool()).unwrap_or(false),
            ));
        }
        for k in ["nodes", "floating_nodes"] {
            n.get(k).and_then(|a| a.as_array()).into_iter().flatten().for_each(|c| walk(c, out));
        }
    }
    let mut out = Vec::new();
    if let Some(t) = sway(4, "") {
        walk(&t, &mut out);
    }
    out
}

// ---------------------------------------------------------------------- GNOME on Wayland
const GNOME_EXT: &str = "pulse-acer@akspro2006.github.io";

pub fn session_bus() -> Option<zbus::blocking::Connection> {
    static C: Mutex<Option<zbus::blocking::Connection>> = Mutex::new(None);
    let mut c = C.lock().unwrap();
    if c.is_none() {
        *c = zbus::blocking::connection::Builder::session().ok()?.method_timeout(Duration::from_secs(3)).build().ok();
    }
    c.clone()
}

/// Switches Pulse's shell extension on, unless the person switched it off themselves. GNOME
/// only sees a newly installed one after the next sign-in.
fn gnome_enable() {
    let run = |args: &[&str]| std::process::Command::new(args[0]).args(&args[1..]).output().ok().map(|o| (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned()));
    let off = run(&["gsettings", "get", "org.gnome.shell", "disabled-extensions"]).is_some_and(|(_, s)| s.contains(GNOME_EXT));
    let known = run(&["gnome-extensions", "info", GNOME_EXT]).is_some_and(|(ok, _)| ok);
    if known && !off {
        run(&["gnome-extensions", "enable", GNOME_EXT]);
    }
    crate::log(&format!("GNOME extension: installed {known}, switched off by you {off}"));
}

fn gnome_call(method: &str, arg: &str) -> Option<String> {
    // while the extension isn't there, don't ask on every reading
    static MISSING: Mutex<Option<Instant>> = Mutex::new(None);
    if MISSING.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
        return None;
    }
    let bus = session_bus()?;
    let r = bus.call_method(Some("org.gnome.Shell"), "/org/pulse_acer/Windows", Some("org.pulse_acer.Windows"), method, &(arg,));
    match r.and_then(|m| m.body().deserialize::<String>()) {
        Ok(s) => Some(s),
        Err(_) => {
            *MISSING.lock().unwrap() = Some(Instant::now());
            None
        }
    }
}

/// The list the GNOME extension and the KWin script send: [{pid, cls, id, x11, on}], "on" for
/// the window in front.
fn parse_list(s: &str) -> Option<Vec<(Win, bool)>> {
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let num = |w: &serde_json::Value, k: &str| w.get(k).and_then(|p| p.as_f64()).unwrap_or(0.0).max(0.0) as u32;
    let text = |w: &serde_json::Value, k: &str| w.get(k).and_then(|c| c.as_str()).unwrap_or("").to_string();
    Some(
        v.as_array()?
            .iter()
            .map(|w| (Win { pid: num(w, "pid"), class: text(w, "cls").to_lowercase(), id: text(w, "id"), x11: num(w, "x11") }, w.get("on").and_then(|o| o.as_bool()).unwrap_or(false)))
            .filter(|(w, _)| w.pid > 0)
            .collect(),
    )
}

fn gnome_active() -> Option<Win> {
    parse_list(&gnome_call("List", "")?)?.into_iter().find(|(_, on)| *on).map(|(w, _)| w)
}

fn gnome_windows() -> Option<Vec<Win>> {
    Some(parse_list(&gnome_call("List", "")?)?.into_iter().map(|(w, _)| w).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_names() {
        let n = |exe: &str, args: &[&str], class: &str| name_of(Some(exe).filter(|e| !e.is_empty()), &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(), class).unwrap().0;
        assert_eq!(n("/usr/lib/firefox/firefox", &["firefox"], "firefox"), "firefox");
        // Proton: the game, not Wine
        assert_eq!(n("/home/a/.steam/Proton 9.0/files/bin/wine64-preloader", &["Z:\\games\\Elden Ring\\Game\\eldenring.exe", "-x"], "steam_app_1245620"), "eldenring.exe");
        assert_eq!(n("/usr/bin/wine64", &["wine64", "C:\\Game.EXE"], ""), "game.exe");
        // scripts go by their window
        assert_eq!(n("/usr/bin/python3.12", &["python3", "/usr/bin/lutris"], "Lutris"), "lutris");
        assert_eq!(n("/usr/bin/gjs-console", &["gjs"], "org.gnome.Maps"), "org.gnome.maps");
        assert_eq!(n("/usr/bin/shotwell", &["shotwell"], ""), "shotwell");
    }

    #[test]
    fn window_lists() {
        let l = parse_list(r#"[{"pid":12,"cls":"Steam","id":"{a}","x11":77,"on":false},{"pid":0},{"pid":9.0,"cls":"kate","id":"{b}","on":true}]"#).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].0, Win { pid: 12, class: "steam".into(), id: "{a}".into(), x11: 77 });
        assert!(l[1].1 && l[1].0.pid == 9);
    }
}
