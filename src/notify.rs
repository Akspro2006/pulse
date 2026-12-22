//! Notification flash: notices when something wants your attention. Windows: notify/win.rs.
//! Linux: notify/linux.rs.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::start;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::start;
