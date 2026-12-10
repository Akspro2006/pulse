//! Notification flash: notices when something wants your attention (Windows only, see
//! notify/win.rs). Elsewhere nothing is watched and the keyboard never flashes for it.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::start;

#[cfg(not(windows))]
pub fn start(_tx: std::sync::mpsc::Sender<()>) {}
