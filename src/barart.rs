//! Effects for the light bar and the logo, which have only a row of lamps or a single light.
//! Plain functions of time and place, so the window's picture shows exactly what the lamps do.

use crate::fx::{heat, hsv, mix, scale};
use crate::keyart::Rgb;
use crate::hw::Profile;

const WHITE: Rgb = [255.0; 3];

/// In the order they are saved; the names are in the window and on the phone.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
pub enum Fx {
    Breathing,
    Heartbeat,
    Rainbow,
    Scanner,
    Comet,
    Ripple,
    Fire,
    Aurora,
    Temperature,
    Load,
    Battery,
    PowerMode,
    /// The sound playing: bass in the middle, treble at the ends
    Music,
    /// Flashes with the beat, in the person's colour
    Beat,
}

impl Fx {
    pub const ALL: [Fx; 14] = [
        Fx::Breathing, Fx::Heartbeat, Fx::Rainbow, Fx::Scanner, Fx::Comet, Fx::Ripple, Fx::Fire, Fx::Aurora, Fx::Temperature, Fx::Load, Fx::Battery,
        Fx::PowerMode, Fx::Music, Fx::Beat,
    ];
    pub fn hears(self) -> bool {
        matches!(self, Fx::Music | Fx::Beat)
    }
    pub fn from(i: u8) -> Fx {
        Self::ALL[(i as usize).min(Self::ALL.len() - 1)]
    }
}

/// The laptop's readings, for the effects that show them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Now {
    /// the hotter chip, °C
    pub temp: f32,
    /// the busier chip, 0..1
    pub load: f32,
    /// 0..1
    pub battery: f32,
    pub charging: bool,
    /// the power mode's colour
    pub mode: Rgb,
    /// the sound playing
    pub sound: Sound,
}

/// How loud the four bands are, bass first, and how fresh the last beat is; all 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sound {
    pub bands: [f32; 4],
    pub beat: f32,
}

impl Now {
    pub const START: Now = Now { temp: 50.0, load: 0.1, battery: 1.0, charging: false, mode: [63.0, 208.0, 255.0], sound: Sound { bands: [0.0; 4], beat: 0.0 } };

    pub fn of(l: &crate::fx::Live) -> Now {
        let p: Profile = l.profile;
        Now {
            temp: l.cpu_t.max(l.gpu_t),
            load: l.cpu_l.max(l.gpu_l).clamp(0.0, 100.0) / 100.0,
            battery: l.battery.clamp(0, 100) as f32 / 100.0,
            charging: l.charging,
            mode: p.colour().map(|v| v as f32),
            sound: Sound::default(),
        }
    }

    /// Moves towards new readings, so nothing jumps. `f`: how far, 0..1.
    pub fn follow(&mut self, to: &Now, f: f32) {
        self.temp += (to.temp - self.temp) * f;
        self.load += (to.load - self.load) * f;
        self.battery += (to.battery - self.battery) * f;
        self.mode = mix(self.mode, to.mode, f);
        self.charging = to.charging;
    }
}

/// How much of a lamp at `x` a bar from the left up to `level` lights; soft over one lamp.
fn fill(level: f32, x: f32) -> f32 {
    ((level - x) * 14.0 + 0.5).clamp(0.0, 1.0)
}

/// A lamp's colour. `t`: seconds; `speed` 1..=9; `x`: 0 left to 1 right, None for the logo.
pub fn colour(fx: Fx, user: Rgb, speed: u8, now: &Now, t: f32, x: Option<f32>) -> Rgb {
    use std::f32::consts::TAU;
    let s = 0.25 + 0.15 * speed.clamp(1, 9) as f32; // 1 at the middle speed
    let t = t * s;
    let at = x.unwrap_or(0.5);
    match fx {
        Fx::Breathing => scale(user, 0.06 + 0.94 * (0.5 - 0.5 * (t * TAU * 0.28).cos()).powf(1.5)),
        Fx::Heartbeat => {
            // two thumps, then a rest; on a bar they run outwards from the middle
            let p = (t * 0.95 - (at - 0.5).abs() * 0.25).rem_euclid(1.0);
            let thump = |at: f32| if p >= at { (-(p - at) * 11.0).exp() } else { (-(at - p) * 60.0).exp() };
            scale(user, (0.08 + thump(0.08) + 0.75 * thump(0.32)).min(1.0))
        }
        Fx::Rainbow => hsv((t * 0.18 - at * 0.7).rem_euclid(1.0) * 360.0, 1.0, 1.0),
        Fx::Scanner => {
            // end to end and back, with a tail on the side it comes from
            let p = (t * 0.45).rem_euclid(1.0);
            let (head, right) = if p < 0.5 { (p * 2.0, true) } else { (2.0 - p * 2.0, false) };
            let d = if right { head - at } else { at - head };
            let b = if d >= 0.0 { (-d * 5.5).exp() } else { (d * 28.0).exp() };
            mix(scale(user, 0.04 + 0.96 * b), WHITE, (b - 0.8).max(0.0) * 1.5)
        }
        Fx::Comet => {
            let d = (t * 0.55).rem_euclid(1.0) * 1.7 - 0.1 - at;
            let b = if d >= 0.0 { (-d * 4.5).exp() } else { (d * 30.0).exp() };
            // it starts white and cools into the colour, then a neighbouring hue
            let tail = mix(user, [user[2], user[0], user[1]], (d * 1.1).clamp(0.0, 0.55));
            mix(scale(tail, 0.03 + 0.97 * b), WHITE, (b - 0.7).max(0.0) * 1.8)
        }
        Fx::Ripple => {
            let d = ((at - 0.5).abs() * 2.0 - t * 0.6).rem_euclid(1.0);
            scale(user, 0.05 + 0.95 * d.powi(3))
        }
        Fx::Fire => {
            let n = |f: f32, q: f32| 0.5 + 0.5 * (t * f + at * q + (t * f * 0.37 + at * q * 1.9).sin() * 1.7).sin();
            let i = 0.55 * n(3.1, 9.0) + 0.45 * n(5.3, 17.0);
            let c = if i < 0.5 { mix([110.0, 6.0, 0.0], [255.0, 70.0, 0.0], i * 2.0) } else { mix([255.0, 70.0, 0.0], [255.0, 170.0, 35.0], i * 2.0 - 1.0) };
            scale(c, 0.5 + 0.5 * i)
        }
        Fx::Aurora => {
            let u = 0.5 + 0.3 * (t * 0.5 + at * 4.0).sin() + 0.2 * (t * 0.33 - at * 6.3).sin();
            let c = if u < 0.5 { mix([0.0, 255.0, 140.0], [0.0, 150.0, 255.0], u * 2.0) } else { mix([0.0, 150.0, 255.0], [150.0, 40.0, 255.0], u * 2.0 - 1.0) };
            scale(c, 0.35 + 0.65 * (0.5 + 0.5 * (t * 0.8 - at * 9.0).sin()))
        }
        Fx::Temperature => {
            let c = heat(now.temp, 45.0, 90.0);
            // quicker as it gets hotter
            let hot = ((now.temp - 80.0) / 10.0).clamp(0.0, 1.0);
            scale(c, 1.0 - (0.15 + 0.35 * hot) * (0.5 + 0.5 * (t * (1.6 + 5.0 * hot.round()) - at * 2.0).sin()))
        }
        Fx::Load => {
            let c = mix([0.0, 200.0, 255.0], [255.0, 40.0, 60.0], now.load);
            // a single light can't be a bar, so it glows brighter instead
            scale(c, x.map_or(0.12 + 0.88 * now.load, |x| 0.05 + 0.95 * fill(now.load.max(0.04), x)))
        }
        Fx::Battery => {
            let l = now.battery;
            let c = if l > 0.5 { mix([255.0, 170.0, 0.0], [30.0, 255.0, 80.0], (l - 0.5) * 2.0) } else { mix([255.0, 25.0, 15.0], [255.0, 170.0, 0.0], (l * 2.0 - 0.3).clamp(0.0, 1.0)) };
            let lit = x.map_or(1.0, |x| 0.05 + 0.95 * fill(l.max(0.04), x));
            let run = if now.charging {
                let d = (t * 0.5).rem_euclid(1.0) * 1.3 * l - at * if x.is_some() { 1.0 } else { l };
                (-(d * d) * 60.0).exp() * 0.6 * lit
            } else {
                0.0
            };
            mix(scale(c, lit), WHITE, run)
        }
        Fx::Music => {
            const BANDS: [Rgb; 4] = [[255.0, 20.0, 70.0], [255.0, 140.0, 0.0], [0.0, 200.0, 255.0], [150.0, 60.0, 255.0]];
            let b = now.sound.bands;
            let idle = 0.07 + 0.03 * (t * 1.2 + at * 4.0).sin();
            match x {
                Some(x) => {
                    // each band has its place, blending into the next
                    let p = (x - 0.5).abs() * 2.0 * 3.0;
                    let i = (p as usize).min(2);
                    let f = p - i as f32;
                    let level = b[i] + (b[i + 1] - b[i]) * f;
                    mix(scale(mix(BANDS[i], BANDS[i + 1], f), (idle + level).min(1.0)), WHITE, now.sound.beat * 0.25 * level)
                }
                None => {
                    let sum = b.iter().sum::<f32>() + 0.02;
                    let c = (0..4).fold([0.0; 3], |c: Rgb, i| std::array::from_fn(|k| c[k] + BANDS[i][k] * (b[i] + 0.005) / sum));
                    scale(c, (idle + b.iter().fold(0f32, |a, v| a.max(*v)) * 0.8 + now.sound.beat * 0.2).min(1.0))
                }
            }
        }
        Fx::Beat => {
            // a beat starts in the middle and runs out to the ends as it fades
            let b = now.sound.beat;
            let reach = ((1.0 - b) * 2.2 + 0.35 - (at - 0.5).abs() * 2.0).clamp(0.0, 1.0);
            let v = 0.06 + 0.3 * now.sound.bands[0] + 0.64 * b * if x.is_some() { reach } else { 1.0 };
            mix(scale(user, v.min(1.0)), WHITE, (b - 0.7).max(0.0) * reach)
        }
        Fx::PowerMode => scale(now.mode, 0.72 + 0.28 * (t * 1.1 - (at - 0.5).abs() * 5.0).sin()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_range_everywhere() {
        for fx in Fx::ALL {
            for i in 0..400 {
                let now = Now { temp: 30.0 + (i % 80) as f32, load: (i % 101) as f32 / 100.0, battery: (i % 57) as f32 / 56.0, charging: i % 2 == 0, mode: [255.0, 90.0, 60.0], sound: Sound { bands: [(i % 11) as f32 / 10.0; 4], beat: (i % 7) as f32 / 6.0 } };
                for x in [None, Some(0.0), Some(0.37), Some(1.0)] {
                    let c = colour(fx, [255.0, 120.0, 0.0], 1 + (i % 9) as u8, &now, i as f32 * 0.21, x);
                    assert!(c.iter().all(|v| v.is_finite() && (-0.01..=255.5).contains(v)), "{fx:?} {c:?}");
                }
            }
        }
    }

    /// Each moves over time, and those with a shape differ along the bar.
    #[test]
    fn they_move() {
        for fx in Fx::ALL.into_iter().filter(|f| *f != Fx::Load && !f.hears()) {
            let mut now = Now::START;
            now.charging = true;
            let look = |t: f32, x| colour(fx, [255.0, 120.0, 0.0], 5, &now, t, x);
            let moves = (1..40).any(|i| (0..3).any(|k| (look(i as f32 * 0.1, Some(0.4))[k] - look(0.0, Some(0.4))[k]).abs() > 15.0));
            assert!(moves, "{fx:?}");
        }
    }

    #[test]
    fn music_lights_its_own_place() {
        let hear = |bands, beat| Now { sound: Sound { bands, beat }, ..Now::START };
        let sum = |fx, now: &Now, x| colour(fx, [255.0, 120.0, 0.0], 5, now, 0.0, x).iter().sum::<f32>();
        let bass = hear([1.0, 0.0, 0.0, 0.0], 0.0);
        assert!(sum(Fx::Music, &bass, Some(0.5)) > 200.0 && sum(Fx::Music, &bass, Some(0.0)) < 60.0);
        let treble = hear([0.0, 0.0, 0.0, 1.0], 0.0);
        assert!(sum(Fx::Music, &treble, Some(1.0)) > 200.0 && sum(Fx::Music, &treble, Some(0.5)) < 60.0);
        for x in [None, Some(0.5)] {
            assert!(sum(Fx::Beat, &hear([0.0; 4], 1.0), x) > 3.0 * sum(Fx::Beat, &hear([0.0; 4], 0.0), x));
        }
    }

    #[test]
    fn a_load_bar_ends_at_the_load() {
        let now = Now { load: 0.5, ..Now::START };
        let sum = |x: f32| colour(Fx::Load, [0.0; 3], 5, &now, 0.0, Some(x)).iter().sum::<f32>();
        assert!(sum(0.3) > 150.0 && sum(0.7) < 30.0);
    }
}
