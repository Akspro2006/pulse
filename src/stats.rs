//! CPU / GPU load and clocks, RAM and battery.
//! Windows: performance counters (stats/win.rs). Linux: /proc and /sys (stats/linux.rs).
//! Neither wakes a sleeping discrete GPU just to read it.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{Monitor, power};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{Monitor, power};

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub cpu_load: f32,
    pub cpu_mhz: f32,
    pub gpu_load: f32,
    pub gpu_mhz: Option<f32>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Power {
    pub on_ac: bool,
    pub battery_pct: i32, // -1 = no battery
    pub charging: bool,
}
