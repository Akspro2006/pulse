//! Audio lighting: the keyboard follows the sound playing on the speakers.
//!
//! The sound comes from a loopback of the default output (Windows: WASAPI, audio/win.rs;
//! Linux: PipeWire / PulseAudio, audio/linux.rs): the same mix you hear, never the
//! microphone. Samples are reduced to four band levels on the spot and dropped; nothing
//! is recorded or stored. Bass drives the left zone, treble the right.

use crate::glow::Zones;
use crate::hw::Acer;
use crate::settings::GlowCfg;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod win;
#[cfg(windows)]
use win::Capture;
#[cfg(windows)]
pub use win::{mic_muted, mute_mic};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::Capture;
#[cfg(target_os = "linux")]
pub use linux::{ask_volume, mic_muted, mute_mic, speaker};

/// One-pole low-pass filter.
#[derive(Clone, Copy, Default)]
struct Lp {
    a: f32,
    y: f32,
}

impl Lp {
    fn new(hz: f32, rate: f32) -> Self {
        Lp { a: 1.0 - (-2.0 * std::f32::consts::PI * hz / rate).exp(), y: 0.0 }
    }
    fn step(&mut self, x: f32) -> f32 {
        self.y += self.a * (x - self.y);
        self.y
    }
}

/// Follows the level of one band: adapts to how loud the music is, so quiet songs still move the keys.
#[derive(Clone, Copy)]
struct Band {
    peak: f32,
    floor: f32,
    level: f32,
}

impl Band {
    fn new() -> Self {
        Band { peak: 0.02, floor: 0.0, level: 0.0 }
    }
    /// `rms` this frame -> 0..1, with fast attack and an eased release.
    fn step(&mut self, rms: f32, dt: f32, gain: f32) -> f32 {
        // the peak falls back over ~6 s, the noise floor creeps up slowly and drops at once
        self.peak = (self.peak * (-dt / 6.0).exp()).max(rms).max(0.003);
        self.floor = if rms < self.floor { rms } else { self.floor + (rms - self.floor) * (1.0 - (-dt / 8.0).exp()) };
        let span = (self.peak - self.floor).max(0.002);
        let target = (((rms - self.floor) / span) * gain).clamp(0.0, 1.0).powf(1.6);
        let rel = 1.0 - (-dt * 7.0).exp();
        self.level = if target > self.level { self.level + (target - self.level) * 0.85 } else { self.level + (target - self.level) * rel };
        self.level
    }
}

/// Bands of the equaliser on per-key keyboards
const EQ: usize = 16;

/// Lets one band through (a two-pole band-pass).
#[derive(Clone, Copy, Default)]
struct Bp {
    b: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Bp {
    fn new(hz: f32, rate: f32) -> Self {
        let w = 2.0 * std::f32::consts::PI * (hz / rate).min(0.45);
        let alpha = w.sin() / (2.0 * 2.6);
        let a0 = 1.0 + alpha;
        Bp { b: alpha / a0, a1: -2.0 * w.cos() / a0, a2: (1.0 - alpha) / a0, ..Default::default() }
    }
    fn step(&mut self, x: f32) -> f32 {
        let y = self.b * (x - self.x2) - self.a1 * self.y1 - self.a2 * self.y2;
        (self.x2, self.x1, self.y2, self.y1) = (self.x1, x, self.y1, y);
        y
    }
}

/// From 50 Hz to 12 kHz, evenly to the ear.
fn eq_bank(rate: f32) -> [Bp; EQ] {
    std::array::from_fn(|i| Bp::new(50.0 * 240f32.powf(i as f32 / (EQ - 1) as f32), rate))
}

fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    crate::glow::hsv_to_rgb(h.rem_euclid(1.0), s, v).map(|c| c * 255.0)
}

// ---------------------------------------------------------------------- for the light bar and logo
static HEARD: Mutex<crate::barart::Sound> = Mutex::new(crate::barart::Sound { bands: [0.0; 4], beat: 0.0 });

/// The sound playing now, while `listen` is on.
pub fn heard() -> crate::barart::Sound {
    *HEARD.lock().unwrap()
}

/// Starts or stops listening for the light bar and logo, whatever the keyboard shows. Only
/// how loud each band is gets kept, and only until the next moment.
pub fn listen(on: bool) {
    static STOP: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
    let mut s = STOP.lock().unwrap();
    if on == s.is_some() {
        return;
    }
    if let Some(stop) = s.take() {
        stop.store(true, Ordering::Relaxed);
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    *s = Some(stop.clone());
    let _ = std::thread::Builder::new().name("listen".into()).spawn(move || listener(&stop));
}

fn listener(stop: &AtomicBool) {
    let mut cap: Option<Capture> = None;
    let mut filt = [Lp::default(); 3];
    let mut bands = [Band::new(); 4];
    let (mut bass_avg, mut beat, mut since_beat) = (0f32, 0f32, 1f32);
    let mut last_packet = Instant::now();
    let mut last = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(30));
        let dt = last.elapsed().as_secs_f32().clamp(0.001, 0.2);
        last = Instant::now();
        let Some(c) = &mut cap else {
            match Capture::open() {
                Ok(c) => {
                    filt = [Lp::new(150.0, c.rate), Lp::new(800.0, c.rate), Lp::new(3000.0, c.rate)];
                    last_packet = Instant::now();
                    cap = Some(c);
                }
                // no sound device for now: look again in a while
                Err(_) => (0..20).for_each(|_| if !stop.load(Ordering::Relaxed) { std::thread::sleep(Duration::from_millis(100)) }),
            }
            continue;
        };
        let (mut energy, mut n) = ([0f32; 4], 0usize);
        let got = c.read(&mut |x| {
            let (a, b, d) = (filt[0].step(x), filt[1].step(x), filt[2].step(x));
            for (e, v) in energy.iter_mut().zip([a, b - a, d - b, x - d]) {
                *e += v * v;
            }
            n += 1;
        });
        if got == Ok(true) {
            last_packet = Instant::now();
        }
        if got.is_err() || last_packet.elapsed() > Duration::from_secs(10) {
            cap = None;
        }
        let rms = energy.map(|e| if n > 0 { (e / n as f32).sqrt() } else { 0.0 });
        let lv: [f32; 4] = std::array::from_fn(|j| bands[j].step(rms[j], dt, 1.0));
        let e_bass = rms[0] * rms[0];
        since_beat += dt;
        if bass_avg > 1e-7 && e_bass > bass_avg * 1.9 && since_beat > 0.18 && lv[0] > 0.35 {
            beat = 1.0;
            since_beat = 0.0;
        }
        bass_avg += (e_bass - bass_avg) * (1.0 - (-dt / 1.2).exp());
        beat *= (-dt * 5.0).exp();
        // stopped meanwhile: what follows is not ours to write
        if !stop.load(Ordering::Relaxed) {
            *HEARD.lock().unwrap() = crate::barart::Sound { bands: lv, beat };
        }
    }
    *HEARD.lock().unwrap() = Default::default();
}

pub fn run(acer: Arc<Mutex<Option<Acer>>>, cfg: Arc<Mutex<GlowCfg>>, stop: Arc<AtomicBool>, shown: Arc<Mutex<Zones>>, paused: Arc<AtomicBool>) {
    let mut cap: Option<Capture> = None;
    let mut filt = [Lp::default(); 3];
    let mut bands = [Band::new(); 4];
    let mut whole = Band::new();
    let mut eq = [Bp::default(); EQ];
    let mut eq_bands = [Band::new(); EQ];
    let mut eq_peaks = [0f32; EQ];
    let mut bass_avg = 0f32; // slow average of bass energy, for beats
    let mut beat = 0f32; // 1 on a beat, fading
    let mut since_beat = 1f32;
    let mut quiet_for = 10f32; // seconds without sound
    let mut idle_mix = 1f32; // 1 = showing the idle glow
    let mut ripple = [0f32; 12]; // recent whole-keyboard intensity, for the pulse style's ripple
    let mut sent = [[-999f32; 3]; 4];
    let mut last_packet = Instant::now();
    let mut last_err_log = Instant::now() - Duration::from_secs(60);
    let started = Instant::now();
    let mut last = Instant::now();
    let frame = Duration::from_millis(25);
    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        let dt = t0.duration_since(last).as_secs_f32().clamp(0.001, 0.2);
        last = t0;
        let t = started.elapsed().as_secs_f32();
        if paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            sent = [[-999f32; 3]; 4];
            last = Instant::now();
            continue;
        }
        if cap.is_none() {
            match Capture::open() {
                Ok(c) => {
                    filt = [Lp::new(150.0, c.rate), Lp::new(800.0, c.rate), Lp::new(3000.0, c.rate)];
                    eq = eq_bank(c.rate);
                    last_packet = Instant::now();
                    cap = Some(c);
                }
                Err(e) => {
                    if last_err_log.elapsed() > Duration::from_secs(30) {
                        crate::log(&format!("audio capture unavailable: {e}"));
                        last_err_log = Instant::now();
                    }
                    std::thread::sleep(Duration::from_millis(1000));
                    continue;
                }
            }
        }
        // read everything that arrived since the last frame into band energies
        let mut energy = [0f32; 4];
        let mut n = 0usize;
        let per_key = crate::lights::has_keyboard();
        let mut eq_energy = [0f32; EQ];
        let mut failed = false;
        if let Some(c) = &mut cap {
            let got = c.read(&mut |x| {
                let l1 = filt[0].step(x);
                let l2 = filt[1].step(x);
                let l3 = filt[2].step(x);
                let b = [l1, l2 - l1, l3 - l2, x - l3];
                for j in 0..4 {
                    energy[j] += b[j] * b[j];
                }
                if per_key {
                    for (e, f) in eq_energy.iter_mut().zip(&mut eq) {
                        let y = f.step(x);
                        *e += y * y;
                    }
                }
                n += 1;
            });
            match got {
                Ok(true) => last_packet = Instant::now(),
                Ok(false) => {}
                Err(()) => failed = true,
            }
        }
        // the default device changed (headphones plugged in) or the stream broke: reopen
        if failed || last_packet.elapsed() > Duration::from_secs(10) {
            cap = None;
            last_packet = Instant::now();
        }

        let g = cfg.lock().unwrap().clone();
        let bright = g.brightness as f32 / 100.0;
        let gain = [0.75, 1.0, 1.4][g.audio_sens.min(2) as usize];
        let rms: [f32; 4] = std::array::from_fn(|j| if n > 0 { (energy[j] / n as f32).sqrt() } else { 0.0 });
        let total = rms.iter().map(|v| v * v).sum::<f32>().sqrt();
        let lv: [f32; 4] = std::array::from_fn(|j| bands[j].step(rms[j], dt, gain));
        let loud = whole.step(total, dt, gain);

        // beats: bass energy well above its recent average
        let e_bass = rms[0] * rms[0];
        since_beat += dt;
        if bass_avg > 1e-7 && e_bass > bass_avg * (2.2 - 0.3 * g.audio_sens as f32) && since_beat > 0.18 && lv[0] > 0.35 {
            beat = 1.0;
            since_beat = 0.0;
        }
        bass_avg += (e_bass - bass_avg) * (1.0 - (-dt / 1.2).exp());
        beat *= (-dt * 7.0).exp();

        // quiet: ease into a soft idle glow instead of dropping to black
        if total < 0.0015 { quiet_for += dt } else { quiet_for = 0.0 }
        let want_idle = if g.audio_idle && quiet_for > 1.5 { 1.0 } else { 0.0 };
        idle_mix += (want_idle - idle_mix) * (1.0 - (-dt * 1.5).exp());

        // base colours: shifting slowly so a long song doesn't sit on one look
        let drift = 0.035 * (t / 14.0).sin();
        let album = if g.audio_style == 2 { crate::media::palette() } else { None };
        let base: [[f32; 3]; 4] = match album {
            Some(p) => p.map(|c| c.map(|v| v as f32)),
            None => [hsv(0.965 + drift, 0.85, 1.0), hsv(0.085 + drift, 0.9, 1.0), hsv(0.54 + drift, 0.8, 1.0), hsv(0.75 + drift, 0.75, 1.0)],
        };

        let mut keys = None;
        let mut zones = [[0f32; 3]; 4];
        match g.audio_style {
            1 => {
                // pulse: the whole keyboard breathes with the music, beats ripple left to right
                ripple.rotate_right(1);
                ripple[0] = (loud * 0.65 + beat * 0.6).min(1.0);
                // colour follows where the sound sits: bass-heavy warm, bright treble cool
                let tilt = (lv[2] + lv[3]) / (lv[0] + lv[1] + lv[2] + lv[3] + 0.05);
                let col = hsv(0.98 - tilt * 0.45 + drift, 0.85 - beat * 0.35, 1.0);
                for z in 0..4 {
                    let v = ripple[(z * 3).min(ripple.len() - 1)];
                    zones[z] = col.map(|c| c * (0.05 + 0.95 * v));
                }
                keys = per_key.then(|| crate::keyart::pulse(g.mirror, &ripple, col));
            }
            _ => {
                // spectrum: bass left, treble right; a beat lifts the whole keyboard towards white
                for z in 0..4 {
                    let v = 0.05 + 0.95 * lv[z];
                    zones[z] = std::array::from_fn(|i| (base[z][i] * v + 255.0 * beat * 0.22 * v).min(255.0));
                }
                if per_key {
                    let levels: [f32; EQ] = std::array::from_fn(|i| eq_bands[i].step(if n > 0 { (eq_energy[i] / n as f32).sqrt() } else { 0.0 }, dt, gain));
                    for (p, l) in eq_peaks.iter_mut().zip(&levels) {
                        *p = (*p - dt * 0.7).max(*l);
                    }
                    keys = Some(crate::keyart::equaliser(g.mirror, &levels, &eq_peaks, &base, beat));
                }
            }
        }
        if idle_mix > 0.01 {
            // idle: the palette breathes slowly at low brightness, each zone a little apart
            for z in 0..4 {
                let br = 0.10 + 0.08 * (t * 0.9 + z as f32 * 0.7).sin();
                let idle = base[z].map(|c| c * br);
                for i in 0..3 {
                    zones[z][i] = zones[z][i] * (1.0 - idle_mix) + idle[i] * idle_mix;
                }
            }
        }
        if let Some(mut k) = keys {
            if idle_mix > 0.01 {
                let idle = crate::keyart::draw(g.mirror, |x, y| crate::keyart::along(&base, x).map(|c| c * (0.10 + 0.08 * (t * 0.9 + x * 2.8 + y).sin())));
                for (c, i) in k.iter_mut().zip(&idle) {
                    *c = crate::fx::mix(*c, *i, idle_mix);
                }
            }
            crate::fx::send_keys(k, bright);
        }
        if g.mirror {
            zones.reverse();
        }
        let zones = crate::fx::layers(zones.map(|c| c.map(|v| v * bright)));

        let mut changed = false;
        for z in 0..4 {
            let delta = (0..3).map(|i| (zones[z][i] - sent[z][i]).abs()).fold(0.0, f32::max);
            if delta >= 2.0 {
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
        if let Some(rest) = frame.checked_sub(t0.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

/// Dev check: capture for `secs` seconds and report what arrived.
pub fn probe(secs: u64) -> String {
    let mut c = match Capture::open() {
        Ok(c) => c,
        Err(e) => return format!("audio: open failed: {e}"),
    };
    let (mut samples, mut sum, mut peak) = (0u64, 0f64, 0f32);
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        let r = c.read(&mut |v| {
            sum += (v * v) as f64;
            peak = peak.max(v.abs());
            samples += 1;
        });
        if r.is_err() {
            return format!("audio: the stream broke after {samples} samples");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let rms = if samples > 0 { (sum / samples as f64).sqrt() } else { 0.0 };
    format!("audio: {} Hz, {samples} samples, rms {rms:.4}, peak {peak:.3}", c.rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone lights its own part of the equaliser most.
    #[test]
    fn equaliser_bands() {
        let rate = 48000.0;
        for want in [1usize, 7, 13] {
            let hz = 50.0 * 240f32.powf(want as f32 / 15.0);
            let mut bank = eq_bank(rate);
            let mut e = [0f32; EQ];
            for i in 0..9600 {
                let x = (i as f32 / rate * hz * std::f32::consts::TAU).sin();
                for (e, f) in e.iter_mut().zip(&mut bank) {
                    let y = f.step(x);
                    *e += y * y;
                }
            }
            let top = (0..EQ).max_by(|a, b| e[*a].total_cmp(&e[*b])).unwrap();
            assert_eq!(top, want);
            assert!(e[want] > 4.0 * e[(want + 3).min(15)]);
        }
    }
}
