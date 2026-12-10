//! Audio lighting: the keyboard follows the sound playing on the speakers.
//!
//! WASAPI loopback of the default output device: the same mix you hear, never the
//! microphone. Samples are reduced to four band levels on the spot and dropped; nothing
//! is recorded or stored. Bass drives the left zone, treble the right.

use crate::glow::Zones;
use crate::hw::Acer;
use crate::settings::GlowCfg;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;


struct Capture {
    client: IAudioClient,
    cap: IAudioCaptureClient,
    rate: f32,
    channels: usize,
    float: bool,
}

impl Capture {
    fn open() -> windows::core::Result<Self> {
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            let fmt = client.GetMixFormat()?;
            let f = *fmt;
            let rate = f.nSamplesPerSec as f32;
            let channels = f.nChannels.max(1) as usize;
            // the shared-mode mix format is 32-bit float on current Windows; 16-bit is handled too
            let float = f.wBitsPerSample == 32;
            let r = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 1_000_000, 0, fmt, None);
            CoTaskMemFree(Some(fmt as *const _));
            r?;
            let cap: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok(Capture { client, cap, rate, channels, float })
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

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

fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    crate::glow::hsv_to_rgb(h.rem_euclid(1.0), s, v).map(|c| c * 255.0)
}

pub fn run(acer: Arc<Mutex<Option<Acer>>>, cfg: Arc<Mutex<GlowCfg>>, stop: Arc<AtomicBool>, shown: Arc<Mutex<Zones>>, paused: Arc<AtomicBool>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut cap: Option<Capture> = None;
    let mut filt = [Lp::default(); 3];
    let mut bands = [Band::new(); 4];
    let mut whole = Band::new();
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
        let mut failed = false;
        if let Some(c) = &cap {
            unsafe {
                loop {
                    let Ok(size) = c.cap.GetNextPacketSize() else {
                        failed = true;
                        break;
                    };
                    if size == 0 {
                        break;
                    }
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let mut frames = 0u32;
                    let mut flags = 0u32;
                    if c.cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None).is_err() {
                        failed = true;
                        break;
                    }
                    last_packet = Instant::now();
                    let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                    if !silent && !data.is_null() {
                        for i in 0..frames as usize {
                            let mut x = 0f32;
                            for ch in 0..c.channels.min(2) {
                                let k = i * c.channels + ch;
                                x += if c.float { *(data as *const f32).add(k) } else { *(data as *const i16).add(k) as f32 / 32768.0 };
                            }
                            x /= c.channels.min(2) as f32;
                            let l1 = filt[0].step(x);
                            let l2 = filt[1].step(x);
                            let l3 = filt[2].step(x);
                            let b = [l1, l2 - l1, l3 - l2, x - l3];
                            for j in 0..4 {
                                energy[j] += b[j] * b[j];
                            }
                            n += 1;
                        }
                    }
                    let _ = c.cap.ReleaseBuffer(frames);
                }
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
            }
            _ => {
                // spectrum: bass left, treble right; a beat lifts the whole keyboard towards white
                for z in 0..4 {
                    let v = 0.05 + 0.95 * lv[z];
                    zones[z] = std::array::from_fn(|i| (base[z][i] * v + 255.0 * beat * 0.22 * v).min(255.0));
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
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let c = match Capture::open() {
        Ok(c) => c,
        Err(e) => return format!("audio: open failed: {e}"),
    };
    let (mut frames_total, mut packets, mut sum, mut peak) = (0u64, 0u32, 0f64, 0f32);
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        unsafe {
            while let Ok(size) = c.cap.GetNextPacketSize() {
                if size == 0 {
                    break;
                }
                let mut data: *mut u8 = std::ptr::null_mut();
                let (mut frames, mut flags) = (0u32, 0u32);
                if c.cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None).is_err() {
                    break;
                }
                packets += 1;
                if flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) == 0 && c.float && !data.is_null() {
                    for k in 0..(frames as usize * c.channels) {
                        let v = *(data as *const f32).add(k);
                        sum += (v * v) as f64;
                        peak = peak.max(v.abs());
                    }
                }
                frames_total += frames as u64;
                let _ = c.cap.ReleaseBuffer(frames);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let rms = if frames_total > 0 { (sum / (frames_total as f64 * c.channels as f64)).sqrt() } else { 0.0 };
    format!("audio: {} Hz, {} ch, float {}, {packets} packets, {frames_total} frames, rms {rms:.4}, peak {peak:.3}", c.rate, c.channels, c.float)
}

/// Whether the default microphone is muted (None: no microphone). Called from the core poll.
pub fn mic_muted() -> Option<bool> {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eCommunications};
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    thread_local! {
        static EN: std::cell::OnceCell<Option<IMMDeviceEnumerator>> = const { std::cell::OnceCell::new() };
    }
    unsafe {
        EN.with(|en| {
            let en = en
                .get_or_init(|| {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
                })
                .as_ref()?;
            let dev = en.GetDefaultAudioEndpoint(eCapture, eCommunications).ok()?;
            let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
            vol.GetMute().ok().map(|b| b.as_bool())
        })
    }
}
