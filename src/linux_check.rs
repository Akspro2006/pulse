//! Linux, first run: works out why Pulse can't control the laptop yet, and what to do about it.
//! Shown in the window as a sheet (title, explanation, one command to copy) and printed to the
//! terminal, every start until the problem is gone.
//!
//! Cases, in order:
//!   - no way to the laptop's controls at all (Pulse's driver missing or not loaded, and the
//!     kernel offers none);
//!   - the interface is there but Pulse may not write to it:
//!       - the installer never ran (no "pulse-acer" group),
//!       - the person isn't in the group,
//!       - they joined but this session started before that (restart),
//!       - they have the group but the files weren't handed over yet (run the helper).

use std::ffi::CStr;
use std::path::{Path, PathBuf};

pub const GROUP: &str = "pulse-acer";
const PERMS_HELPER: &str = "/usr/local/lib/pulse-acer/pulse-acer-perms";

static CURRENT: std::sync::OnceLock<Option<Help>> = std::sync::OnceLock::new();

/// Works out the help once at start-up, logs it and prints it to the terminal.
pub fn init(found: bool, locked: &[&str]) {
    let h = diagnose(found, locked);
    if let Some(h) = &h {
        crate::log(&format!("first-run help: {}", h.title));
        eprintln!("\nPulse: {}\n{}\n{}", h.title, h.body, if h.command.is_empty() { String::new() } else { format!("    {}\n", h.command) });
    }
    let _ = CURRENT.set(h);
}

/// The help worked out at start-up, if something needs doing.
pub fn current() -> Option<&'static Help> {
    CURRENT.get().and_then(|h| h.as_ref())
}

pub struct Help {
    pub title: String,
    pub body: String,
    /// one command to run, or empty
    pub command: String,
}

/// `locked`: what Pulse found but may not change ("fans", "power modes", ...);
/// `found`: whether any Acer interface was found at all.
pub fn diagnose(found: bool, locked: &[&str]) -> Option<Help> {
    if !found {
        return Some(not_found());
    }
    if locked.is_empty() {
        return None;
    }
    Some(no_access(&join(locked)))
}

fn join(parts: &[&str]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Pulse's driver was built and put in place for this kernel.
fn driver_installed() -> bool {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let dir = Path::new("/lib/modules").join(release.trim());
    ["updates/dkms", "updates", "extra"]
        .iter()
        .flat_map(|d| std::fs::read_dir(dir.join(d)).into_iter().flatten().flatten())
        .any(|f| f.file_name().to_string_lossy().starts_with("pulse_acer.ko"))
}

fn not_found() -> Help {
    let title = "Pulse can't reach your laptop's Acer controls".to_string();
    let lead = "Pulse reaches the fans, power modes and keyboard lighting through its own small kernel driver, which isn't running. ";
    let (body, command) = if driver_installed() {
        (
            "It is installed, so load it with the command below. \"Key was rejected\" means Secure Boot is on and has to be told to trust it once (docs/linux.md, \"Secure Boot\"); \"No such device\" means this laptop doesn't have Acer's gaming controls. ",
            "sudo modprobe pulse_acer".to_string(),
        )
    } else {
        ("The installer builds it for your kernel; run it (again) with the command below. If it says the driver didn't build, docs/linux.md, \"Pulse's driver\" has the usual reasons. ", install_command())
    };
    Help { title, body: format!("{lead}{body}Until then Pulse shows CPU and GPU load only."), command }
}

// ---------------------------------------------------------------------- permissions
struct GroupInfo {
    gid: libc::gid_t,
    members: Vec<String>,
}

fn group(name: &str) -> Option<GroupInfo> {
    let c = std::ffi::CString::new(name).ok()?;
    unsafe {
        let g = libc::getgrnam(c.as_ptr());
        if g.is_null() {
            return None;
        }
        let mut members = Vec::new();
        let mut p = (*g).gr_mem;
        while !p.is_null() && !(*p).is_null() {
            members.push(CStr::from_ptr(*p).to_string_lossy().into_owned());
            p = p.add(1);
        }
        Some(GroupInfo { gid: (*g).gr_gid, members })
    }
}

fn user_name() -> String {
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() {
            return std::env::var("USER").unwrap_or_default();
        }
        CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned()
    }
}

/// This process has the group (the session started after joining it).
fn process_has(gid: libc::gid_t) -> bool {
    unsafe {
        if libc::getegid() == gid {
            return true;
        }
        let n = libc::getgroups(0, std::ptr::null_mut());
        if n <= 0 {
            return false;
        }
        let mut v = vec![0 as libc::gid_t; n as usize];
        let n = libc::getgroups(n, v.as_mut_ptr());
        n > 0 && v[..n as usize].contains(&gid)
    }
}

/// The account's primary group or a listed membership.
fn account_in(g: &GroupInfo, user: &str) -> bool {
    if g.members.iter().any(|m| m == user) {
        return true;
    }
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        !pw.is_null() && (*pw).pw_gid == g.gid
    }
}

/// The account has been added to the group, but this process doesn't have it yet.
pub fn group_waiting() -> bool {
    group(GROUP).is_some_and(|g| !process_has(g.gid) && account_in(&g, &user_name()))
}

/// How to run the installer for the copy of Pulse that is running: the AppImage's own
/// switch, the install.sh next to the program (unpacked download), or the source tree's.
pub fn install_command() -> String {
    if let Some(img) = std::env::var_os("APPIMAGE").map(PathBuf::from) {
        return format!("sudo \"{}\" --install-permissions", img.display());
    }
    let exe = std::env::current_exe().ok();
    let dir = exe.as_ref().and_then(|e| e.parent().map(Path::to_path_buf));
    if let Some(d) = &dir {
        let next_to = d.join("install.sh");
        if next_to.is_file() {
            return format!("sudo \"{}\"", next_to.display());
        }
        // target/release/pulse in a source checkout
        if let Some(root) = d.parent().and_then(Path::parent) {
            let s = root.join("packaging/linux/install.sh");
            if s.is_file() {
                return format!("sudo \"{}\"", s.display());
            }
        }
    }
    "curl -fsSL https://raw.githubusercontent.com/Akspro2006/pulse/main/install.sh | sh".to_string()
}

fn no_access(what: &str) -> Help {
    let user = user_name();
    let lead = format!("Pulse can read the sensors, but it isn't allowed to change the {what} yet. ");
    let Some(g) = group(GROUP) else {
        return Help {
            title: "One step left: let Pulse change the settings".into(),
            body: lead
                + "Pulse never runs as root. Its installer adds a udev rule that lets the pulse-acer group change just those files, and adds you to the group. Run it once, then open Pulse again:",
            command: install_command(),
        };
    };
    if !account_in(&g, &user) {
        return Help {
            title: "Join the pulse-acer group".into(),
            body: lead + "Pulse's permissions are installed, but your account isn't in the pulse-acer group. Add it with the command below, then restart the laptop:",
            command: format!("sudo usermod -aG {GROUP} {user}"),
        };
    }
    if !process_has(g.gid) {
        return Help {
            title: "Restart the laptop once".into(),
            body: lead + "Your account is in the pulse-acer group, but this session started before it joined. Restart the laptop and Pulse can change them. (Signing out and in is often not enough.)",
            command: String::new(),
        };
    }
    let helper = Path::new(PERMS_HELPER).exists();
    Help {
        title: "The files haven't been handed over yet".into(),
        body: lead
            + "You're in the pulse-acer group, but the udev rule hasn't given the group the files yet (it runs when the acer-wmi driver starts). "
            + if helper { "Run its helper once, or restart:" } else { "The helper isn't installed either: run the installer again." },
        command: if helper { format!("sudo {PERMS_HELPER}") } else { install_command() },
    }
}

// ---------------------------------------------------------------------- `pulse --check`
/// What each part of Pulse sees on this machine, for bug reports and Pulse's own tests.
/// Changes nothing. Names the app in front, never window titles or typed keys.
pub fn report() {
    use crate::{audio, desktop, fps, glow, hw, keys, media, notify, sys};
    use std::time::Duration;
    let (ntx, nrx) = std::sync::mpsc::channel();
    notify::start(ntx);
    let (ktx, _krx) = std::sync::mpsc::channel();
    keys::start(ktx);
    media::start();
    desktop::start();
    fps::start();
    println!("pulse {}", env!("CARGO_PKG_VERSION"));
    match hw::Acer::open() {
        Ok(a) => {
            println!("hardware: driver {}, fan control {}, power mode {:?}, {:?}", a.driver(), a.fan_control(), a.profile(), a.sensors());
            println!("not allowed to change: {:?}", a.locked());
        }
        Err(e) => println!("hardware: {e}"),
    }
    std::thread::sleep(Duration::from_secs(3));
    println!("desktop: {:?}, X server {}", desktop::desktop(), desktop::x11::there());
    println!("app in front: {:?}", sys::foreground_exe());
    let mut open: Vec<String> = desktop::windows().iter().filter_map(|w| desktop::program(w).map(|p| p.0)).collect();
    open.sort();
    open.dedup();
    println!("open apps: {open:?}");
    println!("keys: {}, idle for {:?} ms, caps lock {}", keys::available(), sys::idle_ms(), keys::caps_on());
    println!("sticky keys setting: {}, animations {}", sys::sticky_supported(), sys::animations_enabled());
    println!("sound: {}", audio::probe(2));
    println!("volume: {:?}, microphone muted: {:?}", audio::speaker(), audio::mic_muted());
    let m = media::now();
    println!("media: there {}, playing {}, cover colours {:?}", m.has, m.playing, m.palette);
    println!("frame rate: {:?}", fps::take(sys::foreground_pid()).map(|s| s.fps));
    println!("notifications seen: {}", nrx.try_iter().count());
    if std::env::args().any(|a| a == "--screen") {
        println!("{}", glow::probe());
    }
}
