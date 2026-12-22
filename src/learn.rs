//! A fan curve that learns: the quietest one that keeps a chip under the temperature you chose.
//!
//! It watches one chip. Too warm for a while: the curve goes up where the chip is now. Cool
//! and steady for a while: it comes down a little there. Never below a floor that rises with
//! the temperature, so a sudden load always meets moving air; the 90° guard stays on besides.

use crate::settings::{CURVE_T, curve_at};

/// The least the fans may do at each of the curve's temperatures
const FLOOR: [u8; 5] = [15, 20, 30, 50, 100];
/// Seconds of steady, cool running before the curve comes down a step
const PATIENCE: f32 = 25.0;
const RAISE_EVERY: f32 = 5.0;

#[derive(Default)]
pub struct Learner {
    /// the temperature without its short spikes
    slow: Option<f32>,
    cool_for: f32,
    warm_for: f32,
}

impl Learner {
    /// One reading. Changes `curve` when there is something to learn; true if it did.
    pub fn watch(&mut self, curve: &mut [u8; 5], temp: f32, target: f32, dt: f32) -> bool {
        if temp <= 0.0 {
            return false; // the chip is asleep
        }
        let slow = self.slow.get_or_insert(temp);
        *slow += (temp - *slow) * (1.0 - (-dt / 10.0).exp());
        let slow = *slow;
        let before = *curve;
        // the two points the chip is between
        let hi = CURVE_T.iter().position(|t| slow <= *t).unwrap_or(4).max(1);
        if slow > target + 0.5 {
            self.cool_for = 0.0;
            self.warm_for += dt;
            if self.warm_for >= RAISE_EVERY {
                self.warm_for = 0.0;
                let by = 2 + ((slow - target) / 2.0).min(4.0) as u8;
                curve[hi - 1] = curve[hi - 1].saturating_add(by);
                curve[hi] = curve[hi].saturating_add(by);
            }
        } else {
            self.warm_for = 0.0;
            // steady, with room to spare
            if slow < target - 3.0 && (temp - slow).abs() < 3.0 {
                self.cool_for += dt;
            } else {
                self.cool_for = 0.0;
            }
            if self.cool_for >= PATIENCE {
                self.cool_for = 0.0;
                curve[hi - 1] = curve[hi - 1].saturating_sub(2);
                // close to the target only the lower point comes down: the upper one is what
                // catches a hotter moment
                if slow < target - 8.0 {
                    curve[hi] = curve[hi].saturating_sub(1);
                }
            }
        }
        keep_safe(curve, target);
        *curve != before
    }
}

/// Never under the floor, never falling as it gets warmer.
pub fn keep_safe(c: &mut [u8; 5], target: f32) {
    for i in 0..5 {
        let past = CURVE_T[i] >= target + 5.0;
        c[i] = c[i].clamp(if past { FLOOR[i].max(70) } else { FLOOR[i] }, 100);
        if i > 0 {
            c[i] = c[i].max(c[i - 1]);
        }
    }
}

/// The speed for now: the curve, and a push on top while the chip is over the target.
pub fn speed(c: &[u8; 5], temp: f32, target: f32) -> u8 {
    let push = ((temp - target).max(0.0) * 4.0).min(60.0) as u8;
    curve_at(c, temp).saturating_add(push).min(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chip that warms with its load and cools with the fan.
    fn run(curve: &mut [u8; 5], load: f32, target: f32, minutes: f32) -> (f32, f32) {
        let (mut l, mut temp, mut fan) = (Learner::default(), 45f32, 30f32);
        let (mut hottest, mut noise) = (0f32, 0f32);
        let steps = (minutes * 60.0) as i32;
        for i in 0..steps {
            let goal = 30.0 + load * 75.0 / (1.0 + fan / 60.0);
            temp += (goal - temp) / 12.0;
            l.watch(curve, temp, target, 1.0);
            let want = speed(curve, temp, target) as f32;
            fan = if want < fan { (fan - 3.0).max(want) } else { want };
            if i > steps * 3 / 4 {
                hottest = hottest.max(temp);
                noise += fan / (steps / 4) as f32;
            }
        }
        (hottest, noise)
    }

    #[test]
    fn quiet_when_it_can_be() {
        let mut c = [25, 35, 55, 75, 100];
        let (hot, noise) = run(&mut c, 0.35, 80.0, 60.0);
        assert!(hot < 80.0 && noise < 28.0, "{hot} {noise} {c:?}");
    }

    #[test]
    fn holds_the_target_under_load() {
        for (load, target) in [(0.8, 75.0), (0.9, 80.0), (1.0, 80.0), (0.7, 70.0)] {
            let mut c = [15, 20, 30, 50, 100];
            let (hot, _) = run(&mut c, load, target, 60.0);
            assert!(hot < target + 2.5, "load {load}: {hot} for {target}, {c:?}");
        }
    }

    #[test]
    fn never_unsafe() {
        let mut c = [25, 35, 55, 75, 100];
        let mut l = Learner::default();
        let mut seed = 9u32;
        for i in 0..50_000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let t = 40.0 + 20.0 * (i as f32 * 0.01).sin() + (seed >> 24) as f32 / 8.0;
            l.watch(&mut c, t, 80.0, 1.0);
            assert!(c.windows(2).all(|w| w[0] <= w[1]) && c[4] == 100 && c.iter().zip(FLOOR).all(|(a, b)| *a >= b), "{c:?}");
        }
        assert!(speed(&c, 95.0, 80.0) == 100);
    }
}
