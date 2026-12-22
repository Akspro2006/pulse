//! Sounds for plugging the charger in and pulling it out. Pulse makes them itself, note by
//! note, so there are no recordings to ship. While they are on, the system's own sound for the
//! same moment is kept quiet: sounds/win.rs, sounds/linux.rs.

use crate::settings::Settings;
use std::f32::consts::TAU;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[cfg(windows)]
#[path = "sounds/win.rs"]
mod os;
#[cfg(target_os = "linux")]
#[path = "sounds/linux.rs"]
mod os;

/// In the order the settings number them; one past the end is silence.
pub const NAMES: [&str; 7] = ["Glass", "Power up", "Marimba", "Arcade", "Reactor", "Soft", "No sound"];
pub const RATE: u32 = 44_100;

// ---------------------------------------------------------------------- making them
struct Pad {
    l: Vec<f32>,
    r: Vec<f32>,
}

/// (times the note's frequency, loudness, seconds until it has faded to a third)
type Partial = (f32, f32, f32);

const BELL: [Partial; 5] = [(1.0, 1.0, 0.42), (2.0, 0.35, 0.30), (2.76, 0.30, 0.20), (5.40, 0.14, 0.09), (8.93, 0.06, 0.04)];
const WOOD: [Partial; 4] = [(1.0, 1.0, 0.20), (2.0, 0.12, 0.10), (3.93, 0.30, 0.05), (9.2, 0.10, 0.02)];
const WARM: [Partial; 4] = [(1.0, 1.0, 0.65), (2.0, 0.28, 0.5), (3.0, 0.10, 0.4), (0.5, 0.25, 0.6)];

impl Pad {
    fn new(secs: f32) -> Pad {
        let n = (secs * RATE as f32) as usize;
        Pad { l: vec![0.0; n], r: vec![0.0; n] }
    }

    /// Adds `f(seconds since at)` for `dur` seconds; `pan` -1 left to 1 right.
    fn add(&mut self, at: f32, dur: f32, pan: f32, mut f: impl FnMut(f32) -> f32) {
        let (from, n) = ((at * RATE as f32) as usize, (dur * RATE as f32) as usize);
        let (gl, gr) = (((1.0 - pan) / 2.0).sqrt(), ((1.0 + pan) / 2.0).sqrt());
        for i in 0..n.min(self.l.len().saturating_sub(from)) {
            // no part ever starts or ends with a click
            let edge = (i as f32 / 60.0).min((n - i) as f32 / 400.0).min(1.0);
            let v = f(i as f32 / RATE as f32) * edge;
            self.l[from + i] += v * gl;
            self.r[from + i] += v * gr;
        }
    }

    fn note(&mut self, at: f32, hz: f32, loud: f32, pan: f32, attack: f32, parts: &[Partial]) {
        for (k, (times, amp, fade)) in parts.iter().enumerate() {
            // the two ears hear each partial a hair apart, which makes it wide
            for (side, off) in [(-0.6, 0.9994), (0.6, 1.0006)] {
                let w = TAU * hz * times * if k == 0 { 1.0 } else { off };
                self.add(at, (fade * 7.0).min(2.6), (pan + side * 0.5).clamp(-1.0, 1.0), |t| {
                    let up = if attack > 0.0 { (t / attack).min(1.0) } else { 1.0 };
                    (w * t).sin() * amp * loud * up * (-t / fade).exp()
                });
            }
        }
    }

    /// A tone sliding from `a` to `b` Hz.
    fn slide(&mut self, at: f32, dur: f32, a: f32, b: f32, loud: f32, detune: f32) {
        for (pan, d) in [(-0.7, 1.0 - detune), (0.0, 1.0), (0.7, 1.0 + detune)] {
            let mut phase = 0f32;
            self.add(at, dur, pan, |t| {
                let x = t / dur;
                phase = (phase + a * (b / a).powf(x) * d / RATE as f32).fract();
                // a soft saw: its first harmonics only, brighter as it rises
                let v: f32 = (1..=5).map(|h| (TAU * phase * h as f32).sin() / (h as f32).powf(2.2 - x.min(1.0) * 0.7)).sum();
                v * loud * (x * std::f32::consts::PI).sin().max(0.0).powf(0.6)
            });
        }
    }

    /// Air rushing past, its pitch sliding from `a` to `b` Hz.
    fn rush(&mut self, at: f32, dur: f32, a: f32, b: f32, loud: f32) {
        for (pan, seed) in [(-0.8, 0x1234_5678u32), (0.8, 0x8765_4321)] {
            let (mut s, mut low, mut band) = (seed, 0f32, 0f32);
            self.add(at, dur, pan, |t| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let x = t / dur;
                let k = 2.0 * (std::f32::consts::PI * a * (b / a).powf(x) / RATE as f32).sin();
                low += k * band;
                band += k * (s as f32 / u32::MAX as f32 * 2.0 - 1.0 - low - 0.35 * band);
                band * loud * (x * std::f32::consts::PI).sin().max(0.0)
            });
        }
    }

    /// A game console's square wave, without the harshest harmonics.
    fn square(&mut self, at: f32, dur: f32, hz: f32, loud: f32, pan: f32) {
        self.add(at, dur, pan, |t| {
            let v: f32 = [1.0f32, 3.0, 5.0, 7.0, 9.0].iter().map(|h| (TAU * hz * h * t).sin() / h).sum();
            v * loud * (-t / (dur * 0.6)).exp()
        });
    }

    /// A small room around it.
    fn room(&mut self, wet: f32) {
        for (ch, tune) in [(&mut self.l, 1.0f32), (&mut self.r, 1.03)] {
            let dry = ch.clone();
            let mut out = vec![0f32; dry.len()];
            for (ms, back) in [(29.7, 0.74), (37.1, 0.72), (41.1, 0.70), (43.7, 0.69)] {
                let d = (ms * tune * RATE as f32 / 1000.0) as usize;
                let mut line = vec![0f32; dry.len()];
                let mut dull = 0f32;
                for i in 0..dry.len() {
                    let echo = if i >= d { line[i - d] } else { 0.0 };
                    dull += (echo - dull) * 0.45;
                    line[i] = dry[i] + dull * back;
                    out[i] += echo * 0.25;
                }
            }
            for (ms, g) in [(5.0, 0.7), (1.7, 0.7)] {
                let d = (ms * tune * RATE as f32 / 1000.0) as usize;
                let src = out.clone();
                for i in 0..out.len() {
                    out[i] = -g * src[i] + if i >= d { src[i - d] + g * out[i - d] } else { 0.0 };
                }
            }
            for (o, w) in ch.iter_mut().zip(&out) {
                *o += w * wet;
            }
        }
    }

    /// Both channels in turn, `volume` 0-100, as loud as the other sounds, ending in silence.
    fn finish(self, volume: u8) -> Vec<i16> {
        // even out the loudness as heard over the sound's loudest tenth of a second
        let win = RATE as usize / 10;
        let loud = |c: &[f32]| c.chunks(win).map(|w| w.iter().map(|v| v * v).sum::<f32>() / w.len() as f32).fold(0.0, f32::max).sqrt();
        let level = loud(&self.l).max(loud(&self.r)).max(1e-6);
        let peak = self.l.iter().chain(&self.r).fold(0f32, |m, v| m.max(v.abs())).max(1e-6);
        // the ear hears loudness in steps of the logarithm: half the slider is about half as loud
        let v = (volume.min(100) as f32 / 100.0).powf(1.7);
        let gain = (0.17 / level).min(0.85 / peak) * v * 32767.0;
        let n = self.l.len();
        let tail = RATE as usize / 5;
        (0..n)
            .flat_map(|i| {
                let end = ((n - 1 - i) as f32 / tail as f32).min(1.0);
                [self.l[i], self.r[i]].map(|s| (s * gain * end) as i16)
            })
            .collect()
    }
}

/// Sound number `which` for plugging in or pulling out: 44.1 kHz, left and right in turn.
pub fn make(which: u8, plug: bool, volume: u8) -> Vec<i16> {
    let mut p = Pad::new(2.4);
    // plugging in climbs; pulling out goes the other way, shorter and calmer
    match (which, plug) {
        (0, true) => {
            p.note(0.0, 659.26, 0.8, -0.3, 0.0, &BELL);
            p.note(0.10, 987.77, 0.8, 0.0, 0.0, &BELL);
            p.note(0.20, 1318.51, 1.0, 0.3, 0.0, &BELL);
            p.room(0.35);
        }
        (0, false) => {
            p.note(0.0, 987.77, 0.8, 0.2, 0.0, &BELL);
            p.note(0.13, 659.26, 0.9, -0.2, 0.0, &BELL);
            p.room(0.3);
        }
        (1, true) => {
            p.slide(0.0, 0.55, 110.0, 440.0, 0.5, 0.004);
            p.rush(0.05, 0.55, 400.0, 5000.0, 0.10);
            for (i, hz) in [440.0, 554.37, 659.26, 880.0].into_iter().enumerate() {
                p.note(0.46 + i as f32 * 0.018, hz, 0.55, i as f32 * 0.4 - 0.6, 0.015, &WARM);
            }
            p.room(0.3);
        }
        (1, false) => {
            p.note(0.0, 659.26, 0.35, 0.2, 0.01, &WARM);
            p.slide(0.05, 0.7, 440.0, 90.0, 0.5, 0.004);
            p.rush(0.05, 0.6, 3000.0, 250.0, 0.07);
            p.room(0.25);
        }
        (2, true) => {
            for (i, hz) in [392.0, 523.25, 659.26, 783.99].into_iter().enumerate() {
                p.note(i as f32 * 0.085, hz, 0.8 + i as f32 * 0.07, i as f32 * 0.3 - 0.45, 0.0, &WOOD);
            }
            p.room(0.28);
        }
        (2, false) => {
            for (i, hz) in [783.99, 587.33, 392.0].into_iter().enumerate() {
                p.note(i as f32 * 0.095, hz, 0.9 - i as f32 * 0.1, 0.35 - i as f32 * 0.35, 0.0, &WOOD);
            }
            p.room(0.25);
        }
        (3, true) => {
            for (i, hz) in [523.25, 659.26, 783.99, 1046.5, 1318.51].into_iter().enumerate() {
                p.square(i as f32 * 0.055, if i == 4 { 0.5 } else { 0.07 }, hz, 0.5, i as f32 * 0.2 - 0.4);
            }
            p.square(0.275, 0.4, 1046.5, 0.22, 0.5);
            p.room(0.12);
        }
        (3, false) => {
            for (i, hz) in [783.99, 622.25, 523.25, 392.0].into_iter().enumerate() {
                p.square(i as f32 * 0.065, if i == 3 { 0.35 } else { 0.08 }, hz, 0.5, 0.3 - i as f32 * 0.2);
            }
            p.room(0.12);
        }
        (4, true) => {
            // laptop speakers give little below 150 Hz, so the weight sits above it
            p.rush(0.0, 0.75, 300.0, 7000.0, 0.5);
            p.slide(0.0, 0.7, 110.0, 440.0, 0.45, 0.011);
            p.add(0.62, 1.0, 0.0, |t| (TAU * (98.0 * t + 6.0 * (1.0 - (-t * 14.0).exp()))).sin() * (-t / 0.22).exp());
            for (i, hz) in [440.0, 659.26, 987.77].into_iter().enumerate() {
                p.note(0.62, hz, 0.35, i as f32 * 0.6 - 0.6, 0.04, &WARM);
            }
            p.room(0.4);
        }
        (4, false) => {
            p.rush(0.0, 0.8, 5500.0, 250.0, 0.55);
            p.slide(0.0, 0.85, 440.0, 110.0, 0.45, 0.011);
            p.room(0.35);
        }
        (5, true) => {
            p.note(0.0, 293.66, 0.7, -0.3, 0.06, &WARM);
            p.note(0.16, 440.0, 0.7, 0.0, 0.06, &WARM);
            p.note(0.32, 739.99, 0.55, 0.3, 0.07, &WARM);
            p.room(0.45);
        }
        (5, false) => {
            p.note(0.0, 440.0, 0.6, 0.2, 0.06, &WARM);
            p.note(0.19, 293.66, 0.7, -0.2, 0.07, &WARM);
            p.room(0.4);
        }
        _ => return Vec::new(),
    }
    p.finish(volume)
}

/// The same as a .wav file.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn wav(samples: &[i16]) -> Vec<u8> {
    let bytes = samples.len() as u32 * 2;
    let mut w = Vec::with_capacity(44 + bytes as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + bytes).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&RATE.to_le_bytes());
    w.extend_from_slice(&(RATE * 4).to_le_bytes());
    w.extend_from_slice(&4u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&bytes.to_le_bytes());
    for s in samples {
        w.extend_from_slice(&s.to_le_bytes());
    }
    w
}

// ---------------------------------------------------------------------- playing them
pub enum Msg {
    /// the system may be about to play its own sound: keep it quiet, play nothing yet
    #[cfg(windows)]
    Hush,
    /// the charger went in (true) or out
    Power(bool),
    /// the settings changed
    Set(Choice),
    /// let the person hear one: which, plugging in, volume
    Try(u8, bool, u8),
    Quit(Sender<()>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Choice {
    pub on: bool,
    pub plug: u8,
    pub unplug: u8,
    pub volume: u8,
}

pub fn choice(s: &Settings) -> Choice {
    Choice { on: s.charge_sounds, plug: s.charge_in, unplug: s.charge_out, volume: s.charge_volume }
}

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();

fn tell(m: Msg) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock().unwrap().send(m);
    }
}

/// `follow`: react to the charger (not in demo runs, where the real Pulse does).
pub fn start(c: Choice, follow: bool) {
    let (tx, rx) = channel();
    if TX.set(Mutex::new(tx.clone())).is_err() {
        return;
    }
    let _ = std::thread::Builder::new().name("sounds".into()).spawn(move || {
        let mut c = c;
        let mut quiet = os::Quiet::new(follow);
        if follow {
            quiet.set(c.on);
            os::follow(tx);
        }
        listen(rx, &mut c, &mut quiet, follow);
    });
}

fn listen(rx: Receiver<Msg>, c: &mut Choice, quiet: &mut os::Quiet, follow: bool) {
    let mut player = os::Player::default();
    let mut was: Option<bool> = None;
    let mut last = Instant::now() - Duration::from_secs(60);
    loop {
        let m = match quiet.until() {
            Some(t) => match rx.recv_timeout(t.saturating_duration_since(Instant::now())) {
                Ok(m) => m,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    quiet.over();
                    continue;
                }
                Err(_) => break,
            },
            None => match rx.recv() {
                Ok(m) => m,
                Err(_) => break,
            },
        };
        match m {
            #[cfg(windows)]
            Msg::Hush => {
                if c.on {
                    quiet.moment();
                }
            }
            Msg::Power(on) => {
                // the first report only says how things are
                if was.replace(on).is_none_or(|w| w == on) || !c.on {
                    continue;
                }
                quiet.moment();
                // a loose plug: one sound, not a rattle
                if last.elapsed() > Duration::from_millis(400) {
                    player.play(&make(if on { c.plug } else { c.unplug }, on, c.volume));
                }
                last = Instant::now();
            }
            Msg::Set(n) => {
                if follow && n.on != c.on {
                    quiet.set(n.on);
                }
                *c = n;
            }
            Msg::Try(which, plug, volume) => player.play(&make(which, plug, volume)),
            Msg::Quit(done) => {
                quiet.over();
                quiet.set(false);
                let _ = done.send(());
                break;
            }
        }
    }
}

pub fn changed(s: &Settings) {
    tell(Msg::Set(choice(s)));
}

pub fn try_out(which: u8, plug: bool, volume: u8) {
    tell(Msg::Try(which, plug, volume));
}

/// Gives the system its own sounds back.
pub fn stop() {
    let (tx, rx) = channel();
    tell(Msg::Quit(tx));
    let _ = rx.recv_timeout(Duration::from_secs(1));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_clean() {
        for which in 0..6u8 {
            for plug in [true, false] {
                let s = make(which, plug, 100);
                let name = format!("{} {plug}", NAMES[which as usize]);
                let peak = s.iter().map(|v| (*v as i32).abs()).max().unwrap();
                assert!((8_000..=28_000).contains(&peak), "{name}: peak {peak}");
                // starts and ends in silence, never jumps, and has no offset
                assert!(s[..2].iter().chain(&s[s.len() - 40..]).all(|v| v.abs() < 60), "{name}: clicks");
                let jump = s.chunks(2).collect::<Vec<_>>().windows(2).map(|w| (w[1][0] as i32 - w[0][0] as i32).abs()).max().unwrap();
                assert!(jump < 16_000, "{name}: jumps by {jump}");
                let mean = s.iter().map(|v| *v as f64).sum::<f64>() / s.len() as f64;
                assert!(mean.abs() < 60.0, "{name}: offset {mean}");
                assert!(make(which, plug, 30).iter().map(|v| (*v as i32).abs()).max().unwrap() < peak / 3, "{name}: volume");
            }
        }
        assert!(make(6, true, 100).is_empty());
        assert_eq!(wav(&[1, 2, 3, 4]).len(), 52);
    }

    /// Writes them all as files, to listen to: PULSE_SOUNDS=folder
    #[test]
    #[ignore]
    fn write_out() {
        let Some(dir) = std::env::var_os("PULSE_SOUNDS") else { return };
        for which in 0..6u8 {
            for plug in [true, false] {
                let f = std::path::Path::new(&dir).join(format!("{} - {}.wav", NAMES[which as usize], if plug { "plug in" } else { "unplug" }));
                std::fs::write(f, wav(&make(which, plug, 100))).unwrap();
            }
        }
    }
}
