//! Things the phone can ask the laptop to do:
//! - game boost: find apps with open windows using a lot of memory, and close them the
//!   polite way (as if you clicked their close button, so they can ask to save)
//! - lock, sleep, turn the screen off, shut down (with a minute to cancel)
//! Windows: actions/win.rs. Linux: actions/linux.rs (power actions only; no game boost).

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{close_app, heavy_apps, power, ram_used_mb};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{close_app, heavy_apps, power, ram_used_mb};

#[derive(Clone, Debug, serde::Serialize)]
pub struct Heavy {
    pub exe: String,
    pub mb: u32,
    pub windows: u32,
}
