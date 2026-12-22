//! Linux integration (the Linux side of sys.rs).
//!
//! Start-up is an XDG autostart entry (~/.config/autostart/pulse-acer.desktop), or the systemd
//! user unit from packaging/linux when that is installed. Sticky Keys and sound settings are
//! the desktop's own; the power slider is power-profiles-daemon's (what GNOME and KDE show).
//! There is no Acer app to switch off here.

use crate::hw::Profile;
use std::path::PathBuf;
use std::process::Command;

const UNIT: &str = "pulse-acer.service";

fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
}

fn autostart_file() -> PathBuf {
    config_dir().join("autostart").join("pulse-acer.desktop")
}

fn systemctl_user(args: &[&str]) -> Option<String> {
    let o = Command::new("systemctl").arg("--user").args(args).output().ok()?;
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// The systemd user unit is installed (packaging/linux/pulse-acer.service).
fn unit_installed() -> bool {
    systemctl_user(&["cat", UNIT]).is_some_and(|s| !s.is_empty())
}

fn unit_enabled() -> bool {
    systemctl_user(&["is-enabled", UNIT]).as_deref() == Some("enabled")
}

// ---------------------------------------------------------------- sticky keys
/// Where the desktop keeps "press Shift five times for Sticky Keys".
enum Sticky {
    /// GNOME, Cinnamon and MATE: (settings group, key)
    Gsettings(&'static str, &'static str),
    /// KDE Plasma: kaccessrc
    Kde(&'static str),
}

fn output(prog: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(prog).args(args).stderr(std::process::Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn sticky() -> Option<&'static Sticky> {
    static S: std::sync::OnceLock<Option<Sticky>> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        let d = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
        if d.contains("kde") {
            return ["kwriteconfig6", "kwriteconfig5"].into_iter().find(|p| output(p, &["--version"]).is_some()).map(Sticky::Kde);
        }
        let (group, key) = if d.contains("cinnamon") {
            ("org.cinnamon.desktop.a11y.keyboard", "enable")
        } else if d.contains("mate") {
            ("org.mate.accessibility-keyboard", "enable")
        } else if d.contains("gnome") || d.contains("unity") || d.contains("budgie") {
            ("org.gnome.desktop.a11y.keyboard", "enable")
        } else {
            return None;
        };
        output("gsettings", &["get", group, key]).map(|_| Sticky::Gsettings(group, key))
    })
    .as_ref()
}

/// This desktop has the setting.
pub fn sticky_supported() -> bool {
    sticky().is_some()
}

pub fn sticky_keys_enabled() -> bool {
    // the phone remote asks every second, and asking the desktop starts a program
    static LAST: std::sync::Mutex<Option<(std::time::Instant, bool)>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some((_, v)) = last.filter(|(at, _)| at.elapsed().as_secs() < 20) {
        return v;
    }
    let v = ask_sticky();
    *last = Some((std::time::Instant::now(), v));
    v
}

fn ask_sticky() -> bool {
    match sticky() {
        Some(Sticky::Gsettings(g, k)) => output("gsettings", &["get", g, k]).as_deref() == Some("true"),
        Some(Sticky::Kde(w)) => {
            output(&w.replace("write", "read"), &["--file", "kaccessrc", "--group", "Keyboard", "--key", "Gestures", "--default", "false"]).as_deref() == Some("true")
        }
        None => false,
    }
}

pub fn set_sticky_keys(on: bool) {
    let v = if on { "true" } else { "false" };
    match sticky() {
        Some(Sticky::Gsettings(g, k)) => {
            output("gsettings", &["set", g, k, v]);
        }
        Some(Sticky::Kde(w)) => {
            // --notify: KDE's accessibility service takes it up at once
            output(w, &["--notify", "--file", "kaccessrc", "--group", "Keyboard", "--key", "Gestures", "--type", "bool", v]);
        }
        None => {}
    }
}

// ---------------------------------------------------------------- start-up
/// "Start at sign-in": the autostart entry is there, or the systemd user unit is enabled.
pub fn autostart_enabled() -> bool {
    autostart_file().exists() || unit_enabled()
}

/// Writes (or removes) the autostart entry. With the systemd user unit installed, enables or
/// disables that instead, so Pulse never starts twice.
pub fn set_autostart(at_sign_in: bool) -> Result<(), String> {
    let file = autostart_file();
    if !at_sign_in {
        let _ = std::fs::remove_file(&file);
        if unit_enabled() {
            systemctl_user(&["disable", UNIT]);
        }
        return Ok(());
    }
    if unit_installed() {
        let _ = std::fs::remove_file(&file);
        systemctl_user(&["enable", UNIT]);
        return if unit_enabled() { Ok(()) } else { Err(format!("systemctl --user enable {UNIT} failed")) };
    }
    // an AppImage runs from a temporary mount: start the AppImage file itself
    let exe = match std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()) {
        Some(img) => img,
        None => std::env::current_exe().map_err(|e| e.to_string())?,
    };
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Pulse\nComment=Fans, power modes and keyboard lighting\nExec=\"{}\" --tray\nIcon=pulse-acer\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exe.display()
    );
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&file, entry).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- rights
pub fn is_elevated() -> bool {
    unsafe { libc::geteuid() == 0 }
}

// ---------------------------------------------------------------- the desktop's power slider
/// Mirrors the Acer mode into the power slider GNOME and KDE show (power-profiles-daemon, or
/// tuned in its place). It also tunes the processor's own energy preference.
pub fn set_windows_power_mode(p: Profile) {
    let want = match p {
        Profile::Quiet | Profile::Eco => "power-saver",
        Profile::Balanced => "balanced",
        Profile::Performance | Profile::Turbo => "performance",
    };
    let Ok(bus) = zbus::blocking::connection::Builder::system().and_then(|b| b.method_timeout(std::time::Duration::from_secs(2)).build()) else { return };
    for (name, path) in [("org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles"), ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles")] {
        let Ok(proxy) = zbus::blocking::Proxy::new(&bus, name, path, name) else { continue };
        let Ok(now) = proxy.get_property::<String>("ActiveProfile") else { continue };
        if now != want {
            if let Err(e) = proxy.set_property("ActiveProfile", want) {
                crate::log(&format!("desktop power slider: {e}"));
            }
        }
        return;
    }
}

// ---------------------------------------------------------------- app shortcuts
/// The desktop's sound settings (Windows opens the laptop's audio app here).
pub fn launch_app(_aumid: &str) {
    let d = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    let mut tries: Vec<&[&str]> = Vec::new();
    if d.contains("gnome") || d.contains("unity") {
        tries.push(&["gnome-control-center", "sound"]);
    }
    if d.contains("kde") {
        tries.extend([&["systemsettings", "kcm_pulseaudio"][..], &["systemsettings5", "kcm_pulseaudio"]]);
    }
    if d.contains("cinnamon") {
        tries.push(&["cinnamon-settings", "sound"]);
    }
    tries.extend([&["pavucontrol"][..], &["pavucontrol-qt"], &["pwvucontrol"], &["mate-volume-control"], &["gnome-control-center", "sound"]]);
    for t in tries {
        if let Ok(mut c) = Command::new(t[0]).args(&t[1..]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
            std::thread::spawn(move || c.wait());
            return;
        }
    }
    crate::log("no sound settings program found");
}

/// The desktop's "animations" setting (GNOME); on by default elsewhere.
pub fn animations_enabled() -> bool {
    Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() != "false")
        .unwrap_or(true)
}

/// How long a held key waits before it repeats: the kernel's 250 ms, with room for keyboards
/// that do it by themselves.
pub fn repeat_delay() -> std::time::Duration {
    std::time::Duration::from_millis(400)
}

pub fn cleanup_leftovers() {}

// ---------------------------------------------------------------- Acer's app (Windows only)
pub fn nitrosense_installed() -> bool {
    false
}

pub fn nitrosense_disabled() -> bool {
    false
}

pub fn disable_nitrosense() {}

pub fn restore_nitrosense() {}

// ---------------------------------------------------------------- the app in front
/// Process id of the window in front.
pub fn foreground_pid() -> u32 {
    crate::desktop::active().map(|w| w.pid).unwrap_or(0)
}

/// The app whose window is in front, e.g. "firefox", or "eldenring.exe" for a Windows game.
pub fn foreground_exe() -> Option<String> {
    let w = crate::desktop::active()?;
    let (name, path) = crate::desktop::program(&w)?;
    crate::appinfo::remember(&name, &path);
    Some(name)
}

// ---------------------------------------------------------------- idle time
/// Milliseconds since the last key press or mouse movement: from Pulse's key helper, else
/// GNOME, else the X server. None where nothing says.
pub fn idle_ms() -> Option<u32> {
    use crate::desktop::{Desktop, desktop, session_bus, x11};
    crate::keys::idle_ms().or_else(|| match desktop() {
        Desktop::Gnome => session_bus()?
            .call_method(Some("org.gnome.Mutter.IdleMonitor"), "/org/gnome/Mutter/IdleMonitor/Core", Some("org.gnome.Mutter.IdleMonitor"), "GetIdletime", &())
            .ok()?
            .body()
            .deserialize::<u64>()
            .ok()
            .map(|v| v.min(u32::MAX as u64) as u32),
        Desktop::X11 => x11::idle_ms(),
        _ => None,
    })
}

// ---------------------------------------------------------------- updates
// Pulse itself can't replace its program: a system timer runs pulse-acer-update as root
// (packaging/linux). The pulse-acer group may only switch that on and off and ask it to look now.
const UPDATE_DIR: &str = "/var/lib/pulse-acer";

/// Whether Pulse updates itself; None if this copy has no updater (AppImage, own build).
pub fn auto_update() -> Option<bool> {
    let installed = std::env::current_exe().is_ok_and(|p| p.starts_with("/usr/local/bin"));
    let there = installed && std::path::Path::new("/usr/local/lib/pulse-acer/pulse-acer-update").exists();
    there.then(|| !std::path::Path::new(UPDATE_DIR).join("no-auto-update").exists())
}

pub fn set_auto_update(on: bool) -> std::io::Result<()> {
    let dir = std::path::Path::new(UPDATE_DIR);
    let off = dir.join("no-auto-update");
    if !on {
        return std::fs::write(off, "");
    }
    match std::fs::remove_file(off) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    std::fs::write(dir.join("check-now"), "")
}
