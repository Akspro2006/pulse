//! Linux: the phone's power actions through logind / systemd. Game boost needs to know which
//! apps own windows, which Linux desktops don't share with other programs, so it finds nothing
//! (and its button is hidden).

use super::Heavy;

pub fn heavy_apps(_skip: &[String]) -> Vec<Heavy> {
    Vec::new()
}

pub fn close_app(_exe: &str) -> u32 {
    0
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

/// "lock", "sleep", "shutdown", "cancel_shutdown". Runs a moment later, so the phone gets its
/// answer first. "screen_off" has no desktop-independent way on Linux and is refused.
pub fn power(what: &str) -> bool {
    let what = what.to_string();
    if !matches!(what.as_str(), "lock" | "sleep" | "shutdown" | "cancel_shutdown") {
        return false;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(800));
        match what.as_str() {
            "lock" => run("loginctl", &["lock-session"]),
            "sleep" => run("systemctl", &["suspend"]),
            "shutdown" => run("shutdown", &["-h", "+1", "Pulse: shutting down in one minute, as asked from your phone."]),
            _ => run("shutdown", &["-c"]),
        };
    });
    true
}
