//! The graphics chip: which one drives the laptop's own screen (for the GPU mode switch),
//! and clock offsets for NVIDIA GPUs.
//!
//! Offsets go through NVIDIA's own driver, which keeps voltage and temperature limits as they
//! are and forgets the offsets at every restart. Windows: NVAPI, as overclocking tools use.
//! Linux: NVML, which takes them from root only, so a small service sets them (gpu/linux.rs).

#[cfg(windows)]
#[path = "gpu/win.rs"]
mod os;
#[cfg(target_os = "linux")]
#[path = "gpu/linux.rs"]
mod os;
#[cfg(target_os = "linux")]
pub use os::helper;
pub use os::{boot_time, nvidia_drives_screen, present, set_offsets};

use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The most Pulse offers (MHz); the driver's own limits apply on top. Moderate on purpose:
/// laptop chips are held back by power and heat long before the clocks end.
pub const MAX_CORE: i32 = 200;
pub const MAX_MEM: i32 = 600;

/// Offsets inside Pulse's limits and the driver's (lowest and highest it takes).
pub fn clamp(core: i32, mem: i32, limits: ((i32, i32), (i32, i32))) -> (i32, i32) {
    let c = |v: i32, max: i32, (lo, hi): (i32, i32)| v.clamp(0, max).min(hi.max(0)).max(lo.max(0));
    (c(core, MAX_CORE, limits.0), c(mem, MAX_MEM, limits.1))
}

/// Remembers that new clocks are being tried. If the laptop goes down while they are, the
/// next start finds the file and leaves the overclock off.
pub struct Trial(Option<Instant>);

const TRIAL: Duration = Duration::from_secs(120);

fn file() -> PathBuf {
    crate::settings::dir().join("gpu-clock-trial")
}

/// The laptop restarted during a trial (a Pulse that merely ended doesn't count).
fn went_down(mark: &str, boot: u64) -> bool {
    mark.trim().parse::<u64>().is_ok_and(|then| then.abs_diff(boot) > 60)
}

impl Trial {
    /// Also says whether the last trial ended with the laptop going down.
    pub fn new() -> (Trial, bool) {
        let down = std::fs::read_to_string(file()).is_ok_and(|m| went_down(&m, boot_time()));
        let _ = std::fs::remove_file(file());
        (Trial(None), down)
    }

    pub fn begin(&mut self) {
        // on disk before the clocks change
        if let Ok(mut f) = std::fs::File::create(file()) {
            use std::io::Write;
            let _ = write!(f, "{}", boot_time());
            let _ = f.sync_all();
        }
        self.0 = Some(Instant::now());
    }

    pub fn check(&mut self) {
        if self.0.is_some_and(|t| t.elapsed() > TRIAL) {
            self.end();
        }
    }

    pub fn end(&mut self) {
        if self.0.take().is_some() {
            let _ = std::fs::remove_file(file());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_stay_inside_both_limits() {
        let wide = ((-1000, 1000), (-2000, 6000));
        assert_eq!(clamp(9999, 9999, wide), (MAX_CORE, MAX_MEM));
        assert_eq!(clamp(-50, -50, wide), (0, 0));
        assert_eq!(clamp(150, 500, ((-100, 100), (0, 0))), (100, 0));
    }

    #[test]
    fn only_a_restart_ends_a_trial_badly() {
        assert!(went_down("1000", 5000));
        assert!(!went_down("1000", 1001)); // the same start: Pulse was closed, not the laptop
        assert!(!went_down("", 5000));
    }
}
