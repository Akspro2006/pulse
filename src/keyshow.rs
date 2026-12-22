//! Effects that need a light under every key: code rain, fireworks, a lava lamp, starlight, a
//! snake and a vortex. The keyboard is treated as a small screen. On a four-zone keyboard (a
//! preset or game profile may still ask for one) fx.rs shows each quarter's average.

use crate::fx::{hsv, mix, scale};
use crate::keyart::{Frame, KEYS, Rgb, WIDE, draw, spots};
use crate::keymap::picture;
use crate::settings::Effect;

const WHITE: Rgb = [255.0; 3];
/// The keyboard as a grid, for the snake
const COLS: i32 = 19;
const ROWS: i32 = 6;

pub struct Show {
    seed: u32,
    /// time at the chosen speed
    t: f32,
    /// code rain: how far each column's drop is, in rows, and how fast it falls
    drops: [(f32, f32); COLS as usize],
    rockets: Vec<Rocket>,
    next_rocket: f32,
    /// starlight: how bright each key is, and which way its colour leans
    stars: [(f32, f32); KEYS],
    next_star: f32,
    snake: Vec<(i32, i32)>,
    food: (i32, i32),
    next_step: f32,
    /// 1 the snake has just finished, fading out
    fade: f32,
}

struct Rocket {
    x: f32,
    /// where it bursts
    top: f32,
    hue: f32,
    born: f32,
}

/// Seconds a rocket climbs, and its burst lasts
const CLIMB: f32 = 0.7;
const BURST: f32 = 1.5;

impl Show {
    pub fn new(seed: u32) -> Show {
        let mut s = Show {
            seed: seed | 1, t: 0.0, drops: [(0.0, 1.0); COLS as usize], rockets: Vec::new(), next_rocket: 0.0, stars: [(0.0, 0.0); KEYS],
            next_star: 0.0, snake: Vec::new(), food: (12, 3), next_step: 0.0, fade: 0.0,
        };
        for i in 0..s.drops.len() {
            s.drops[i] = (s.rand() * 14.0 - 6.0, 0.7 + 0.8 * s.rand());
        }
        s.new_snake();
        s
    }

    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed & 0xFFFF) as f32 / 65536.0
    }

    fn below(&mut self, n: i32) -> i32 {
        (self.rand() * n as f32) as i32
    }

    /// The next frame. `dt`: seconds at the chosen speed; `user`: the picked colour; `pal`: Aurora's.
    pub fn step(&mut self, e: Effect, mirror: bool, dt: f32, user: Rgb, pal: &[Rgb; 3]) -> Frame {
        self.t += dt;
        match e {
            Effect::CodeRain => self.code_rain(mirror, dt, user),
            Effect::Fireworks => self.fireworks(mirror),
            Effect::LavaLamp => self.lava(mirror, pal),
            Effect::Starlight => self.starlight(dt, user),
            Effect::Snake => self.snake(mirror, dt),
            _ => self.vortex(mirror),
        }
    }

    fn code_rain(&mut self, mirror: bool, dt: f32, user: Rgb) -> Frame {
        for i in 0..self.drops.len() {
            self.drops[i].0 += dt * 6.0 * self.drops[i].1;
            if self.drops[i].0 > ROWS as f32 + 6.0 {
                self.drops[i] = (-self.rand() * 5.0, 0.7 + 0.8 * self.rand());
            }
        }
        draw(mirror, |x, y| {
            let col = ((x * WIDE) as usize).min(self.drops.len() - 1);
            let behind = self.drops[col].0 - y * ROWS as f32;
            if behind < 0.0 {
                return scale(user, 0.03);
            }
            // a nearly white head, then a tail that dies away
            let head = (1.0 - behind).max(0.0);
            mix(scale(user, 0.03 + 0.97 * (-(behind - 0.6).max(0.0) * 0.65).exp()), WHITE, head * 0.7)
        })
    }

    fn fireworks(&mut self, mirror: bool) -> Frame {
        let t = self.t;
        self.rockets.retain(|r| t - r.born < CLIMB + BURST);
        if t >= self.next_rocket {
            let r = Rocket { x: 0.1 + 0.8 * self.rand(), top: 0.2 + 0.35 * self.rand(), hue: self.rand() * 360.0, born: t };
            self.rockets.push(r);
            self.next_rocket = t + 0.45 + 0.9 * self.rand();
        }
        draw(mirror, |x, y| {
            let mut k = [2.0, 2.0, 10.0];
            for r in &self.rockets {
                let (age, dx) = (t - r.born, (x - r.x) * 3.3);
                let c = if age < CLIMB {
                    // the spark climbing, slower near the top, with a short tail
                    let p = 1.0 - (1.0 - age / CLIMB).powi(2);
                    let d = y - (1.0 + (r.top - 1.0) * p);
                    let b = (-(dx * dx) / 0.008).exp() * if d >= 0.0 { (-d * 5.0).exp() } else { (d * 14.0).exp() };
                    scale([255.0, 200.0, 120.0], b)
                } else {
                    let a = (age - CLIMB) / BURST;
                    let d = (dx * dx + (y - r.top) * (y - r.top)).sqrt();
                    let ring = d - 0.95 * (1.0 - (1.0 - a).powi(3));
                    let b = ((-(ring * ring) / 0.02).exp() + 0.35 * (-d * 4.0).exp()) * (1.0 - a).powf(1.4);
                    let flash = (-(d * d) / 0.12).exp() * (-a * 16.0).exp();
                    mix(scale(hsv(r.hue + d * 40.0, 0.9, 1.0), b.min(1.0)), WHITE, flash)
                };
                k = std::array::from_fn(|i| k[i] + c[i]);
            }
            k.map(|v: f32| v.min(255.0))
        })
    }

    fn lava(&mut self, mirror: bool, pal: &[Rgb; 3]) -> Frame {
        let t = self.t * 0.45;
        // five blobs drifting up and down past each other
        let blobs: [(f32, f32, f32); 5] = std::array::from_fn(|i| {
            let n = i as f32;
            (0.5 + 0.44 * (t * (0.31 + n * 0.07) + n * 2.1).sin(), 0.5 + 0.6 * (t * (0.63 + n * 0.11) + n * 1.7).cos(), 0.055 + 0.02 * (n * 1.9).sin())
        });
        draw(mirror, |x, y| {
            let f: f32 = blobs.iter().map(|b| b.2 / (((x - b.0) * 3.3).powi(2) + (y - b.1).powi(2) + 0.03)).sum();
            let hot = ((f - 0.45) * 1.1).clamp(0.0, 1.0);
            let c = if hot < 0.5 { mix(scale(pal[2], 0.12), pal[1], hot * 2.0) } else { mix(pal[1], pal[0], hot * 2.0 - 1.0) };
            mix(c, WHITE, (f - 1.6).clamp(0.0, 1.0) * 0.35)
        })
    }

    fn starlight(&mut self, dt: f32, user: Rgb) -> Frame {
        let t = self.t;
        while t >= self.next_star {
            let i = self.below(KEYS as i32) as usize;
            if self.stars[i].0 < 0.05 {
                self.stars[i] = (1.0, self.rand());
            }
            self.next_star += 0.07;
        }
        std::array::from_fn(|i| {
            let s = &mut self.stars[i];
            s.0 *= (-dt * 1.1).exp();
            // some stars are whiter than others; each flares up, then fades
            let c = mix(user, WHITE, s.1 * 0.7);
            std::array::from_fn(|k| (user[k] * 0.035 + c[k] * s.0).min(255.0))
        })
    }

    fn new_snake(&mut self) {
        self.snake = (0..4).map(|i| (4 - i, 2)).collect();
        self.food = (12, 3);
        self.fade = 0.0;
    }

    fn snake(&mut self, mirror: bool, dt: f32) -> Frame {
        if self.fade > 0.0 {
            self.fade += dt * 1.2;
            if self.fade >= 2.0 {
                self.new_snake();
            }
        } else if self.t >= self.next_step {
            self.next_step = self.t + 0.13;
            self.crawl();
        }
        let body = (1.0 - self.fade).clamp(0.0, 1.0);
        // wide keys cover several squares: they show whichever part is nearest the head
        let glow = 0.6 + 0.4 * (self.t * 7.0).sin();
        let p = picture();
        let len = self.snake.len() as f32;
        std::array::from_fn(|i| {
            let k = &p[if mirror { mirrored(i) } else { i }];
            let row = (k.y + k.h / 2.0).floor().min(5.0) as i32;
            let (a, b) = ((k.x + 0.3) as i32, (k.x + k.w - 0.3) as i32);
            let on = |c: &(i32, i32)| c.1 == row && (a..=b).contains(&c.0);
            if let Some(n) = self.snake.iter().position(on) {
                let c = hsv(140.0 + n as f32 / len * 200.0, 0.85, 1.0);
                scale(mix(c, WHITE, if n == 0 { 0.6 } else { 0.0 }), body * (1.0 - 0.55 * n as f32 / len))
            } else if on(&self.food) && self.fade == 0.0 {
                scale([255.0, 60.0, 30.0], glow)
            } else {
                [4.0, 6.0, 12.0]
            }
        })
    }

    /// One step towards the food that doesn't bite the snake itself.
    fn crawl(&mut self) {
        let (hx, hy) = self.snake[0];
        let free = |c: (i32, i32)| (0..COLS).contains(&c.0) && (0..ROWS).contains(&c.1) && !self.snake[..self.snake.len() - 1].contains(&c);
        let room = |c: (i32, i32)| [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().filter(|d| free((c.0 + d.0, c.1 + d.1))).count() as i32;
        let far = |c: (i32, i32)| (c.0 - self.food.0).abs() + (c.1 - self.food.1).abs();
        let next = [(1, 0), (0, 1), (-1, 0), (0, -1)].iter().map(|d| (hx + d.0, hy + d.1)).filter(|c| free(*c)).min_by_key(|c| far(*c) * 2 + if room(*c) == 0 { 100 } else { 0 });
        let Some(next) = next else {
            self.fade = 0.01; // it has trapped itself: start again
            return;
        };
        self.snake.insert(0, next);
        if next != self.food {
            self.snake.pop();
        } else if self.snake.len() >= 24 {
            self.fade = 0.01;
        } else {
            while self.snake.contains(&self.food) {
                self.food = (self.below(COLS), self.below(ROWS));
            }
        }
    }

    fn vortex(&mut self, mirror: bool) -> Frame {
        let t = self.t;
        draw(mirror, |x, y| {
            let (dx, dy) = ((x - 0.5) * 3.3, y - 0.5);
            let d = (dx * dx + dy * dy).sqrt();
            // two arms of colour winding into the middle
            let turn = dy.atan2(dx) / std::f32::consts::TAU;
            let arm = 0.5 + 0.5 * ((turn * 2.0 + d * 0.9 - t * 0.5) * std::f32::consts::TAU).sin();
            scale(hsv((turn + d * 0.35 - t * 0.12).rem_euclid(1.0) * 360.0, 0.95, 1.0), 0.15 + 0.85 * arm * arm)
        })
    }
}

/// The key nearest to a key's mirror image.
fn mirrored(i: usize) -> usize {
    let s = spots();
    let far = |k: usize| (s[k].x - (1.0 - s[i].x)).abs() + (s[k].y - s[i].y).abs() * 3.0;
    (0..s.len()).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAL: [Rgb; 3] = [[255.0, 200.0, 40.0], [255.0, 60.0, 90.0], [120.0, 30.0, 200.0]];

    fn effects() -> Vec<Effect> {
        Effect::ALL.into_iter().filter(|e| e.per_key_only()).collect()
    }

    #[test]
    fn they_run_and_stay_in_range() {
        assert_eq!(effects().len(), 6);
        for e in effects() {
            let mut s = Show::new(77);
            let (mut lit, mut changed, mut before) = (0, 0, [[0.0; 3]; KEYS]);
            for _ in 0..1500 {
                let f = s.step(e, false, 0.033, [0.0, 255.0, 90.0], &PAL);
                assert!(f.iter().flatten().all(|v| v.is_finite() && (-0.01..=255.5).contains(v)), "{e:?}");
                lit += f.iter().filter(|c| c.iter().any(|v| *v > 80.0)).count();
                changed += (f != before) as i32;
                before = f;
            }
            assert!(lit > 1500 * 2 && changed > 150, "{e:?} {lit} {changed}");
        }
    }

    #[test]
    fn the_snake_eats() {
        let mut s = Show::new(5);
        let mut longest = 0;
        for _ in 0..6000 {
            s.snake(false, 0.033);
            s.t += 0.033;
            longest = longest.max(s.snake.len());
            assert!(s.snake.iter().all(|c| (0..COLS).contains(&c.0) && (0..ROWS).contains(&c.1)));
        }
        assert!(longest >= 12, "{longest}");
    }

    /// `PULSE_SHOW=out.ppm cargo test keyshow`: a picture of each at six moments.
    #[test]
    fn picture_of_all() {
        let Some(path) = std::env::var_os("PULSE_SHOW") else { return };
        let (w, h, cols) = (322usize, 106usize, 5usize);
        let fx = effects();
        let mut px = vec![[10u8, 14, 24]; w * cols * h * fx.len()];
        for (r, e) in fx.iter().enumerate() {
            let mut s = Show::new(77);
            for n in 0..150 + cols * 8 {
                let f = s.step(*e, false, 0.033, [0.0, 255.0, 90.0], &PAL);
                if n < 150 || n % 8 != 0 {
                    continue;
                }
                let c = (n - 150) / 8;
                for (k, col) in picture().iter().zip(f) {
                    for y in (k.y * 16.0) as usize + 1..((k.y + k.h) * 16.0) as usize - 1 {
                        for x in (k.x * 16.0) as usize + 1..((k.x + k.w) * 16.0) as usize - 1 {
                            px[(r * h + y) * w * cols + c * w + x] = col.map(|v| v as u8);
                        }
                    }
                }
            }
        }
        let mut out = format!("P6 {} {} 255\n", w * cols, h * fx.len()).into_bytes();
        out.extend(px.iter().flatten());
        std::fs::write(path, out).unwrap();
    }
}
