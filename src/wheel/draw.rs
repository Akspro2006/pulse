//! Paints the quick wheel's ring, hub and glow, pixel by pixel, into a picture with a
//! see-through background. The icons and words on it are drawn by the window (ui/app.slint).

use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::f32::consts::{PI, TAU};

/// The wheel in its square: side, centre, the slices' outside and inside, and the hub.
pub const SIDE: f32 = 520.0;
pub const MID: f32 = SIDE / 2.0;
pub const OUT: f32 = 198.0;
pub const IN: f32 = 116.0;
pub const HUB: f32 = 97.0;
/// The two temperature arcs run between the hub and the slices.
const ARC: f32 = 106.0;
/// How far from its line an arc and its glow still show.
const ARC_WIDE: f32 = 16.0;
/// How far round past its slice the glow of a chosen one still shows.
const GLOW_TURN: f32 = 0.36;
/// How far outside the hub its glow still shows.
const HUB_GLOW: f32 = 24.0;

type Rgb = [f32; 3];

#[derive(Clone, PartialEq, Default)]
pub struct Part {
    pub tint: Rgb,
    pub on: bool,
    /// how far something is turned up, 0 to 1, for the bar on its rim
    pub level: Option<f32>,
}

#[derive(Clone, PartialEq, Default)]
pub struct Scene {
    pub parts: Vec<Part>,
    /// how far each part is chosen, 0 to 1
    pub chosen: Vec<f32>,
    /// the hub is chosen, 0 to 1
    pub hub: f32,
    /// how far it has opened, 0 to 1
    pub open: f32,
    /// how far the fan in the hub has turned
    pub turn: f32,
    /// the power mode's colour
    pub mode: Rgb,
    /// CPU and GPU, 0 to 1
    pub heat: [f32; 2],
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

fn step(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The shortest way round from one angle to another.
fn turn(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

const LIGHT: Rgb = [0.89, 0.92, 0.97];

/// One pixel: colour already multiplied by how solid it is.
#[derive(Default)]
struct Ink {
    c: Rgb,
    a: f32,
}

impl Ink {
    fn over(&mut self, c: Rgb, a: f32) {
        let a = a.clamp(0.0, 1.0);
        self.c = std::array::from_fn(|k| c[k] * a + self.c[k] * (1.0 - a));
        self.a = a + self.a * (1.0 - a);
    }
    /// Light on top of what is there.
    fn add(&mut self, c: Rgb, a: f32) {
        self.c = std::array::from_fn(|k| (self.c[k] + c[k] * a).min(1.0));
        self.a = (self.a + a * 0.6).min(1.0).max(self.c[0].max(self.c[1]).max(self.c[2]));
    }
}

/// Distance to a slice with rounded corners (negative inside), and how far out in it, 0 to 1.
fn slice(r: f32, away: f32, half: f32, chosen: f32) -> (f32, f32) {
    const ROUND: f32 = 13.0;
    let (ri, ro) = (IN + 2.0 * chosen, OUT + 11.0 * chosen);
    let side = if away.abs() < half + PI / 2.0 { r * (away.abs() - half).sin() + 3.0 } else { r };
    // a whole ring has no sides
    let side = if half >= PI - 0.01 { -100.0 } else { side };
    let (x, y) = ((ri - r).max(r - ro) + ROUND, side + ROUND);
    (x.max(y).min(0.0) + x.max(0.0).hypot(y.max(0.0)) - ROUND, ((r - ri) / (ro - ri)).clamp(0.0, 1.0))
}

/// Distance to the middle line of an arc at `radius` that reaches `half` to both sides.
fn arc(r: f32, away: f32, radius: f32, half: f32) -> f32 {
    if away.abs() <= half {
        return (r - radius).abs();
    }
    let past = (away.abs() - half).min(PI);
    (r * past.sin()).hypot(r * past.cos() - radius)
}

/// The wheel as it is once open, at `r` from the middle and `a` round from the top.
fn pixel(s: &Scene, r: f32, a: f32, per: f32) -> Ink {
    let mut p = Ink::default();
    if r > MID {
        return p;
    }
    let edge = |d: f32| (0.5 - d * per).clamp(0.0, 1.0);
    // darkens the game behind it, softly out to the rim
    p.over([0.015, 0.025, 0.055], 0.62 * (1.0 - step(OUT - 8.0, MID - 2.0, r)));

    let n = s.parts.len().max(1);
    let (whole, half) = (TAU / n as f32, PI / n as f32);
    // the glow of what is chosen, under its neighbours
    for (i, t) in s.parts.iter().enumerate().filter(|(i, _)| s.chosen[*i] > 0.01) {
        let away = turn(a - i as f32 * whole);
        if r < HUB || away.abs() > half + GLOW_TURN {
            continue;
        }
        let (d, _) = slice(r, away, half, s.chosen[i]);
        if d > 0.0 {
            p.over(t.tint, 0.62 * s.chosen[i] * (-d / 9.0).exp() * (1.0 - step(MID - 14.0, MID - 1.0, r)));
        }
    }
    if r > HUB + 4.0 && !s.parts.is_empty() {
        let i = ((a / whole).round() as i32).rem_euclid(n as i32) as usize;
        let (t, chosen) = (&s.parts[i], s.chosen[i]);
        let away = turn(a - i as f32 * whole);
        let (d, out) = slice(r, away, half, chosen);
        let shape = edge(d);
        if shape > 0.0 {
            // metal, lit from above
            let high = 0.5 + 0.5 * a.cos();
            let mut c = mix([0.043, 0.069, 0.130], [0.098, 0.146, 0.254], out);
            c = mix(c, LIGHT, 0.055 * high * out);
            if t.on {
                c = mix(c, t.tint, 0.17 * (1.0 - out) * (1.0 - out) + 0.04);
            }
            let deep = mix([0.03, 0.05, 0.10], t.tint, 0.20);
            if chosen > 0.0 {
                c = mix(c, mix(deep, t.tint, 0.78 * out.powf(1.25)), chosen);
            }
            // the edge catches the light, most on top
            let rim = step(-2.4, -0.3, d);
            c = mix(c, mix(mix([0.165, 0.227, 0.361], LIGHT, 0.30 * high), mix(t.tint, LIGHT, 0.45), chosen), rim * (0.75 + 0.25 * chosen));
            p.over(c, shape);
            // how far it is turned up
            let at = OUT + 11.0 * chosen - 11.0;
            if let Some(level) = t.level.filter(|_| (r - at).abs() < 24.0) {
                let reach = half - 0.17;
                let bed = arc(r, away, at, reach);
                p.over([0.02, 0.035, 0.07], 0.62 * edge(bed - 2.6));
                let lit = reach * level.clamp(0.0, 1.0);
                if level > 0.01 {
                    let bar = arc(r, away + reach - lit, at, lit);
                    let ink = mix(t.tint, [1.0; 3], 0.75 * chosen);
                    p.over(ink, 0.30 * (-(bar - 2.0).max(0.0) / 3.5).exp() * shape);
                    p.over(ink, edge(bar - 2.2));
                }
            }
        }
    }
    // the two temperatures: CPU up the left, GPU up the right, from the bottom
    if (r - ARC).abs() < ARC_WIDE {
        let (from, to) = (PI - 0.30, 0.30);
        let (half, away) = ((from - to) / 2.0, a.abs() - (from + to) / 2.0);
        let bed = arc(r, away, ARC, half);
        p.over([0.06, 0.09, 0.16], 0.95 * edge(bed - 2.6));
        let hot = s.heat[(a >= 0.0) as usize].clamp(0.0, 1.0);
        if hot > 0.01 {
            let lit = arc(r, away - half + half * hot, ARC, half * hot);
            // each stretch in the colour of its own temperature
            let here = ((from - a.abs()) / (from - to)).clamp(0.0, hot);
            let c = crate::fx::heat(here * 100.0, 0.0, 100.0).map(|v| v / 255.0);
            p.over(c, 0.34 * (-(lit - 2.0).max(0.0) / 3.0).exp());
            p.over(c, edge(lit - 2.4));
        }
    }
    // the hub, with the blades of a fan turning in it
    let hub = edge(r - HUB);
    if hub > 0.0 {
        let mut c = mix([0.030, 0.048, 0.094], [0.080, 0.122, 0.218], step(20.0, HUB, r));
        let blade = (9.0 * (a - s.turn + 1.05 * (r.max(8.0) / 30.0).ln())).sin();
        c = mix(c, s.mode, 0.17 * step(-0.15, 0.85, blade) * step(22.0, 92.0, r));
        c = mix(c, s.mode, 0.14 * s.hub);
        c = mix(c, mix([0.165, 0.227, 0.361], mix(s.mode, LIGHT, 0.3), 0.35 + 0.65 * s.hub), step(HUB - 2.6, HUB - 0.4, r));
        p.over(c, hub);
    }
    if s.hub > 0.01 && r > HUB {
        p.add(s.mode, 0.35 * s.hub * (-(r - HUB) / 5.0).exp());
    }
    p
}

/// What of the picture has to be painted again.
#[derive(Default)]
struct Stale {
    all: bool,
    parts: [bool; 8],
    heat: [bool; 2],
    hub: bool,
}

impl Stale {
    fn between(old: &Scene, new: &Scene) -> Stale {
        let mut d = Stale { all: old.parts.len() != new.parts.len() || old.chosen.len() != new.chosen.len(), ..Default::default() };
        if !d.all {
            for i in 0..new.parts.len().min(8) {
                d.parts[i] = old.parts[i] != new.parts[i] || old.chosen[i] != new.chosen[i];
            }
        }
        d.heat = std::array::from_fn(|k| old.heat[k] != new.heat[k]);
        d.hub = old.hub != new.hub || old.turn != new.turn || old.mode != new.mode;
        d
    }

    fn has(&self, r: f32, a: f32, n: usize) -> bool {
        if self.all {
            return true;
        }
        if self.hub && r < HUB + HUB_GLOW || (r - ARC).abs() < ARC_WIDE && self.heat[(a >= 0.0) as usize] {
            return true;
        }
        let (whole, half) = (TAU / n as f32, PI / n as f32);
        r > HUB - 1.0 && self.parts[..n.min(8)].iter().enumerate().any(|(i, p)| *p && turn(a - i as f32 * whole).abs() < half + GLOW_TURN)
    }

    fn any(&self) -> bool {
        self.all || self.hub || self.heat.contains(&true) || self.parts.contains(&true)
    }
}

/// The picture between two frames: only what changed is painted again. Pixels are dear (a
/// hundred thousand of them behind each slice and its glow), and the game wants the processor.
pub struct Canvas {
    per: f32,
    side: usize,
    /// distance from the middle and angle of every pixel
    place: Vec<(f32, f32)>,
    /// the wheel fully open
    whole: SharedPixelBuffer<Rgba8Pixel>,
    was: Option<Scene>,
}

impl Canvas {
    /// `per` pixels to a unit.
    pub fn new(per: f32) -> Canvas {
        let side = (SIDE * per).round().max(1.0) as usize;
        let place = (0..side * side)
            .map(|i| {
                let (dx, dy) = (((i % side) as f32 + 0.5) / per - MID, ((i / side) as f32 + 0.5) / per - MID);
                (dx.hypot(dy), dx.atan2(-dy))
            })
            .collect();
        Canvas { per, side, place, whole: SharedPixelBuffer::new(side as u32, side as u32), was: None }
    }

    pub fn per(&self) -> f32 {
        self.per
    }

    pub fn paint(&mut self, s: &Scene) -> SharedPixelBuffer<Rgba8Pixel> {
        let stale = self.was.as_ref().map_or(Stale { all: true, ..Default::default() }, |w| Stale::between(w, s));
        let n = s.parts.len().max(1);
        if stale.any() {
            let (per, rows) = (self.per, self.side.div_ceil(4) * self.side);
            std::thread::scope(|threads| {
                for (px, place) in self.whole.make_mut_slice().chunks_mut(rows).zip(self.place.chunks(rows)) {
                    let stale = &stale;
                    threads.spawn(move || {
                        for (px, (r, a)) in px.iter_mut().zip(place) {
                            if *r <= MID && stale.has(*r, *a, n) {
                                let p = pixel(s, *r, *a, per);
                                let v = |c: f32| (c.clamp(0.0, p.a.max(0.0)) * 255.0 + 0.5) as u8;
                                *px = Rgba8Pixel { r: v(p.c[0]), g: v(p.c[1]), b: v(p.c[2]), a: v(p.a) };
                            }
                        }
                    });
                }
            });
        }
        self.was = Some(s.clone());
        if s.open >= 1.0 {
            return self.whole.clone();
        }
        // opening: the slices come up one after the other, clockwise from the top
        let up: Vec<u32> = (0..n).map(|i| (step(0.0, 1.0, s.open * 1.7 - i as f32 / n as f32 * 0.7) * 256.0) as u32).collect();
        let hub = (step(0.0, 0.5, s.open) * 256.0) as u32;
        let whole = TAU / n as f32;
        let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(self.side as u32, self.side as u32);
        for ((to, px), (r, a)) in out.make_mut_slice().iter_mut().zip(self.whole.as_slice()).zip(&self.place) {
            if px.a != 0 {
                let k = if *r < HUB + 1.0 { hub } else { up[((a / whole).round() as i32).rem_euclid(n as i32) as usize] };
                let v = |c: u8| (c as u32 * k >> 8) as u8;
                *to = Rgba8Pixel { r: v(px.r), g: v(px.g), b: v(px.b), a: v(px.a) };
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(chosen: usize) -> Scene {
        Scene {
            parts: vec![Part { tint: [0.25, 0.82, 1.0], on: true, level: Some(0.5) }; 8],
            chosen: (0..8).map(|i| (i == chosen) as u8 as f32).collect(),
            open: 1.0,
            mode: [0.25, 0.82, 1.0],
            heat: [0.6, 0.3],
            ..Default::default()
        }
    }

    #[test]
    fn see_through_outside_and_bright_where_chosen() {
        let b = Canvas::new(1.0).paint(&scene(2));
        let at = |x: f32, y: f32| b.as_slice()[y as usize * SIDE as usize + x as usize];
        for (x, y) in [(1.0, 1.0), (518.0, 1.0), (1.0, 518.0), (518.0, 518.0)] {
            assert_eq!(at(x, y).a, 0);
        }
        // the third of eight is on the right, the seventh on the left
        assert!(at(MID + 175.0, MID).g > at(MID - 175.0, MID).g + 60);
        // colours are multiplied by how solid they are, or edges would shine
        assert!(b.as_slice().iter().all(|p| p.r <= p.a && p.g <= p.a && p.b <= p.a));
    }

    #[test]
    fn any_number_of_parts() {
        for n in 0..=8 {
            let mut s = scene(0);
            s.parts.truncate(n);
            s.chosen.truncate(n);
            assert_eq!(Canvas::new(0.5).paint(&s).width(), 260);
        }
    }

    /// Painting only what changed must give the same picture as painting everything.
    #[test]
    fn repairs_like_new() {
        let mut c = Canvas::new(0.75);
        let mut s = scene(0);
        c.paint(&s);
        let steps: [fn(&mut Scene); 6] = [
            |s| (s.chosen[0], s.chosen[1], s.turn) = (0.4, 0.6, 0.3),
            |s| s.heat = [0.9, 0.31],
            |s| (s.chosen[0], s.chosen[1]) = (0.0, 1.0),
            |s| s.parts[1].level = Some(0.9),
            |s| s.parts[5].on = false,
            |s| (s.chosen[1], s.hub, s.mode) = (0.0, 1.0, [1.0, 0.4, 0.2]),
        ];
        for (k, f) in steps.iter().enumerate() {
            f(&mut s);
            let (a, b) = (c.paint(&s), Canvas::new(0.75).paint(&s));
            let far = a.as_slice().iter().zip(b.as_slice()).map(|(a, b)| [a.r.abs_diff(b.r), a.g.abs_diff(b.g), a.b.abs_diff(b.b), a.a.abs_diff(b.a)].into_iter().max().unwrap()).max().unwrap();
            assert!(far <= 4, "step {k}: {far} apart");
        }
    }

    /// Prints what a frame takes. Not a check, so only when asked for.
    #[test]
    #[ignore]
    fn how_long() {
        let t = std::time::Instant::now();
        let mut c = Canvas::new(1.25);
        println!("canvas {:?}", t.elapsed());
        let mut s = scene(0);
        let mut time = |what: &str, s: &Scene| {
            let t = std::time::Instant::now();
            c.paint(s);
            println!("{what} {:?}", t.elapsed());
        };
        s.open = 0.3;
        time("all of it", &s);
        s.open = 0.5;
        time("opening", &s);
        s.open = 1.0;
        time("open", &s);
        (s.chosen[0], s.chosen[1], s.turn) = (0.5, 0.5, 0.4);
        time("two slices and the hub", &s);
        s.heat[0] = 0.62;
        time("a temperature", &s);
    }
}
