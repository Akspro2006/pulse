//! Screen Glow: the keyboard follows the colours on screen.
//!
//! The capture side (glow/win.rs, glow/linux.rs) hands over a tiny picture of the screen,
//! about 120x68, shrunk by the graphics driver or the desktop so the full frame is never
//! read back. Everything after that, the colour picking and smoothing, is here and the
//! same on every system. The picture is used for four colours and dropped.

use crate::hw::Acer;
use crate::settings::GlowCfg;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod win;
#[cfg(windows)]
use win::Capturer;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::Capturer;
#[cfg(target_os = "linux")]
pub use linux::probe;

pub type Zones = [[u8; 3]; 4];

// ------------------------------------------------------------------ colour maths
/// Dominant vivid colour (unit-ish RGB) and brightness of a set of pixels.
fn strip_colour(px: &[[f32; 3]]) -> ([f32; 3], f32) {
    let mut acc = [0f32; 3];
    let mut wsum = 0f32;
    let mut mxs: Vec<f32> = Vec::with_capacity(px.len());
    for p in px {
        let mx = p[0].max(p[1]).max(p[2]);
        let mn = p[0].min(p[1]).min(p[2]);
        mxs.push(mx);
        if mx <= 0.04 {
            continue; // near-black (letterbox bars)
        }
        let sat = (mx - mn) / mx;
        let w = 0.08 + sat.powf(1.5) * mx * 4.0;
        for c in 0..3 {
            acc[c] += p[c] * w;
        }
        wsum += w;
    }
    if wsum < 1e-3 || mxs.is_empty() {
        return ([0.0; 3], 0.0);
    }
    let mean = mxs.iter().sum::<f32>() / mxs.len() as f32;
    let idx = ((mxs.len() as f32 * 0.95) as usize).min(mxs.len() - 1);
    let p95 = *mxs.select_nth_unstable_by(idx, |a, b| a.total_cmp(b)).1;
    ([acc[0] / wsum, acc[1] / wsum, acc[2] / wsum], 0.5 * mean + 0.5 * p95)
}

fn finish_colour(col: [f32; 3], bright: f32, cfg: &GlowCfg) -> [f32; 3] {
    let m = col[0].max(col[1]).max(col[2]);
    if m < 1e-4 {
        let floor = if cfg.keep_lit { 0.12 * 255.0 * cfg.brightness as f32 / 100.0 } else { 0.0 };
        return [floor; 3];
    }
    let (h, s, _) = rgb_to_hsv([col[0] / m, col[1] / m, col[2] / m]);
    let punch = [1.0, 1.5, 2.2][cfg.punch.min(2) as usize];
    let rgb = hsv_to_rgb(h, (s * punch).min(1.0), 1.0);
    let mut level = (bright * 1.6).min(1.0).powf(1.6);
    if cfg.keep_lit {
        level = 0.12 + 0.88 * level;
    }
    level *= cfg.brightness as f32 / 100.0;
    [rgb[0] * level * 255.0, rgb[1] * level * 255.0, rgb[2] * level * 255.0]
}

pub fn rgb_to_hsv(c: [f32; 3]) -> (f32, f32, f32) {
    let mx = c[0].max(c[1]).max(c[2]);
    let mn = c[0].min(c[1]).min(c[2]);
    let d = mx - mn;
    let h = if d < 1e-6 {
        0.0
    } else if mx == c[0] {
        ((c[1] - c[2]) / d).rem_euclid(6.0)
    } else if mx == c[1] {
        (c[2] - c[0]) / d + 2.0
    } else {
        (c[0] - c[1]) / d + 4.0
    } / 6.0;
    (h, if mx > 0.0 { d / mx } else { 0.0 }, mx)
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h6 = (h.rem_euclid(1.0)) * 6.0;
    let i = h6.floor() as i32;
    let f = h6 - i as f32;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match i {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

fn targets(px: &[[f32; 3]], w: usize, h: usize, cfg: &GlowCfg) -> [[f32; 3]; 4] {
    let h_used = ((h as f32) * 0.95) as usize; // ignore taskbar
    let rows = &px[..h_used * w];
    let mut out = [[0f32; 3]; 4];
    if cfg.single {
        let (c, b) = strip_colour(rows);
        out = [finish_colour(c, b, cfg); 4];
    } else {
        let mut buf = Vec::with_capacity(rows.len() / 4 + h_used);
        for z in 0..4 {
            buf.clear();
            let (x0, x1) = (z * w / 4, (z + 1) * w / 4);
            for y in 0..h_used {
                buf.extend_from_slice(&rows[y * w + x0..y * w + x1]);
            }
            let (c, b) = strip_colour(&buf);
            out[z] = finish_colour(c, b, cfg);
        }
    }
    if cfg.mirror {
        out.reverse();
    }
    out
}

/// The same for a per-key keyboard: each key takes the part of the screen it sits under.
fn key_targets(px: &[[f32; 3]], w: usize, h: usize, cfg: &GlowCfg) -> crate::keyart::Frame {
    let h_used = ((h as f32) * 0.95) as usize;
    if cfg.single {
        let (c, b) = strip_colour(&px[..h_used * w]);
        return [finish_colour(c, b, cfg); crate::keyart::KEYS];
    }
    // a little wider than a key, so neighbours share some of the picture and blend
    let (rx, ry) = (w as f32 / crate::keyart::WIDE * 0.9, h_used as f32 / 6.0 * 0.8);
    let part = |at: f32, r: f32, n: usize| ((at * n as f32 - r).max(0.0) as usize, ((at * n as f32 + r).ceil() as usize).min(n));
    let buf = std::cell::RefCell::new(Vec::new());
    crate::keyart::draw(cfg.mirror, |x, y| {
        let ((x0, x1), (y0, y1)) = (part(x, rx, w), part(y, ry, h_used));
        let mut buf = buf.borrow_mut();
        buf.clear();
        for r in y0..y1 {
            buf.extend_from_slice(&px[r * w + x0..r * w + x1]);
        }
        let (c, b) = strip_colour(&buf);
        finish_colour(c, b, cfg)
    })
}

/// Moves a colour towards its target: quicker the further it is.
fn follow(cur: &mut [f32; 3], goal: &[f32; 3], base: f32) {
    let diff = (0..3).map(|i| (goal[i] - cur[i]).abs()).fold(0.0, f32::max) / 255.0;
    let a = (base + diff * 1.2).clamp(base, 0.9);
    for i in 0..3 {
        cur[i] += (goal[i] - cur[i]) * a;
    }
}

/// Runs until `stop` is set. Writes zone colours to the keyboard and to `shown`.
pub fn run(acer: Arc<Mutex<Option<Acer>>>, cfg: Arc<Mutex<GlowCfg>>, stop: Arc<AtomicBool>, shown: Arc<Mutex<Zones>>, paused: Arc<AtomicBool>) {
    let mut cap: Option<Capturer> = None;
    let mut target = [[0f32; 3]; 4];
    let mut smooth = [[0f32; 3]; 4];
    let mut key_goal = [[0f32; 3]; crate::keyart::KEYS];
    let mut key_now = key_goal;
    let mut sent = [[-999f32; 3]; 4];
    let frame = Duration::from_millis(33);
    let mut last_err_log = Instant::now() - Duration::from_secs(60);
    let mut paused_for = 0u32;
    let mut still = false;
    #[cfg(target_os = "linux")]
    linux::begin();
    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        if paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            sent = [[-999f32; 3]; 4];
            paused_for += 1;
            if paused_for == 25 {
                cap = None; // paused for 5 s: give the GPU device and its memory back
            }
            continue;
        }
        paused_for = 0;
        let c = cfg.lock().unwrap().clone();
        if cap.is_none() {
            match Capturer::new() {
                Ok(k) => {
                    crate::log(&format!("screen capture started ({}x{} sample grid{})", k.small_w, k.small_h, k.how()));
                    cap = Some(k)
                }
                Err(e) => {
                    if last_err_log.elapsed() > Duration::from_secs(30) {
                        crate::log(&format!("screen capture unavailable: {e}"));
                        last_err_log = Instant::now();
                    }
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
            }
        }
        let k = cap.as_mut().unwrap();
        // a still picture, and the colours are there: wait for the next change instead of
        // looking 30 times a second (it comes at once when there is one)
        let wait = if still { 100 } else { 20 };
        let got = k.grab(wait);
        if paused.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
            continue; // meanwhile: the keyboard is someone else's now
        }
        still = matches!(got, Ok(None));
        match got {
            Ok(Some(px)) => {
                target = targets(&px, k.small_w as usize, k.small_h as usize, &c);
                if crate::lights::has_keyboard() {
                    key_goal = key_targets(&px, k.small_w as usize, k.small_h as usize, &c);
                }
            }
            Ok(None) => {}
            Err(_) => {
                cap = None; // display mode change, UAC desktop, etc.
                continue;
            }
        }
        let base = [0.6, 0.35, 0.15][c.reaction.min(2) as usize];
        let mut changed = false;
        for z in 0..4 {
            follow(&mut smooth[z], &target[z], base);
            still &= (0..3).all(|i| (smooth[z][i] - target[z][i]).abs() < 0.5);
        }
        if crate::lights::has_keyboard() {
            for (now, goal) in key_now.iter_mut().zip(&key_goal) {
                follow(now, goal, base);
                still &= (0..3).all(|i| (now[i] - goal[i]).abs() < 0.5);
            }
            crate::fx::send_keys(key_now, 1.0); // the brightness is in the colours already
        }
        // Caps Lock and microphone layers on top
        let out = crate::fx::layers(smooth);
        for z in 0..4 {
            let delta = (0..3).map(|i| (out[z][i] - sent[z][i]).abs()).fold(0.0, f32::max);
            if delta >= 2.5 {
                let rgb = out[z].map(|v| v.round().clamp(0.0, 255.0) as u8);
                if let Some(a) = acer.lock().unwrap().as_ref() {
                    let _ = a.set_zone(z, rgb);
                }
                sent[z] = out[z];
                changed = true;
            }
        }
        if changed {
            *shown.lock().unwrap() = out.map(|c| c.map(|v| v.round().clamp(0.0, 255.0) as u8));
        }
        if let Some(rest) = frame.checked_sub(t0.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}
