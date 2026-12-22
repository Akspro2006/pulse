//! Frame rate of the app in front. Windows: Event Tracing (fps/win.rs). Linux: the X server's
//! Present events (fps/linux.rs).

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{start, stop, take};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{start, stop, take};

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
