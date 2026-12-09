//! Lighting effects Pulse animates itself, besides Screen glow and Audio:
//! - Thermal: the keys show how hot the CPU and GPU are, and breathe with the load
//! - Album art: colours from the cover of what's playing, flowing slowly across the keys

use crate::glow::Zones;
use crate::hw::Acer;
use crate::settings::GlowCfg;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// CPU temp, GPU temp (°C), CPU load, GPU load (%), refreshed by the core every poll.
pub type Readings = Arc<Mutex<[f32; 4]>>;

/// Pulse's heat scale, tuned for LEDs (they wash out pale colours): ice blue, mint, amber, ember, magma.
const HEAT: [[f32; 3]; 5] = [[0.0, 140.0, 255.0], [0.0, 255.0, 120.0], [255.0, 175.0, 0.0], [255.0, 55.0, 0.0], [255.0, 0.0, 70.0]];

fn heat(t: f32, lo: f32, hi: f32) -> [f32; 3] {
    let x = ((t - lo) / (hi - lo).max(5.0)).clamp(0.0, 1.0) * 4.0;
    let i = (x.floor() as usize).min(3);
    let f = x - i as f32;
    let f = f * f * (3.0 - 2.0 * f); // smoothstep: no visible steps between colours
    std::array::from_fn(|k| HEAT[i][k] + (HEAT[i + 1][k] - HEAT[i][k]) * f)
}

fn send(acer: &Mutex<Option<Acer>>, shown: &Mutex<Zones>, zones: [[f32; 3]; 4], sent: &mut [[f32; 3]; 4]) {
    let mut changed = false;
    for z in 0..4 {
        let delta = (0..3).map(|i| (zones[z][i] - sent[z][i]).abs()).fold(0.0, f32::max);
        if delta >= 1.5 {
            let rgb = zones[z].map(|v| v.round().clamp(0.0, 255.0) as u8);
            if let Some(a) = acer.lock().unwrap().as_ref() {
                let _ = a.set_zone(z, rgb);
            }
            sent[z] = zones[z];
            changed = true;
        }
    }
    if changed {
        *shown.lock().unwrap() = zones.map(|c| c.map(|v| v.round().clamp(0.0, 255.0) as u8));
    }
}

pub fn thermal(acer: Arc<Mutex<Option<Acer>>>, cfg: Arc<Mutex<GlowCfg>>, stop: Arc<AtomicBool>, shown: Arc<Mutex<Zones>>, paused: Arc<AtomicBool>, readings: Readings) {
    let mut sent = [[-999f32; 3]; 4];
    let mut eased: Option<[f32; 4]> = None;
    let mut phase = [0f32; 4];
    let mut alarm = 0f32;
    let mut clock = 0f32;
    let mut last = Instant::now();
    let frame = Duration::from_millis(33);
    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        let dt = t0.duration_since(last).as_secs_f32().clamp(0.001, 0.2);
        last = t0;
        if paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            sent = [[-999f32; 3]; 4];
            last = Instant::now();
            continue;
        }
        let g = cfg.lock().unwrap().clone();
        let r = *readings.lock().unwrap();
        // readings arrive every second or two: glide between them
        let e = eased.get_or_insert(r);
        let k = 1.0 - (-dt / 1.2).exp();
        for i in 0..4 {
            e[i] += (r[i] - e[i]) * k;
        }
        let (lo, hi) = (g.thermal_lo as f32, (g.thermal_hi as f32).max(g.thermal_lo as f32 + 10.0));
        let (ct, gt, cl, gl) = (e[0], e[1], e[2], e[3]);
        // each zone's temperature and load: a gradient from CPU (left) to GPU (right), or the hotter chip everywhere
        let (temps, loads): ([f32; 4], [f32; 4]) = if g.thermal_mode == 1 {
            ([ct.max(gt); 4], [cl.max(gl); 4])
        } else {
            (std::array::from_fn(|z| ct + (gt - ct) * z as f32 / 3.0), std::array::from_fn(|z| cl + (gl - cl) * z as f32 / 3.0))
        };
        // past the hot point the keys pulse quickly, so it's noticed from the corner of an eye
        let over = temps.iter().cloned().fold(0.0, f32::max) >= hi + 2.0;
        alarm += ((if over { 1.0 } else { 0.0 }) - alarm) * (1.0 - (-dt * 3.0).exp());
        let bright = g.brightness as f32 / 100.0;
        clock += dt;
        let mut zones = [[0f32; 3]; 4];
        for z in 0..4 {
            // breathing: slow and deep at rest, quicker and shallower as the load climbs
            let hz = 0.18 + loads[z].clamp(0.0, 100.0) / 100.0 * 0.9;
            phase[z] = (phase[z] + dt * hz * std::f32::consts::TAU) % std::f32::consts::TAU;
            let ripple = z as f32 * 0.55;
            let depth = 0.30 - loads[z].clamp(0.0, 100.0) / 100.0 * 0.12;
            let mut v = if g.thermal_breathe { 1.0 - depth * (0.5 + 0.5 * (phase[0] - ripple).sin()) } else { 1.0 };
            let mut c = heat(temps[z], lo, hi);
            if alarm > 0.01 {
                let p = 0.5 + 0.5 * (clock * 2.2 * std::f32::consts::TAU - z as f32 * 0.8).sin();
                let flash = [255.0, 40.0 + 120.0 * p, 80.0 + 100.0 * p];
                for i in 0..3 {
                    c[i] = c[i] * (1.0 - alarm) + flash[i] * alarm;
                }
                v = v * (1.0 - alarm) + (0.55 + 0.45 * p) * alarm;
            }
            zones[z] = c.map(|x| x * v * bright);
        }
        if g.mirror {
            zones.reverse();
        }
        send(&acer, &shown, zones, &mut sent);
        if let Some(rest) = frame.checked_sub(t0.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

pub fn album(acer: Arc<Mutex<Option<Acer>>>, cfg: Arc<Mutex<GlowCfg>>, stop: Arc<AtomicBool>, shown: Arc<Mutex<Zones>>, paused: Arc<AtomicBool>) {
    let mut sent = [[-999f32; 3]; 4];
    let mut cur: Option<[[f32; 3]; 4]> = None; // palette as shown, crossfading to a new cover
    let mut dim = 1f32;
    let started = Instant::now();
    let mut last = Instant::now();
    let frame = Duration::from_millis(40);
    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        let dt = t0.duration_since(last).as_secs_f32().clamp(0.001, 0.2);
        last = t0;
        if paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            sent = [[-999f32; 3]; 4];
            last = Instant::now();
            continue;
        }
        let g = cfg.lock().unwrap().clone();
        let now = crate::media::now();
        let target: [[f32; 3]; 4] = now
            .palette
            .map(|p| p.map(|c| c.map(|v| v as f32)))
            .unwrap_or([[255.0, 40.0, 110.0], [0.0, 170.0, 255.0], [140.0, 60.0, 255.0], [0.0, 220.0, 200.0]]);
        let pal = cur.get_or_insert(target);
        let k = 1.0 - (-dt / 1.5).exp(); // a new cover fades in over a couple of seconds
        for z in 0..4 {
            for i in 0..3 {
                pal[z][i] += (target[z][i] - pal[z][i]) * k;
            }
        }
        // paused or nothing playing: settle to a calmer glow
        let want = if now.playing { 1.0 } else { 0.45 };
        dim += (want - dim) * (1.0 - (-dt * 1.2).exp());
        // the colours drift one zone along every eight seconds, blending smoothly
        let p = started.elapsed().as_secs_f32() / 8.0;
        let (step, f) = (p.floor() as usize, p.fract());
        let f = f * f * (3.0 - 2.0 * f);
        let bright = g.brightness as f32 / 100.0;
        let mut zones = [[0f32; 3]; 4];
        for z in 0..4 {
            let a = pal[(z + step) % 4];
            let b = pal[(z + step + 1) % 4];
            let wave = 0.88 + 0.12 * (started.elapsed().as_secs_f32() * 0.8 + z as f32 * 0.9).sin();
            zones[z] = std::array::from_fn(|i| (a[i] + (b[i] - a[i]) * f) * dim * wave * bright);
        }
        if g.mirror {
            zones.reverse();
        }
        send(&acer, &shown, zones, &mut sent);
        if let Some(rest) = frame.checked_sub(t0.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}
