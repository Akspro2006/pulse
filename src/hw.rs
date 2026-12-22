//! The laptop's own controls: fans, power modes, sensors and keyboard lighting.
//!
//! Every platform backend offers the same `Acer` type with the same methods, so the rest of
//! Pulse (fan curves, the safety guard, lighting effects, the phone remote) never needs to
//! know which one it talks to:
//!   - Windows (`hw/win.rs`): the Acer gaming WMI interface, called directly (docs/firmware.md).
//!   - Linux (`hw/linux.rs`): the same firmware calls through Pulse's own small driver
//!     (packaging/linux/driver), or what the kernel's acer-wmi driver offers (docs/linux.md).

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::Acer;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{Acer, mode_key_pressed};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum FanMode {
    #[default]
    Auto,
    Max,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Profile {
    Quiet,
    #[default]
    Balanced,
    Performance,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sensors {
    pub cpu_temp: f32,
    pub gpu_temp: f32,
    pub sys_temp: f32,
    pub cpu_rpm: u32,
    pub gpu_rpm: u32,
}
