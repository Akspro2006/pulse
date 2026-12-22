//! Linux: /sys/class/power_supply for the battery, /proc for the programs.

use super::{Cell, SYSTEM};
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::Instant;

pub fn cell() -> Option<Cell> {
    let mut sum: Option<Cell> = None;
    for e in std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten() {
        let Some(c) = one(&e.path()) else { continue };
        sum = Some(match sum {
            None => c,
            Some(s) => Cell {
                design: s.design + c.design,
                full: s.full + c.full,
                left: s.left + c.left,
                cycles: s.cycles.max(c.cycles),
                watts: s.watts.zip(c.watts).map(|(a, b)| a + b).or(s.watts).or(c.watts),
            },
        });
    }
    sum
}

fn one(d: &Path) -> Option<Cell> {
    let text = |n: &str| std::fs::read_to_string(d.join(n)).ok().map(|s| s.trim().to_string());
    let num = |n: &str| text(n).and_then(|s| s.parse::<i64>().ok()).map(i64::abs);
    // a mouse's battery has the scope "Device"
    if text("type")? != "Battery" || text("scope").as_deref() == Some("Device") {
        return None;
    }
    let volts = num("voltage_min_design").filter(|v| *v > 0).or(num("voltage_now")).unwrap_or(0) as f64 / 1e6;
    // µWh, or µAh with the voltage
    let mwh = |what: &str| -> u32 {
        num(&format!("energy_{what}")).map(|v| v as f64 / 1000.0).or(num(&format!("charge_{what}")).map(|v| v as f64 / 1000.0 * volts)).unwrap_or(0.0) as u32
    };
    let watts = num("power_now").map(|v| v as f64 / 1e6).or(num("current_now").zip(num("voltage_now")).map(|(a, v)| a as f64 * v as f64 / 1e12));
    Some(Cell {
        design: mwh("full_design"),
        full: mwh("full"),
        left: mwh("now"),
        cycles: num("cycle_count").filter(|c| (1..20_000).contains(c)).map(|c| c as u32),
        watts: watts.filter(|w| *w > 0.05).map(|w| w as f32),
    })
}

pub struct Work {
    /// processor ticks of each process, and when it started
    seen: HashMap<u32, (u64, u64)>,
    paths: HashMap<String, String>,
    at: Instant,
    per_sec: f32,
    me: u32,
}

impl Work {
    pub fn new() -> Self {
        let cores = std::thread::available_parallelism().map_or(8, |n| n.get()) as f32;
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f32;
        Work { seen: HashMap::new(), paths: HashMap::new(), at: Instant::now(), per_sec: cores * ticks, me: unsafe { libc::getuid() } }
    }

    pub fn path(&self, exe: &str) -> Option<String> {
        self.paths.get(exe).cloned()
    }

    /// Every program's share of the processor since the last time, 0 to 1. Linux has no common
    /// way to ask for each program's graphics use.
    pub fn sample(&mut self) -> Vec<(String, f32)> {
        let secs = self.at.elapsed().as_secs_f32().max(0.1);
        self.at = Instant::now();
        let mut now = HashMap::new();
        let mut sum: HashMap<String, f32> = HashMap::new();
        for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            let Some((comm, ticks, born)) = std::fs::read_to_string(e.path().join("stat")).ok().and_then(|s| stat(&s)) else { continue };
            let used = self.seen.get(&pid).filter(|p| p.1 == born).map_or(0.0, |p| ticks.saturating_sub(p.0) as f32 / secs / self.per_sec);
            now.insert(pid, (ticks, born));
            if used <= 0.0 {
                sum.entry(SYSTEM.into()).or_default();
                continue;
            }
            // other people's processes and the desktop itself are "the system"
            let mine = e.metadata().is_ok_and(|m| m.uid() == self.me && m.uid() != 0);
            let path = std::fs::read_link(e.path().join("exe")).ok().map(|p| p.to_string_lossy().into_owned());
            let name = path.as_deref().and_then(|p| p.trim_end_matches(" (deleted)").rsplit('/').next()).map_or(comm, str::to_string).to_lowercase();
            let key = if !mine || desktop_own(&name) { SYSTEM.to_string() } else { name };
            if let (false, Some(p)) = (key.is_empty(), path) {
                self.paths.entry(key.clone()).or_insert(p);
            }
            *sum.entry(key).or_default() += used.min(1.0);
        }
        self.seen = now;
        sum.into_iter().map(|(n, v)| (n, v.min(1.0))).collect()
    }
}

fn desktop_own(name: &str) -> bool {
    crate::sys::is_shell_exe(name) && !name.starts_with("pulse")
        || ["systemd", "dbus-", "pipewire", "wireplumber", "pulseaudio", "xwayland", "xorg", "kwin", "mutter", "gsd-", "gvfs", "xdg-", "at-spi", "ibus", "gnome-session", "kded", "ksmserver", "baloo", "tracker-"]
            .iter()
            .any(|p| name.starts_with(p))
}

/// Name, processor ticks and start time from /proc/<pid>/stat. The name may hold spaces and
/// brackets, so the rest counts from its last bracket.
fn stat(s: &str) -> Option<(String, u64, u64)> {
    let (a, b) = (s.find('(')?, s.rfind(')')?);
    let f: Vec<&str> = s[b + 1..].split_whitespace().collect();
    let n = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok());
    Some((s.get(a + 1..b)?.to_string(), n(11)? + n(12)?, n(19)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_line() {
        let s = "812 (Web (1) Content) S 1 812 812 0 -1 4194560 5 0 0 0 150 50 0 0 20 0 4 0 98765 1000 10";
        assert_eq!(stat(s), Some(("Web (1) Content".into(), 200, 98765)));
    }

    #[test]
    fn batteries_in_charge_and_energy() {
        let d = std::env::temp_dir().join(format!("pulse-battery-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let put = |n: &str, v: &str| std::fs::write(d.join(n), format!("{v}\n")).unwrap();
        for (n, v) in [("type", "Battery"), ("voltage_min_design", "11400000"), ("voltage_now", "12000000"), ("charge_full_design", "5000000"), ("charge_full", "4000000"), ("charge_now", "2000000"), ("current_now", "-1000000"), ("cycle_count", "0")] {
            put(n, v);
        }
        assert_eq!(one(&d), Some(Cell { design: 57_000, full: 45_600, left: 22_800, cycles: None, watts: Some(12.0) }));
        put("energy_full", "40000000");
        put("cycle_count", "87");
        let c = one(&d).unwrap();
        assert_eq!((c.full, c.cycles), (40_000, Some(87)));
        put("scope", "Device");
        assert_eq!(one(&d), None);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
