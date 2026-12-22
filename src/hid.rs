//! USB lighting devices: finding them and sending them reports. Only devices asked for by
//! vendor, product and usage page are ever opened, never a keyboard's typing interface.
//! Windows: hid.dll. Linux: hidraw (the udev rules in packaging/linux open these to Pulse).

#[cfg(windows)]
#[path = "hid/win.rs"]
mod os;
#[cfg(target_os = "linux")]
#[path = "hid/linux.rs"]
mod os;
pub use os::{Hid, find};

/// A device that was found; `Hid::open` opens it.
#[derive(Clone, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Found {
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    /// report lengths with the report number's byte, as Windows wants them
    pub feature_len: usize,
    pub output_len: usize,
}
