//! Effects people make themselves: one to four colours, a shape and a direction. Kept in the
//! settings and shared as small text files (.pulsefx).

use crate::fx::{mix, scale};
use crate::keyart::Rgb;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomFx {
    pub name: String,
    /// 0 flow, 1 breathe, 2 chase, 3 waves, 4 twinkle, 5 blocks
    pub shape: u8,
    /// one to four
    pub colors: Vec<[u8; 3]>,
    /// where it moves: 0 right, 1 left, 2 up, 3 down, 4 slanted
    pub direction: u8,
    /// 1..=9: how much of the keyboard one round of the colours covers
    pub size: u8,
    pub speed: u8,
    /// colours melt into each other, or meet at a hard edge
    pub soft: bool,
}

pub const SHAPES: usize = 6;
pub const DIRECTIONS: usize = 5;
const NAME_MAX: usize = 30;

impl Default for CustomFx {
    fn default() -> Self {
        CustomFx { name: "Neon drift".into(), shape: 0, colors: vec![[255, 31, 61], [143, 69, 255], [0, 200, 255]], direction: 0, size: 5, speed: 5, soft: true }
    }
}

/// A few to start from.
pub fn examples() -> Vec<CustomFx> {
    let fx = |name: &str, shape, colors: &[[u8; 3]], direction, size, speed, soft| CustomFx { name: name.into(), shape, colors: colors.to_vec(), direction, size, speed, soft };
    vec![
        CustomFx::default(),
        fx("Sunset", 0, &[[255, 60, 0], [255, 150, 20], [255, 20, 90], [120, 20, 160]], 4, 6, 2, true),
        fx("Ice rings", 3, &[[0, 90, 255], [0, 230, 255], [220, 245, 255]], 0, 4, 4, true),
        fx("Disco", 5, &[[255, 0, 80], [255, 200, 0], [0, 220, 120], [0, 120, 255]], 0, 5, 6, false),
    ]
}

impl CustomFx {
    /// Puts everything in range: a file can hold anything.
    pub fn tidy(mut self) -> CustomFx {
        self.name = self.name.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(NAME_MAX).collect();
        self.shape = self.shape.min(SHAPES as u8 - 1);
        self.direction = self.direction.min(DIRECTIONS as u8 - 1);
        self.colors.truncate(4);
        if self.colors.is_empty() {
            self.colors.push([0, 200, 255]);
        }
        self.size = self.size.clamp(1, 9);
        self.speed = self.speed.clamp(1, 9);
        self
    }

    pub fn to_file(&self) -> String {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        v["pulse_effect"] = 1.into();
        serde_json::to_string_pretty(&v).unwrap_or_default()
    }

    pub fn from_file(text: &str) -> Result<CustomFx, String> {
        let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "This isn't a Pulse effect.".to_string())?;
        match v.get("pulse_effect").and_then(|n| n.as_u64()) {
            Some(1) => {}
            Some(_) => return Err("This effect needs a newer Pulse.".into()),
            None => return Err("This isn't a Pulse effect.".into()),
        }
        let fx: CustomFx = serde_json::from_value(v).map_err(|_| "This effect's file is damaged.".to_string())?;
        let fx = fx.tidy();
        Ok(if fx.name.is_empty() { CustomFx { name: "Shared effect".into(), ..fx } } else { fx })
    }

    /// The colours in a circle, read at any place (one round is 1.0).
    fn wheel(&self, at: f32) -> Rgb {
        let n = self.colors.len();
        let p = at.rem_euclid(1.0) * n as f32;
        let i = (p as usize).min(n - 1);
        let c = |i: usize| self.colors[i % n].map(f32::from);
        let f = p - i as f32;
        mix(c(i), c(i + 1), if self.soft { f * f * (3.0 - 2.0 * f) } else { 0.0 })
    }

    /// The colour at a place (0..1 from the top left) after `t` seconds.
    pub fn colour(&self, t: f32, x: f32, y: f32) -> Rgb {
        let pace = 0.06 + 0.055 * self.speed as f32;
        let t = t * pace;
        // rounds of the colours across the keyboard: size 5 is just one
        let rounds = 2f32.powf((5.0 - self.size as f32) / 2.0);
        // along the direction of travel; the keyboard is about three times as wide as high
        let along = match self.direction {
            0 => -x,
            1 => x,
            2 => y * 0.6,
            3 => -y * 0.6,
            _ => -(x + y * 0.33),
        } * rounds;
        match self.shape {
            0 => self.wheel(along + t * 0.6),
            1 => {
                // breathes out one colour after the other
                let n = self.colors.len() as f32;
                let p = t * 0.9;
                let c = self.colors[(p.floor().rem_euclid(n)) as usize % self.colors.len()].map(f32::from);
                let b = (p.fract() * std::f32::consts::PI).sin();
                scale(c, 0.04 + 0.96 * if self.soft { b * b } else { b.sqrt() })
            }
            2 => {
                // a light with a tail; each round takes the next colour
                let p = along + t;
                let f = p.rem_euclid(1.0);
                let n = self.colors.len() as f32;
                let c = self.colors[p.floor().rem_euclid(n) as usize % self.colors.len()].map(f32::from);
                scale(c, if self.soft { 0.03 + 0.97 * f.powi(3) } else if f > 0.6 { 1.0 } else { 0.03 })
            }
            3 => {
                // rings from the middle; "left" and "up" send them inwards
                let d = ((x - 0.5).powi(2) * 4.0 + (y - 0.5).powi(2) * 0.45).sqrt() * rounds;
                self.wheel(if matches!(self.direction, 1 | 2) { d + t * 0.6 } else { d - t * 0.6 })
            }
            4 => {
                // every place has its own rhythm and its own colour
                let h = |a: f32, b: f32| ((x * a + y * b).sin() * 43758.547).rem_euclid(1.0);
                let (when, which) = (h(127.1, 311.7), h(269.5, 183.3));
                let b = (0.5 + 0.5 * ((t * (0.7 + when) + when) * std::f32::consts::TAU).sin()).powi(if self.soft { 3 } else { 9 });
                let c = self.colors[(which * self.colors.len() as f32) as usize % self.colors.len()].map(f32::from);
                scale(c, 0.05 + 0.95 * b)
            }
            _ => {
                // blocks that all step on together
                let n = self.colors.len() as f32;
                let blocks = (4.0 * rounds).max(1.0);
                let at = if matches!(self.direction, 2 | 3) { y * 3.0 * rounds.max(0.7) } else { x * blocks };
                let step = t * 2.0;
                let turn = if matches!(self.direction, 1 | 2) { 1.0 } else { -1.0 };
                let slant = if self.direction == 4 { (y * 3.0).floor() } else { 0.0 };
                let c = |s: f32| self.colors[(at.floor() + slant + turn * s).rem_euclid(n) as usize % self.colors.len()].map(f32::from);
                let f = step.fract();
                mix(c(step.floor()), c(step.floor() + 1.0), if self.soft { ((f - 0.6) / 0.4).max(0.0) } else { 0.0 })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_in_range() {
        for shape in 0..SHAPES as u8 {
            for direction in 0..DIRECTIONS as u8 {
                for soft in [true, false] {
                    for n in 1..=4 {
                        let fx = CustomFx { shape, direction, soft, colors: vec![[255, 0, 90]; n], size: 1 + (n as u8 * 2), ..Default::default() }.tidy();
                        for i in 0..60 {
                            let c = fx.colour(i as f32 * 0.37, (i % 11) as f32 / 10.0, (i % 6) as f32 / 5.0);
                            assert!(c.iter().all(|v| v.is_finite() && (-0.01..=255.5).contains(v)), "{fx:?} {c:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn they_all_move() {
        for shape in 0..SHAPES as u8 {
            let fx = CustomFx { shape, ..Default::default() };
            let at = |t: f32| fx.colour(t, 0.3, 0.5);
            assert!((1..60).any(|i| (0..3).any(|k| (at(i as f32 * 0.1)[k] - at(0.0)[k]).abs() > 20.0)), "{shape}");
        }
    }

    #[test]
    fn files_go_round_and_bad_ones_are_refused() {
        let fx = CustomFx { name: "Sunset".into(), shape: 3, ..Default::default() };
        assert_eq!(CustomFx::from_file(&fx.to_file()).unwrap(), fx);
        assert!(CustomFx::from_file("hello").is_err());
        assert!(CustomFx::from_file("{\"name\":\"x\"}").is_err());
        assert!(CustomFx::from_file("{\"pulse_effect\":2}").is_err());
        let odd = CustomFx::from_file("{\"pulse_effect\":1,\"name\":\"\\n\",\"shape\":99,\"colors\":[],\"size\":0,\"speed\":200,\"direction\":77}").unwrap();
        assert_eq!((odd.shape, odd.size, odd.speed, odd.direction, odd.colors.len()), (5, 1, 9, 4, 1));
        assert_eq!(odd.name, "Shared effect");
    }
}
