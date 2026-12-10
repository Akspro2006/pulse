//! Linux integration (the Linux side of sys.rs).
//!
//! Start-up is an XDG autostart entry (~/.config/autostart/pulse-acer.desktop), or the systemd
//! user unit from packaging/linux when that is installed. Everything that is about Windows
//! itself (sticky keys, the Windows power slider, Acer's Windows app, the installer) does
//! nothing here; the UI hides those settings.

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

// ---------------------------------------------------------------- sticky keys (Windows only)
pub fn sticky_keys_enabled() -> bool {
    false
}

pub fn set_sticky_keys(_on: bool) {}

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

// ---------------------------------------------------------------- Windows power mode
/// Windows' power slider has no Linux counterpart that Pulse should change: the platform
/// profile Pulse sets is already what power-profiles-daemon / tuned show.
pub fn set_windows_power_mode(_p: Profile) {}

// ---------------------------------------------------------------- app shortcuts
pub fn launch_app(_aumid: &str) {}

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
// Wayland doesn't tell other programs which window is in front, and X11 would need a
// connection of our own; game profiles and frame rates are hidden on Linux for now.
pub fn foreground_pid() -> u32 {
    0
}

pub fn foreground_exe() -> Option<String> {
    None
}
