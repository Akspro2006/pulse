//! Linux integration (the Linux side of sys.rs).
//!
//! Start-up is an XDG autostart entry (~/.config/autostart/pulse-acer.desktop), or the systemd
//! user unit from packaging/linux under window managers that start no such entries. Sticky Keys and sound settings are
//! the desktop's own; the power slider is power-profiles-daemon's (what GNOME and KDE show).
//! There is no Acer app to switch off here.

use crate::hw::Profile;
use std::path::PathBuf;
use std::process::Command;

const UNIT: &str = "pulse-acer.service";
/// Where packaging/linux/install.sh puts Pulse.
pub const INSTALLED: &str = "/usr/local/bin/pulse";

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
/// "Start at sign-in": the autostart entry is there and on, or the systemd user unit is enabled.
pub fn autostart_enabled() -> bool {
    std::fs::read_to_string(autostart_file()).is_ok_and(|e| entry_on(&e)) || unit_enabled()
}

/// Desktops switch an autostart entry off by marking it, not by removing it.
fn entry_on(entry: &str) -> bool {
    !entry.lines().map(|l| l.replace(' ', "").to_lowercase()).any(|l| l == "hidden=true" || l == "x-gnome-autostart-enabled=false")
}

/// Desktops that start what is in ~/.config/autostart. Bare window managers don't.
fn desktop_autostarts(current: &str) -> bool {
    const KNOWN: [&str; 16] = [
        "GNOME", "KDE", "XFCE", "X-CINNAMON", "CINNAMON", "MATE", "LXQT", "LXDE", "BUDGIE", "PANTHEON", "UNITY", "DEEPIN", "DDE", "ENLIGHTENMENT", "COSMIC", "UKUI",
    ];
    current.split([':', ';']).any(|d| KNOWN.iter().any(|k| d.trim().eq_ignore_ascii_case(k)))
}

/// systemd only starts the unit on desktops that tell it when they are up: GNOME, KDE and few
/// others. On the rest (Xfce, MATE, most window managers) an enabled unit does nothing.
fn unit_would_start() -> bool {
    unit_installed() && systemctl_user(&["is-active", "graphical-session.target"]).as_deref() == Some("active")
}

/// Writes or removes the autostart entry, which every full desktop starts. Under a bare window
/// manager the systemd user unit does it where it can. Never both, so Pulse never starts twice.
pub fn set_autostart(at_sign_in: bool) -> Result<(), String> {
    let file = autostart_file();
    if !at_sign_in {
        let _ = std::fs::remove_file(&file);
        if unit_enabled() {
            systemctl_user(&["disable", UNIT]);
        }
        return if autostart_enabled() { Err("the autostart entry couldn't be removed".into()) } else { Ok(()) };
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if !desktop_autostarts(&desktop) && unit_would_start() {
        systemctl_user(&["enable", UNIT]);
        if unit_enabled() {
            let _ = std::fs::remove_file(&file);
            return Ok(());
        }
    }
    // an AppImage runs from a temporary mount: start the AppImage file itself
    let exe = match std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()) {
        Some(img) => img,
        // (after an update, until Pulse restarts: "/usr/local/bin/pulse (deleted)")
        None => PathBuf::from(std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().trim_end_matches(" (deleted)")),
    };
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&file, autostart_entry(&exe)).map_err(|e| e.to_string())?;
    if unit_enabled() {
        systemctl_user(&["disable", UNIT]);
    }
    Ok(())
}

/// packaging/linux/install.sh writes the same one.
fn autostart_entry(exe: &std::path::Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Pulse\nComment=Fans, power modes and keyboard lighting\nExec=\"{}\" --tray\nIcon=pulse-acer\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exe.display()
    )
}

/// The installed Pulse, not an AppImage or a build of one's own.
pub fn installed_copy() -> bool {
    std::env::current_exe().is_ok_and(|p| p == std::path::Path::new(INSTALLED))
}

/// Once per person: the installed Pulse starts at sign-in, as the setup on Windows has it.
/// Switched off after that, it stays off (also by the installer's --no-autostart, or in the
/// desktop's own list: then the entry is there, marked off). An enabled unit that this desktop never starts
/// becomes an autostart entry.
pub fn first_autostart(chosen: bool) {
    let stuck = unit_enabled() && !unit_would_start();
    if stuck || !chosen && !autostart_file().exists() && !unit_enabled() {
        match set_autostart(true) {
            Ok(()) => crate::log("start at sign-in: switched on"),
            Err(e) => crate::log(&format!("start at sign-in: {e}")),
        }
    }
}

/// Whether the desktop has somewhere to put a tray icon right now. At sign-in it often
/// doesn't yet, and an icon offered too early is never shown.
pub fn tray_ready() -> bool {
    const WATCHER: &str = "org.kde.StatusNotifierWatcher";
    let Some(bus) = crate::desktop::session_bus() else { return false };
    let there = zbus::blocking::fdo::DBusProxy::new(&bus).ok().and_then(|d| d.name_has_owner(WATCHER.try_into().ok()?).ok()).unwrap_or(false);
    there && zbus::blocking::Proxy::new(&bus, WATCHER, "/StatusNotifierWatcher", WATCHER).is_ok_and(|p| p.get_property::<bool>("IsStatusNotifierHostRegistered").unwrap_or(false))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_entries() {
        let e = autostart_entry(std::path::Path::new(INSTALLED));
        assert!(e.contains("\nExec=\"/usr/local/bin/pulse\" --tray\n") && entry_on(&e));
        // switched off in GNOME's, KDE's or Xfce's own list
        assert!(!entry_on(&e.replace("enabled=true", "enabled=false")));
        assert!(!entry_on(&(e + "Hidden=true\n")));
        // the installer writes the very same entry
        let sh = include_str!("../../packaging/linux/install.sh");
        for l in autostart_entry(std::path::Path::new(INSTALLED)).lines() {
            assert!(sh.contains(l), "{l}");
        }
    }

    #[test]
    fn which_desktops_start_entries() {
        for d in ["GNOME", "ubuntu:GNOME", "KDE", "XFCE", "X-Cinnamon", "MATE", "LXQt", "Budgie:GNOME"] {
            assert!(desktop_autostarts(d), "{d}");
        }
        for d in ["", "sway", "Hyprland", "i3", "niri"] {
            assert!(!desktop_autostarts(d), "{d}");
        }
    }
}
