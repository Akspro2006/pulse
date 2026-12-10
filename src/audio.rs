//! Audio lighting: the keyboard follows the sound playing (Windows only, through WASAPI
//! loopback capture: see audio/win.rs). Elsewhere the effect is hidden and does nothing.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{probe, run};

#[cfg(not(windows))]
pub fn run(
    _acer: std::sync::Arc<std::sync::Mutex<Option<crate::hw::Acer>>>,
    _cfg: std::sync::Arc<std::sync::Mutex<crate::settings::GlowCfg>>,
    _stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    _shown: std::sync::Arc<std::sync::Mutex<crate::glow::Zones>>,
    _paused: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
}

#[cfg(not(windows))]
pub fn probe(_secs: u64) -> String {
    "audio capture: not available on this system".into()
}
