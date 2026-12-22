//! Linux: game boost through the desktop's window list (desktop.rs), and the phone's power
//! actions through logind / systemd.

use super::Heavy;
use crate::desktop::{self, Desktop};
use std::collections::HashMap;

/// Never offered: the desktop itself, Pulse, and things that only look like apps.
const NEVER: &[&str] = &[
    "pulse", "gnome-shell", "plasmashell", "kwin_wayland", "kwin_x11", "xwayland", "xorg", "cinnamon", "mate-panel", "xfce4-panel", "xfdesktop",
    "caja", "nemo-desktop", "lxqt-panel", "budgie-panel", "waybar", "polybar", "hyprland", "sway", "latte-dock", "plank", "conky",
    "xdg-desktop-portal", "xdg-desktop-portal-gnome", "xdg-desktop-portal-gtk", "xdg-desktop-portal-kde", "gnome-control-center", "systemsettings",
];

/// Every process of this person: pid -> (parent, memory in KB). Memory counts shared pages
/// once (PSS) where the kernel says, so a browser's many processes add up right.
fn processes() -> HashMap<u32, (u32, u64)> {
    let uid = unsafe { libc::getuid() };
    let mut out = HashMap::new();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(status) = std::fs::read_to_string(e.path().join("status")) else { continue };
        let num = |k: &str| status.lines().find_map(|l| l.strip_prefix(k)).and_then(|v| v.split_whitespace().next()).and_then(|v| v.parse::<u64>().ok());
        if num("Uid:") != Some(uid as u64) {
            continue;
        }
        let pss = std::fs::read_to_string(e.path().join("smaps_rollup")).ok().and_then(|s| {
            s.lines().find_map(|l| l.strip_prefix("Pss:")).and_then(|v| v.split_whitespace().next()).and_then(|v| v.parse::<u64>().ok())
        });
        out.insert(pid, (num("PPid:").unwrap_or(0) as u32, pss.or(num("VmRSS:")).unwrap_or(0)));
    }
    out
}

/// Memory of a process and everything it started, in KB.
fn family_kb(pid: u32, procs: &HashMap<u32, (u32, u64)>, owners: &HashMap<u32, String>) -> u64 {
    let mut sum = 0;
    let mut todo = vec![pid];
    let mut seen = Vec::new();
    while let Some(p) = todo.pop() {
        if seen.contains(&p) {
            continue;
        }
        seen.push(p);
        sum += procs.get(&p).map_or(0, |x| x.1);
        // an app started from this one (Steam's games) is counted on its own
        todo.extend(procs.iter().filter(|(c, (pp, _))| *pp == p && !owners.contains_key(c)).map(|(c, _)| *c));
    }
    sum
}

/// Apps with open windows using 200 MB or more (all their processes together), biggest first.
/// `skip`: the game, apps with game profiles, and apps the person chose to keep.
pub fn heavy_apps(skip: &[String]) -> Vec<Heavy> {
    let wins = desktop::windows();
    let mut owners: HashMap<u32, String> = HashMap::new();
    let mut count: HashMap<u32, u32> = HashMap::new();
    for w in &wins {
        *count.entry(w.pid).or_default() += 1;
        if let Some((name, path)) = desktop::program(w) {
            crate::appinfo::remember(&name, &path);
            owners.insert(w.pid, name);
        }
    }
    let procs = processes();
    let mut by_exe: HashMap<String, Heavy> = HashMap::new();
    for (pid, exe) in &owners {
        if *pid == std::process::id() || NEVER.contains(&exe.as_str()) || skip.iter().any(|s| s == exe) || !procs.contains_key(pid) {
            continue;
        }
        let h = by_exe.entry(exe.clone()).or_insert(Heavy { exe: exe.clone(), mb: 0, windows: 0 });
        h.mb += (family_kb(*pid, &procs, &owners) / 1024) as u32;
        h.windows += count.get(pid).copied().unwrap_or(0);
    }
    let mut v: Vec<Heavy> = by_exe.into_values().filter(|h| h.mb >= 200).collect();
    v.sort_by(|a, b| b.mb.cmp(&a.mb));
    v.truncate(8);
    v
}

/// Asks every window of `exe` to close, as its close button would. Returns how many were asked.
pub fn close_app(exe: &str) -> u32 {
    let mut n = 0;
    for w in desktop::windows() {
        if desktop::program(&w).is_some_and(|(name, _)| name == exe) {
            desktop::close(&w);
            n += 1;
        }
    }
    n
}

/// Memory in use, in MB (MemTotal - MemAvailable, as `free` shows it).
pub fn ram_used_mb() -> u64 {
    let Ok(m) = std::fs::read_to_string("/proc/meminfo") else { return 0 };
    let kb = |key: &str| {
        m.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0)
    };
    kb("MemTotal:").saturating_sub(kb("MemAvailable:")) / 1024
}

fn run(prog: &str, args: &[&str]) -> bool {
    std::process::Command::new(prog).args(args).status().map(|s| s.success()).unwrap_or(false)
}

/// Turns the screen off until a key is pressed or the mouse moves.
fn screen_off() -> bool {
    match desktop::desktop() {
        Desktop::X11 => desktop::x11::screen_off(),
        // GNOME's own monitor power switch; it wakes by itself on input
        Desktop::Gnome => run(
            "busctl",
            &["--user", "set-property", "org.gnome.Mutter.DisplayConfig", "/org/gnome/Mutter/DisplayConfig", "org.gnome.Mutter.DisplayConfig", "PowerSaveMode", "i", "3"],
        ),
        Desktop::Kde => run("kscreen-doctor", &["--dpms", "off"]),
        // these two stay dark until told otherwise, so Pulse has to see the next key press
        Desktop::Hyprland => crate::keys::available() && run("hyprctl", &["dispatch", "dpms", "off"]) && wake_on_input(&["hyprctl", "dispatch", "dpms", "on"]),
        Desktop::Sway => crate::keys::available() && run("swaymsg", &["output", "*", "power", "off"]) && wake_on_input(&["swaymsg", "output", "*", "power", "on"]),
        Desktop::Wayland => false,
    }
}

fn wake_on_input(cmd: &'static [&'static str]) -> bool {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        // no word from the key watcher counts as input: better a lit screen than a stuck one
        while crate::keys::idle_ms().is_some_and(|ms| ms > 1000) {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        run(cmd[0], &cmd[1..]);
    });
    true
}

/// "lock", "sleep", "screen_off", "shutdown", "cancel_shutdown". Runs a moment later, so the
/// phone gets its answer first.
pub fn power(what: &str) -> bool {
    let what = what.to_string();
    if !matches!(what.as_str(), "lock" | "sleep" | "screen_off" | "shutdown" | "cancel_shutdown") {
        return false;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(800));
        let ok = match what.as_str() {
            "lock" => run("loginctl", &["lock-session"]),
            "sleep" => run("systemctl", &["suspend"]),
            "screen_off" => screen_off(),
            "shutdown" => run("shutdown", &["-h", "+1", "Pulse: shutting down in one minute, as asked from your phone."]),
            _ => run("shutdown", &["-c"]),
        };
        if !ok {
            crate::log(&format!("{what}: this desktop didn't do it"));
        }
    });
    true
}
