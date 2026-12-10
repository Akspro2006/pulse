//! Linux, first run: works out why Pulse can't control the laptop yet, and what to do about it.
//! Shown in the window as a sheet (title, explanation, one command to copy) and printed to the
//! terminal, every start until the problem is gone.
//!
//! Cases, in order:
//!   - no acer-wmi interface at all (old kernel, driver not loaded, model not in its list);
//!   - the interface is there but Pulse may not write to it:
//!       - the installer never ran (no "pulse-acer" group),
//!       - the person isn't in the group,
//!       - they joined but this session started before that (sign out and in),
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

/// The kernel version as (major, minor), from /proc/sys/kernel/osrelease ("6.14.2-arch1-1").
fn kernel() -> Option<(String, u32, u32)> {
    let r = std::fs::read_to_string("/proc/sys/kernel/osrelease").ok()?.trim().to_string();
    let mut it = r.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).map(|s| s.parse::<u32>().ok());
    let (major, minor) = (it.next()??, it.next()??);
    Some((r, major, minor))
}

fn module_loaded(name: &str) -> bool {
    Path::new("/sys/module").join(name).exists()
}

fn not_found() -> Help {
    let title = "Pulse can't find your laptop's Acer controls".to_string();
    let mut body = String::from(
        "On Linux, Pulse reaches the fans, power modes and temperature sensors through the kernel's acer-wmi driver, and it isn't offering them here. ",
    );
    let old = kernel().filter(|(_, ma, mi)| (*ma, *mi) < (6, 14));
    let loaded = module_loaded("acer_wmi") || module_loaded("facer");
    let command;
    if let Some((r, _, _)) = &old {
        body += &format!("This kernel is {r}; the sensors need Linux 6.14 or newer, power modes 6.8 or newer (fan control 6.19). Updating the kernel is the fix. ");
        command = "uname -r".to_string();
    } else if !loaded {
        body += "The acer_wmi module isn't loaded. Load it with the command below; if that fails, the laptop may not be in its list. ";
        command = "sudo modprobe acer_wmi".to_string();
    } else {
        body += "The driver is loaded but your model isn't in its list of gaming laptops. Adding acer_wmi.predator_v4=1 to the kernel command line turns the gaming features on for unlisted models (not for listed ones: it replaces their own settings). ";
        command = "cat /sys/class/dmi/id/product_name; uname -r".to_string();
    }
    body += "Until then Pulse shows CPU and GPU load only. Details: docs/linux.md, Troubleshooting.";
    Help { title, body, command }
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
    "sudo ./install.sh   (in the folder Pulse was unpacked to)".to_string()
}

fn no_access(what: &str) -> Help {
    let user = user_name();
    let lead = format!("Pulse can read the sensors, but it isn't allowed to change the {what} yet. ");
    let Some(g) = group(GROUP) else {
        return Help {
            title: "One step left: let Pulse change the settings".into(),
            body: lead
                + "Pulse never runs as root. Its installer adds a udev rule that lets the pulse-acer group change just those files, and adds you to the group. Run it once, then sign out and back in:",
            command: install_command(),
        };
    };
    if !account_in(&g, &user) {
        return Help {
            title: "Join the pulse-acer group".into(),
            body: lead + "Pulse's permissions are installed, but your account isn't in the pulse-acer group. Add it with the command below, then sign out and back in:",
            command: format!("sudo usermod -aG {GROUP} {user}"),
        };
    }
    if !process_has(g.gid) {
        return Help {
            title: "Sign out and back in".into(),
            body: lead + "Your account is in the pulse-acer group, but this session started before it joined. Sign out and back in (or restart) and Pulse can change them.",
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
