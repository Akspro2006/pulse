//! Pulse's effects drawn key by key, for keyboards where every key has its own light.
//!
//! fx.rs, glow.rs and audio.rs work out what an effect shows (loads, beats, palettes) once,
//! and draw it as four zones on most laptops. On a per-key keyboard the same moment is drawn
//! here at each key's real place, so a meter ends at a key, flames rise and rings spread in
//! two directions. Places: x 0 (left) to 1, y 0 (top row) to 1.

use crate::fx::{hsv, mix, scale};
use crate::keymap::{Scan, picture};
use std::sync::OnceLock;

pub type Rgb = [f32; 3];
/// The keys of the window's picture, in its order.
pub const KEYS: usize = 100;
pub type Frame = [Rgb; KEYS];

pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub zone: usize,
    pub scan: Scan,
}

/// Width and height of the picture, in key widths
pub const WIDE: f32 = 19.25;
const HIGH: f32 = 5.8;

pub fn spots() -> &'static [Spot] {
    static SPOTS: OnceLock<Vec<Spot>> = OnceLock::new();
    SPOTS.get_or_init(|| picture().iter().map(|k| Spot { x: (k.x + k.w / 2.0) / WIDE, y: (k.y + k.h / 2.0) / HIGH, zone: k.zone, scan: k.scan }).collect())
}

/// One colour for each key from its place.
pub fn draw(mirror: bool, f: impl Fn(f32, f32) -> Rgb) -> Frame {
    let s = spots();
    std::array::from_fn(|i| f(if mirror { 1.0 - s[i].x } else { s[i].x }, s[i].y))
}

/// The average colour of each quarter of the keyboard.
pub fn quarters(f: &Frame) -> [Rgb; 4] {
    let mut sum = [([0f32; 3], 0f32); 4];
    for (s, c) in spots().iter().zip(f) {
        let (z, n) = &mut sum[s.zone];
        *z = std::array::from_fn(|i| z[i] + c[i]);
        *n += 1.0;
    }
    sum.map(|(c, n)| c.map(|v| v / n.max(1.0)))
}

/// Caps Lock lights its own key; a muted microphone the keys at the top right.
pub fn layers(caps: bool, mic: Option<Rgb>) -> Vec<(usize, Rgb)> {
    let mut v = Vec::new();
    for (i, s) in spots().iter().enumerate() {
        if caps && s.scan == 0x3A {
            v.push((i, [235.0, 240.0, 255.0]));
        }
        // F11, F12, Print, Del and the four above the number pad
        if let Some(c) = mic.filter(|_| (11..19).contains(&i)) {
            v.push((i, c));
        }
    }
    v
}

// ---------------------------------------------------------------------- tools
fn smooth(f: f32) -> f32 {
    let f = f.clamp(0.0, 1.0);
    f * f * (3.0 - 2.0 * f)
}

/// Four colours in a row, read at x 0..1.
pub fn along(c: &[Rgb; 4], x: f32) -> Rgb {
    let p = (x * 4.0 - 0.5).clamp(0.0, 3.0);
    let i = (p as usize).min(2);
    mix(c[i], c[i + 1], p - i as f32)
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 13;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Smooth noise, 0..1.
fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(x - ix), smooth(y - iy));
    let (ix, iy) = (ix as i32, iy as i32);
    let row = |j: i32| hash(ix, iy + j) * (1.0 - fx) + hash(ix + 1, iy + j) * fx;
    row(0) * (1.0 - fy) + row(1) * fy
}

const WHITE: Rgb = [255.0; 3];

// ---------------------------------------------------------------------- the effects
/// Four colours flowing across the keys at a slight slant. `pos`: how far, in colours.
pub fn flow(mirror: bool, pal: &[Rgb; 4], pos: f32, clock: f32) -> Frame {
    draw(mirror, |x, y| {
        let p = (x * 3.2 + y * 0.6 + pos).rem_euclid(4.0);
        let i = (p as usize).min(3);
        let c = mix(pal[i], pal[(i + 1) % 4], smooth(p - i as f32));
        scale(c, 0.88 + 0.12 * (clock * 0.8 + x * 5.0 - y * 1.6).sin())
    })
}

/// A bar from the left that ends at a key, with a white mark at the peak.
pub fn meter(mirror: bool, level: f32, peak: f32, c: Rgb) -> Frame {
    draw(mirror, |x, _| {
        let lit = smooth((level - x) * WIDE + 0.5);
        // brighter towards the end of the bar, so the level is easy to read
        let body = scale(c, 0.55 + 0.45 * (1.0 - (level - x).max(0.0) * 1.6).clamp(0.0, 1.0));
        let c = mix(scale(c, 0.05), body, lit);
        let mark = if peak > 0.03 { smooth(1.3 - (x - peak.min(0.97)).abs() * WIDE) } else { 0.0 };
        mix(c, WHITE, mark * 0.75)
    })
}

/// `flow`: how far the charging light is, 0..1 of the lit part; `flash`: just plugged in.
pub fn battery(mirror: bool, level: f32, c: Rgb, flow: Option<f32>, flash: f32) -> Frame {
    draw(mirror, |x, y| {
        let lit = smooth((level - x) * WIDE + 0.5);
        let mut k = mix(scale(c, 0.05), scale(c, 0.85 + 0.15 * (x / level.max(0.05)).min(1.0)), lit);
        if let Some(f) = flow {
            // a comet in the shape of an arrow, running up to the level
            let behind = f * (level + 0.3) - x - (y - 0.5).abs() * 0.10;
            let b = if behind >= 0.0 { (-behind * 9.0).exp() } else { (behind * 40.0).exp() };
            k = mix(k, WHITE, b * 0.6 * lit);
        }
        mix(k, [60.0, 255.0, 120.0], flash)
    })
}

/// Curtains of light. `t`: time, already at the chosen speed.
pub fn aurora(mirror: bool, pal: &[Rgb; 3], t: f32) -> Frame {
    draw(mirror, |x, y| {
        // the curtains sway: lower rows lag behind the top ones
        let z = x * 4.0 + 0.45 * (y * 2.4 - t * 0.6).sin() + 0.2 * (y * 4.1 + t * 0.35).sin();
        let u = 0.5 + 0.27 * (t * 0.23 + z * 0.8).sin() + 0.18 * (t * 0.37 - z * 1.3 + 1.3).sin() + 0.10 * (t * 0.71 + z * 2.6 + y).sin();
        let p = u.clamp(0.0, 1.0) * 2.0;
        let i = (p as usize).min(1);
        let c = mix(pal[i], pal[i + 1], smooth(p - i as f32));
        let ray = 0.5 + 0.5 * (t * 0.5 + z * 2.3).sin();
        scale(c, 0.22 + 0.78 * smooth(ray) * (1.0 - 0.3 * y))
    })
}

/// Flames from the bottom row up. `t`: time, faster when it burns harder; `power` 0..1.
pub fn fire(mirror: bool, t: f32, power: f32) -> Frame {
    draw(mirror, |x, y| {
        let up = 1.0 - y;
        let tongue = noise(x * 9.0 + 3.0, t * 1.1);
        let height = 0.30 + 0.35 * power + 0.75 * (tongue - 0.35);
        let lick = noise(x * 13.0, y * 3.2 + t * 2.6) - 0.5;
        let i = ((height - up) * 1.5 + 0.45 + lick * 0.75).clamp(0.0, 1.0);
        let c = if i < 0.35 {
            mix([22.0, 0.0, 0.0], [190.0, 14.0, 0.0], i / 0.35)
        } else if i < 0.7 {
            mix([190.0, 14.0, 0.0], [255.0, 85.0, 0.0], (i - 0.35) / 0.35)
        } else {
            mix([255.0, 85.0, 0.0], [255.0, 185.0, 40.0], (i - 0.7) / 0.3)
        };
        scale(c, 0.9 + 0.1 * power)
    })
}

/// Streaks of air, each row with its own, at `chase` (0..5, once round).
pub fn airflow(mirror: bool, c: Rgb, chase: f32) -> Frame {
    draw(mirror, |x, y| {
        let row = (y * 6.0) as i32;
        let behind = (chase - x * 5.0 + hash(row, 7) * 2.5).rem_euclid(2.5);
        let b = (-behind * 2.4).exp();
        // the head of a streak is nearly white
        mix(scale(c, 0.05 + 0.95 * b), WHITE, (b - 0.75).max(0.0) * 1.2)
    })
}

/// A new colour sweeping in at a slant. `sweep`: 0..1.
pub fn sweep(mirror: bool, from: Rgb, to: Rgb, sweep: f32) -> Frame {
    draw(mirror, |x, y| {
        let d = sweep * 1.5 - (x + (1.0 - y) * 0.25);
        let c = mix(from, to, smooth(d * 8.0 + 0.5));
        let edge = if sweep < 1.0 { (-(d * 14.0) * (d * 14.0)).exp() } else { 0.0 };
        mix(c, WHITE, edge * 0.8)
    })
}

/// The day's colour, with the sun's place over the keys by day and a few stars at night.
pub fn daylight(mirror: bool, c: Rgb, hour: f32, clock: f32) -> Frame {
    let day = (hour - 6.0) / 13.0;
    draw(mirror, |x, y| {
        if (0.0..=1.0).contains(&day) {
            let (dx, dy) = ((x - day) * WIDE, (y - (0.95 - 0.85 * (day * std::f32::consts::PI).sin())) * HIGH);
            let sun = (-(dx * dx + dy * dy) / 7.0).exp();
            mix(scale(c, 0.62), mix(c, WHITE, 0.15), sun)
        } else {
            let h = hash((x * 400.0) as i32, (y * 60.0) as i32);
            let star = if h > 0.86 { (0.5 + 0.5 * (clock * (0.4 + h * 0.5) + h * 90.0).sin()).powi(3) } else { 0.0 };
            scale(c, 0.8 + 1.3 * star).map(|v| v.min(255.0))
        }
    })
}

/// Warmer towards the hotter chip and the lower rows, with a slanted breath.
pub struct Thermal {
    /// temperature on the left and right, and the scale's ends
    pub temps: (f32, f32),
    pub range: (f32, f32),
    pub loads: (f32, f32),
    pub breathe: Option<f32>,
    pub alarm: f32,
    pub clock: f32,
}

pub fn thermal(mirror: bool, h: &Thermal) -> Frame {
    draw(mirror, |x, y| {
        let t = h.temps.0 + (h.temps.1 - h.temps.0) * smooth(x) + (y - 0.5) * (h.range.1 - h.range.0) * 0.10;
        let load = (h.loads.0 + (h.loads.1 - h.loads.0) * x).clamp(0.0, 100.0) / 100.0;
        let mut v = h.breathe.map_or(1.0, |p| 1.0 - (0.34 - load * 0.12) * (0.5 + 0.5 * (p - x * 2.2 + y * 1.1).sin()));
        let mut c = crate::fx::heat(t, h.range.0, h.range.1);
        if h.alarm > 0.01 {
            let p = 0.5 + 0.5 * (h.clock * 2.2 * std::f32::consts::TAU - x * 3.2).sin();
            c = mix(c, [255.0, 40.0 + 120.0 * p, 80.0 + 100.0 * p], h.alarm);
            v = v * (1.0 - h.alarm) + (0.55 + 0.45 * p) * h.alarm;
        }
        scale(c, v)
    })
}

/// A ring from a key press.
pub struct Ring {
    pub x: f32,
    pub y: f32,
    pub age: f32,
    pub hue: f32,
}

/// Rings running outwards over a resting glow. `spread`: quarters of the keyboard a second.
pub fn rings(mirror: bool, rings: &[Ring], rest: Rgb, spread: f32) -> Frame {
    draw(mirror, |x, y| {
        let mut k = rest;
        for r in rings {
            let d = ((x - r.x) * (x - r.x) * 16.0 + (y - r.y) * (y - r.y) * 1.45).sqrt();
            let out = d - r.age * spread;
            let ring = (-(out * out) / 0.07).exp() * (-r.age * 1.6).exp();
            let hit = (-(d * d) / 0.06).exp() * (-r.age * 5.0).exp();
            let b = (ring + hit).min(1.0);
            if b > 0.01 {
                let c = hsv(r.hue + d * 38.0, 0.95, 1.0);
                k = std::array::from_fn(|i| k[i] + c[i] * b);
            }
        }
        k.map(|v| v.min(255.0))
    })
}

/// An equaliser: bass left, treble right, a mark falling behind each peak.
pub fn equaliser(mirror: bool, levels: &[f32], peaks: &[f32], base: &[Rgb; 4], beat: f32) -> Frame {
    let at = |v: &[f32], x: f32| {
        let p = (x * v.len() as f32 - 0.5).clamp(0.0, v.len() as f32 - 1.0);
        let i = (p as usize).min(v.len() - 2);
        v[i] + (v[i + 1] - v[i]) * (p - i as f32)
    };
    draw(mirror, |x, y| {
        let up = 1.0 - y;
        let c = along(base, x);
        let lit = smooth((at(levels, x) * 1.08 - up) * 6.0 + 0.5);
        // whiter towards the top and on a beat
        let bar = mix(scale(c, 0.65 + 0.35 * up), WHITE, (up * up * 0.35 + beat * 0.25).min(0.6));
        let k = mix(scale(c, 0.05 + 0.10 * beat), bar, lit);
        let p = at(peaks, x) * 1.08;
        let cap = if p > 0.12 { smooth(1.0 - (p - up).abs() * 6.0) * 0.55 } else { 0.0 };
        mix(k, WHITE, cap)
    })
}

/// Waves from the middle outwards; `history`: how strong it was, newest first.
pub fn pulse(mirror: bool, history: &[f32], c: Rgb) -> Frame {
    draw(mirror, |x, y| {
        let (dx, dy) = ((x - 0.5) * 2.0, (y - 0.5) * 0.6);
        let p = ((dx * dx + dy * dy).sqrt() * (history.len() - 1) as f32).min(history.len() as f32 - 1.01);
        let i = p as usize;
        let v = history[i] + (history[i + 1] - history[i]) * (p - i as f32);
        scale(c, 0.04 + 0.96 * v)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every effect at one moment.
    fn all(t: f32) -> Vec<(&'static str, Frame)> {
        let pal = [[255.0, 40.0, 140.0], [120.0, 60.0, 255.0], [0.0, 170.0, 255.0], [255.0, 150.0, 40.0]];
        let base = [[255.0, 40.0, 60.0], [255.0, 150.0, 30.0], [50.0, 210.0, 255.0], [150.0, 64.0, 255.0]];
        let bands: Vec<f32> = (0..16).map(|i| (0.5 + 0.5 * (t * 5.0 + i as f32 * 1.3).sin()) * (1.0 - i as f32 / 30.0)).collect();
        let peaks: Vec<f32> = bands.iter().map(|b| (b + 0.2).min(1.0)).collect();
        let hist: Vec<f32> = (0..12).map(|i| (0.5 + 0.5 * (t * 6.0 - i as f32 * 0.8).sin()).powi(2)).collect();
        let ring = |x, y, born: f32, hue| Ring { x, y, age: (t - born).max(0.0), hue };
        let heat = Thermal { temps: (82.0, 58.0), range: (45.0, 90.0), loads: (80.0, 30.0), breathe: Some(t * 3.0), alarm: 0.0, clock: t };
        vec![
            ("flow", flow(false, &pal, t, t)),
            ("meter", meter(false, 0.62, 0.8, crate::fx::heat(70.0, 45.0, 90.0))),
            ("battery", battery(false, 0.7, [30.0, 255.0, 80.0], Some(t.fract()), 0.0)),
            ("aurora", aurora(false, &[[0.0, 255.0, 140.0], [0.0, 160.0, 255.0], [150.0, 40.0, 255.0]], t * 2.0)),
            ("fire", fire(false, t, 0.5)),
            ("airflow", airflow(false, [63.0, 208.0, 255.0], (t * 2.0) % 5.0)),
            ("sweep", sweep(false, [63.0, 208.0, 255.0], [255.0, 90.0, 60.0], (t / 2.0).fract())),
            ("day", daylight(false, [255.0, 210.0, 160.0], 9.0 + t, t)),
            ("night", daylight(false, [56.0, 18.0, 5.0], 23.0, t * 3.0)),
            ("thermal", thermal(false, &heat)),
            ("typing", rings(false, &[ring(0.13, 0.4, 0.0, 200.0), ring(0.66, 0.6, 0.15, 320.0)], [12.0, 4.0, 14.0], 9.0)),
            ("equaliser", equaliser(false, &bands, &peaks, &base, 0.0)),
            ("pulse", pulse(false, &hist, [255.0, 60.0, 90.0])),
        ]
    }

    #[test]
    fn colours_stay_in_range() {
        assert_eq!(spots().len(), KEYS);
        for i in 0..150 {
            for (name, f) in all(i as f32 * 0.17) {
                assert!(f.iter().flatten().all(|v| v.is_finite() && (-0.01..=255.5).contains(v)), "{name} {i}");
            }
        }
    }

    #[test]
    fn a_meter_ends_where_it_should() {
        let lit = |level: f32| meter(false, level, 0.0, WHITE).iter().filter(|c| c[0] > 100.0).count();
        assert_eq!(lit(-0.1), 0);
        assert_eq!(lit(1.1), KEYS);
        let half = lit(0.5);
        assert!((40..60).contains(&half), "{half}");
        // mirrored: it grows from the right
        let m = meter(true, 0.2, 0.0, WHITE);
        assert!(m[0][0] < 20.0 && m[KEYS - 1][0] > 100.0);
    }

    /// The 4-zone keyboards are drawn by fx.rs; this is only about cost: a frame must be cheap.
    #[test]
    fn a_frame_is_quick() {
        let t0 = std::time::Instant::now();
        for i in 0..20 {
            std::hint::black_box(all(i as f32 * 0.1));
        }
        // 13 effects x 20 frames, unoptimised build; one 33 ms frame draws one of them
        assert!(t0.elapsed().as_millis() < 2600, "{:?}", t0.elapsed());
    }

    #[test]
    fn layers_touch_only_their_keys() {
        assert_eq!(layers(true, None).len(), 1);
        assert_eq!(layers(false, Some(WHITE)).len(), 8);
        assert!(layers(false, None).is_empty());
    }

    /// `PULSE_ART=out.ppm cargo test keyart`: a picture of every effect at five moments.
    #[test]
    fn picture_of_all() {
        let Some(path) = std::env::var_os("PULSE_ART") else { return };
        let (kw, gap, cols) = (16usize, 14usize, 5usize);
        let (w, h) = ((WIDE * kw as f32) as usize + gap, (HIGH * kw as f32) as usize + gap);
        let n = all(0.0).len();
        let mut px = vec![[10u8, 14, 24]; w * cols * h * n];
        for c in 0..cols {
            for (r, (_, f)) in all(0.12 + c as f32 * 0.17).iter().enumerate() {
                for (k, col) in picture().iter().zip(f) {
                    for y in (k.y * 16.0) as usize + 1..((k.y + k.h) * 16.0) as usize - 1 {
                        for x in (k.x * 16.0) as usize + 1..((k.x + k.w) * 16.0) as usize - 1 {
                            px[(r * h + y) * w * cols + c * w + x] = col.map(|v| v as u8);
                        }
                    }
                }
            }
        }
        let mut out = format!("P6 {} {} 255\n", w * cols, h * n).into_bytes();
        out.extend(px.iter().flatten());
        std::fs::write(path, out).unwrap();
    }
}
