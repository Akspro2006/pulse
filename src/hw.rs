//! The laptop's own controls: fans, power modes, sensors and keyboard lighting.
//!
//! Every platform backend offers the same `Acer` type with the same methods, so the rest of
//! Pulse (fan curves, the safety guard, lighting effects, the phone remote) never needs to
//! know which one it talks to:
//!   - Windows (`hw/win.rs`): the Acer gaming WMI interface, called directly (docs/firmware.md).
//!   - Linux (`hw/linux.rs`): the same firmware calls through Pulse's own small driver
//!     (packaging/linux/driver), or what the kernel's acer-wmi driver offers (docs/linux.md).

mod features;
pub use features::{Features, gpu_codes};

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
    /// Predators and some Nitros: the highest power limits, needs the charger
    Turbo,
    /// some models: lowest power use on battery
    Eco,
}

impl Profile {
    /// As the window, the phone and the game profiles number them.
    pub const ALL: [Profile; 5] = [Profile::Quiet, Profile::Balanced, Profile::Performance, Profile::Turbo, Profile::Eco];
    pub fn index(self) -> i32 {
        Self::ALL.iter().position(|p| *p == self).unwrap() as i32
    }
    pub fn from_index(i: i32) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or_default()
    }
    pub fn name(self) -> &'static str {
        ["Quiet", "Balanced", "Performance", "Turbo", "Eco"][self.index() as usize]
    }
    /// This mode, or the one closest to it where the laptop doesn't have it (`modes` empty:
    /// nothing is known).
    pub fn nearest(self, modes: &[Profile]) -> Profile {
        match self {
            p if modes.is_empty() || modes.contains(&p) => p,
            Profile::Eco => Profile::Quiet,
            Profile::Turbo => Profile::Performance,
            p => p,
        }
    }
    /// The mode's colour, tuned for LEDs.
    pub fn colour(self) -> [u8; 3] {
        [[90, 110, 255], [0, 200, 255], [255, 60, 25], [255, 0, 90], [0, 255, 110]][self.index() as usize]
    }
    /// Works only on the charger, as in Acer's own app.
    pub fn needs_charger(self) -> bool {
        matches!(self, Profile::Performance | Profile::Turbo)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sensors {
    pub cpu_temp: f32,
    pub gpu_temp: f32,
    pub sys_temp: f32,
    pub cpu_rpm: u32,
    pub gpu_rpm: u32,
}
