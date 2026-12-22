//! The effect mixer: a different effect on each quarter of the keyboard. Every effect chosen
//! runs as it always does, on its own thread, but draws into memory (fx::KEYS_TO); the parts
//! are cut out here and put together.

use crate::glow::Zones;
use crate::hw::Acer;
use crate::keyart::{self, Frame, KEYS};
use crate::settings::{Effect, GlowCfg};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub type Mix = [Effect; 4];
type Rgb = [f32; 3];

/// Temperature, load, battery and music: something of everything, to start from.
pub const START: Mix = [Effect::Thermal, Effect::LoadMeter, Effect::Aurora, Effect::Audio];

/// An effect that can take a part. Those the keyboard runs itself always fill all of it.
pub fn fits(e: Effect) -> bool {
    e.hw_mode().is_none() && e != Effect::Mix
}

/// Bars and equalisers are squeezed into their part: a quarter of a bar says nothing.
fn squeezed(e: Effect) -> bool {
    matches!(e, Effect::LoadMeter | Effect::Battery | Effect::Audio)
}

/// The first quarter and the number of quarters in a row that show the same effect as `z`.
fn share(mix: &Mix, z: usize) -> (usize, usize) {
    let mut a = z;
    while a > 0 && mix[a - 1] == mix[z] {
        a -= 1;
    }
    let n = mix[a..].iter().take_while(|e| **e == mix[z]).count();
    (a, n)
}

/// What quarter `z` shows of an effect drawn over four of them.
fn quarter(mix: &Mix, z: usize, full: &[Rgb; 4]) -> Rgb {
    let (a, n) = share(mix, z);
    if !squeezed(mix[z]) || n == 4 {
        return full[z];
    }
    let (from, to) = ((z - a) as f32 * 4.0 / n as f32, (z - a + 1) as f32 * 4.0 / n as f32);
    let mut sum = ([0f32; 3], 0f32);
    for (i, c) in full.iter().enumerate() {
        let mut w = (to.min(i as f32 + 1.0) - from.max(i as f32)).max(0.0);
        if mix[z] == Effect::Audio {
            // the loudest band leads; an even mix of all their colours would be a dull grey
            w *= 0.02 + (c.iter().cloned().fold(0.0, f32::max) / 255.0).powi(2);
        }
        sum = (std::array::from_fn(|k| sum.0[k] + c[k] * w), sum.1 + w);
    }
    sum.0.map(|v| v / sum.1.max(1e-6))
}

/// For each key, the key whose colour it takes from its effect's full picture.
fn sources(mix: &Mix) -> [usize; KEYS] {
    let s = keyart::spots();
    std::array::from_fn(|i| {
        let (a, n) = share(mix, s[i].zone);
        if !squeezed(mix[s[i].zone]) || n == 4 {
            return i;
        }
        let x = ((s[i].x - a as f32 / 4.0) / (n as f32 / 4.0)).clamp(0.0, 1.0);
        let far = |k: usize| (s[k].x - x).powi(2) + (s[k].y - s[i].y).powi(2) * 4.0;
        (0..KEYS).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(i)
    })
}

struct Part {
    effect: Effect,
    stop: Arc<AtomicBool>,
    zones: Arc<Mutex<Zones>>,
    keys: Arc<Mutex<Frame>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Part {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Part {
    fn start(effect: Effect, cfg: &Arc<Mutex<GlowCfg>>, paused: &Arc<AtomicBool>, readings: &crate::fx::Readings, live: &crate::fx::LiveRef) -> Option<Part> {
        let (stop, zones, keys): (Arc<AtomicBool>, Arc<Mutex<Zones>>, _) = (Arc::default(), Arc::default(), Arc::new(Mutex::new([[0f32; 3]; KEYS])));
        // no hardware of its own: only this thread's mixture reaches the keyboard
        let acer: Arc<Mutex<Option<Acer>>> = Arc::default();
        let (c, st, z, p, r, l, k) = (cfg.clone(), stop.clone(), zones.clone(), paused.clone(), readings.clone(), live.clone(), keys.clone());
        let thread = std::thread::Builder::new()
            .name("mix".into())
            .spawn(move || {
                crate::fx::KEYS_TO.set(Some(k));
                match effect {
                    Effect::ScreenGlow => crate::glow::run(acer, c, st, z, p),
                    Effect::Audio => crate::audio::run(acer, c, st, z, p),
                    Effect::Thermal => crate::fx::thermal(acer, c, st, z, p, r),
                    Effect::AlbumArt => crate::fx::album(acer, c, st, z, p),
                    _ => crate::fx::run(effect, acer, c, st, z, p, l),
                }
            })
            .ok()?;
        Some(Part { effect, stop, zones, keys, thread: Some(thread) })
    }
}

pub fn run(
    acer: Arc<Mutex<Option<Acer>>>, cfg: Arc<Mutex<GlowCfg>>, stop: Arc<AtomicBool>, shown: Arc<Mutex<Zones>>, paused: Arc<AtomicBool>,
    readings: crate::fx::Readings, live: crate::fx::LiveRef,
) {
    let mut parts: Vec<Part> = Vec::new();
    let mut now: Option<Mix> = None;
    let mut from = [0usize; KEYS];
    let mut sent = [[-999f32; 3]; 4];
    let frame = Duration::from_millis(33);
    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        let g = cfg.lock().unwrap().clone();
        let mix = g.mix.map(|e| if fits(e) { e } else { Effect::Static });
        if now != Some(mix) {
            now = Some(mix);
            from = sources(&mix);
            parts.retain(|p| mix.contains(&p.effect));
            for e in mix {
                if e != Effect::Static && !parts.iter().any(|p| p.effect == e) {
                    parts.extend(Part::start(e, &cfg, &paused, &readings, &live));
                }
            }
        }
        if paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            sent = [[-999f32; 3]; 4];
            continue;
        }
        let part = |z: usize| parts.iter().find(|p| p.effect == mix[z]);
        let plain = |z: usize| g.zones[z].map(|v| v as f32 * g.brightness as f32 / 100.0);
        let zones = std::array::from_fn(|z| part(z).map_or(plain(z), |p| quarter(&mix, z, &p.zones.lock().unwrap().map(|c| c.map(f32::from)))));
        crate::fx::send(&acer, &shown, zones, &mut sent);
        if crate::lights::has_keyboard() {
            let full: [Option<Frame>; 4] = std::array::from_fn(|z| part(z).map(|p| *p.keys.lock().unwrap()));
            let spots = keyart::spots();
            let keys = std::array::from_fn(|i| {
                let z = spots[i].zone;
                full[z].map_or(plain(z), |f| f[from[i]])
            });
            crate::fx::send_keys(keys, 1.0); // the brightness is in the colours already
        }
        if let Some(rest) = frame.checked_sub(t0.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Effect::*;

    #[test]
    fn shares() {
        let mix = [Audio, Audio, Fire, Audio];
        assert_eq!([0, 1, 2, 3].map(|z| share(&mix, z)), [(0, 2), (0, 2), (2, 1), (3, 1)]);
        assert_eq!(share(&[Fire; 4], 2), (0, 4));
        assert!(START.iter().all(|e| fits(*e)) && !fits(Wave) && !fits(Mix) && fits(Static) && fits(Custom));
    }

    #[test]
    fn bars_fit_their_part() {
        let bar = [[200.0; 3], [200.0; 3], [0.0; 3], [0.0; 3]]; // half full
        // over the two left quarters: the first full, the second empty
        let mix = [LoadMeter, LoadMeter, Fire, Fire];
        assert_eq!([0, 1].map(|z| quarter(&mix, z, &bar)[0]), [200.0, 0.0]);
        // in one quarter: half as bright
        assert_eq!(quarter(&[Fire, Fire, Fire, LoadMeter], 3, &bar), [100.0; 3]);
        // other effects keep their place
        assert_eq!(quarter(&[Fire, LoadMeter, Fire, LoadMeter], 2, &bar), [0.0; 3]);
        // music: the loud band's colour, not a grey
        let c = quarter(&[Audio, Fire, Fire, Fire], 0, &[[255.0, 0.0, 0.0], [0.0, 20.0, 0.0], [0.0, 0.0, 20.0], [0.0; 3]]);
        assert!(c[0] > 150.0 && c[1] < 5.0, "{c:?}");
    }

    #[test]
    fn keys_of_a_squeezed_picture() {
        let s = keyart::spots();
        let from = sources(&[Fire, Fire, Fire, LoadMeter]);
        for (i, k) in s.iter().enumerate() {
            if k.zone < 3 {
                assert_eq!(from[i], i);
            }
        }
        // the right quarter reaches both ends of the whole bar
        let xs: Vec<f32> = (0..KEYS).filter(|i| s[*i].zone == 3).map(|i| s[from[i]].x).collect();
        assert!(xs.iter().cloned().fold(1.0, f32::min) < 0.3 && xs.iter().cloned().fold(0.0, f32::max) > 0.8, "{xs:?}");
    }

    /// The effects really run and arrive, each in its part.
    #[test]
    fn parts_run_together() {
        let cfg = GlowCfg { mix: [Static, Battery, PowerMode, Static], zones: [[250, 0, 0], [0; 3], [0; 3], [0, 0, 250]], ..Default::default() };
        let live = crate::fx::Live { battery: 100, on_ac: true, ..Default::default() };
        let (stop, shown): (Arc<AtomicBool>, Arc<Mutex<Zones>>) = Default::default();
        let (st, sh) = (stop.clone(), shown.clone());
        let t = std::thread::spawn(move || run(Arc::default(), Arc::new(Mutex::new(cfg)), st, sh, Arc::default(), Arc::default(), Arc::new(Mutex::new(live))));
        std::thread::sleep(Duration::from_millis(500));
        let z = *shown.lock().unwrap();
        stop.store(true, Ordering::Relaxed);
        t.join().unwrap();
        assert_eq!((z[0], z[3]), ([250, 0, 0], [0, 0, 250]));
        assert!(z[1][1] > 150, "a full battery is green: {z:?}");
        assert!(z[2] != [0; 3], "{z:?}");
    }
}
