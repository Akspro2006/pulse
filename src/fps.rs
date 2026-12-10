//! Frame rate of the app in front (Windows only, through Event Tracing: see fps/win.rs).
//! Other systems report no frame rate, and the overlay and session reports leave it out.

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{start, stop, take};

/// Frame-time histogram: 1 ms buckets, the last one holds everything slower.
pub const BUCKETS: usize = 250;

#[derive(Clone)]
pub struct Sample {
    pub fps: f32,
    pub hist: Vec<u32>,
}

/// Frame rate at the slowest 1 % of frames, from a histogram.
pub fn low_1pct(hist: &[u32]) -> Option<f32> {
    let total: u32 = hist.iter().sum();
    if total < 30 {
        return None;
    }
    let mut seen = 0u32;
    for (i, n) in hist.iter().enumerate().rev() {
        seen += n;
        if seen as f32 >= total as f32 * 0.01 {
            return Some(1000.0 / (i as f32 + 0.5));
        }
    }
    None
}

#[cfg(not(windows))]
pub fn start() -> bool {
    false
}

#[cfg(not(windows))]
pub fn stop() {}

#[cfg(not(windows))]
pub fn take(_pid: u32) -> Option<Sample> {
    None
}
