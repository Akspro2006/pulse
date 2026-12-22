//! Pictures for the laptop in the window (component XRay in ui/app.slint) that the window
//! can't draw well by itself. Its renderer can't turn a picture, so the fans' blades are turned
//! here; and it draws a vector picture from scratch in every frame, so the heat pipes and the
//! fans' housings are drawn once here, and again only when their colour or the scale changes.

use crate::{AppWindow, S};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

/// The blades' square and the warm air's around it, in the window's units (0.86 and 0.96 of 116).
const BLADES: f32 = 99.76;
const AIR: f32 = 111.36;
const FROST: [f32; 3] = [228.0, 235.0, 248.0];
const HAZE: [f32; 3] = [131.0, 145.0, 174.0];

/// Where one side's pipes are in the laptop, and their corners: x0, y0, xt, yf, xe.
const PIPES: [((f32, f32, f32, f32), [[f32; 5]; 2]); 2] = [
    ((184.0, 16.0, 300.0, 114.0), [[474.0, 94.0, 352.0, 27.0, 194.0], [474.0, 118.0, 338.0, 35.0, 194.0]]),
    ((630.0, 16.0, 300.0, 114.0), [[640.0, 94.0, 760.0, 27.0, 918.0], [640.0, 118.0, 774.0, 35.0, 918.0]]),
];

/// How solid a square picture is, pixel by pixel.
struct Shape {
    side: usize,
    a: Vec<u8>,
}

impl Shape {
    /// At a point between pixels, 0 to 255.
    fn at(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x - 0.5, y - 0.5);
        let (fx, fy) = (x.floor(), y.floor());
        let (i, j) = (fx as i32, fy as i32);
        if i < 0 || j < 0 || i + 1 >= self.side as i32 || j + 1 >= self.side as i32 {
            return 0.0;
        }
        let k = j as usize * self.side + i as usize;
        let (u, v) = (x - fx, y - fy);
        let row = |k: usize| self.a[k] as f32 * (1.0 - u) + self.a[k + 1] as f32 * u;
        row(k) * (1.0 - v) + row(k + self.side) * v
    }
}

#[derive(Default)]
struct Fan {
    /// the blades with their motion trails, and for which speed step they were made
    blades: Option<(u32, Shape)>,
    /// what lies under them, and for which speed step and temperature
    air: Option<((u32, i32), Vec<[f32; 4]>)>,
    /// angle, speed step and temperature on show
    shown: Option<(f32, u32, i32)>,
}

pub struct Art {
    scale: f32,
    impellers: [Shape; 2],
    fans: [Fan; 2],
    /// the whole degrees the pipes were painted for
    pipes: [Option<i32>; 2],
}

fn raster(svg: &str, w: f32, h: f32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let sized = svg.replacen("<svg ", &format!("<svg width=\"{w:.0}\" height=\"{h:.0}\" "), 1);
    Image::load_from_svg_data(sized.as_bytes()).ok()?.to_rgba8_premultiplied()
}

fn shape(svg: &str, side: f32) -> Shape {
    let Some(b) = raster(svg, side, side) else { return Shape { side: 0, a: Vec::new() } };
    Shape { side: b.width() as usize, a: b.as_slice().iter().map(|p| p.a).collect() }
}

/// The colour of a temperature, as S.heat in the window has it.
fn tone(c: f32) -> [f32; 3] {
    const AT: [(f32, [f32; 3]); 5] =
        [(40.0, [63.0, 208.0, 255.0]), (55.0, [95.0, 240.0, 184.0]), (68.0, [255.0, 194.0, 75.0]), (80.0, [255.0, 106.0, 61.0]), (92.0, [255.0, 45.0, 111.0])];
    for w in AT.windows(2) {
        if c <= w[1].0 {
            return mix(w[0].1, w[1].1, ((c - w[0].0) / (w[1].0 - w[0].0)).max(0.0));
        }
    }
    AT[4].1
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

fn pipes(side: usize, temp: i32, scale: f32) -> Option<Image> {
    let ((x, y, w, h), runs) = PIPES[side];
    let heat = tone(temp as f32);
    let copper = mix(heat, [196.0, 134.0, 90.0], 0.45);
    let hex = |c: [f32; 3]| format!("rgb({:.0},{:.0},{:.0})", c[0], c[1], c[2]);
    let mut svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x} {y} {w} {h}\"><g fill=\"none\">");
    for [x0, y0, xt, yf, xe] in runs {
        for (ink, solid, wide) in [(heat, 0.16, 15.0), (copper.map(|v| v * 0.55), 1.0, 7.0), (copper, 1.0, 4.5), ([255.0; 3], 0.35, 1.2)] {
            svg += &format!("<path d=\"M{x0} {y0}L{xt} {y0}L{xt} {yf}L{xe} {yf}\" stroke=\"{}\" stroke-opacity=\"{solid}\" stroke-width=\"{wide}\"/>", hex(ink));
        }
    }
    svg += "</g></svg>";
    Some(Image::from_rgba8_premultiplied(raster(&svg, w * scale, h * scale)?))
}

/// The blades as the eye sees them at this speed (0 to 1): fainter, with trails behind them.
fn smeared(blades: &Shape, spin: f32, back: f32) -> Shape {
    let mid = blades.side as f32 / 2.0;
    let turns: [(f32, f32, f32); 3] = std::array::from_fn(|k| {
        let (s, c) = (back * (k as f32 + 1.0) * 3.2).to_radians().sin_cos();
        (s, c, spin * (0.26 - k as f32 * 0.07))
    });
    let a = (0..blades.side * blades.side)
        .map(|i| {
            let (x, y) = ((i % blades.side) as f32 + 0.5 - mid, (i / blades.side) as f32 + 0.5 - mid);
            let mut clear = 1.0 - blades.a[i] as f32 / 255.0 * (1.0 - 0.3 * spin);
            if spin > 0.0 {
                for (s, c, part) in turns {
                    clear *= 1.0 - blades.at(x * c + y * s + mid, y * c - x * s + mid) / 255.0 * part;
                }
            }
            ((1.0 - clear) * 255.0 + 0.5) as u8
        })
        .collect();
    Shape { side: blades.side, a }
}

/// Warm air inside the scroll, and the disc the blades smear into: the faster, the more.
/// Colours multiplied by how solid they are, 0 to 255.
fn air(side: usize, heat: [f32; 3], spin: f32) -> Vec<[f32; 4]> {
    let half = side as f32 / 2.0;
    (0..side * side)
        .map(|i| {
            let r = ((i % side) as f32 + 0.5 - half).hypot((i / side) as f32 + 0.5 - half);
            // as the window's round gradients: to the corner of their square
            let far = |square: f32| r / (half * square / AIR * std::f32::consts::SQRT_2);
            let edge = (half - r + 0.5).clamp(0.0, 1.0);
            let warm = 0.22 * (1.0 - far(AIR) / 0.72).max(0.0) * edge;
            let f = far(BLADES);
            let disc = if f < 0.62 { (f - 0.38).max(0.0) / 0.24 } else { (1.0 - f) / 0.38 };
            let disc = if r < half * BLADES / AIR { 0.10 * spin * disc } else { 0.0 };
            let c = |k: usize| heat[k] * warm * (1.0 - disc) + FROST[k] * disc;
            [c(0), c(1), c(2), 255.0 * (warm + disc - warm * disc)]
        })
        .collect()
}

/// The blades at this angle, over `under`.
fn turned(blades: &Shape, angle: f32, ink: [f32; 3], under: &[[f32; 4]], side: usize) -> SharedPixelBuffer<Rgba8Pixel> {
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(side as u32, side as u32);
    let (sin, cos) = angle.to_radians().sin_cos();
    let reach = side as f32 / 2.0 * BLADES / AIR;
    let (half, mid) = (side as f32 / 2.0, blades.side as f32 / 2.0);
    let by = mid / reach;
    for (i, (px, u)) in buf.make_mut_slice().iter_mut().zip(under).enumerate() {
        let (x, y) = ((i % side) as f32 + 0.5 - half, (i / side) as f32 + 0.5 - half);
        let far = x * x + y * y;
        if far > half * half {
            continue;
        }
        let a = if far < reach * reach { blades.at((x * cos + y * sin) * by + mid, (y * cos - x * sin) * by + mid) / 255.0 } else { 0.0 };
        let v = |c: f32, u: f32| (c * a + u * (1.0 - a) + 0.5) as u8;
        *px = Rgba8Pixel { r: v(ink[0], u[0]), g: v(ink[1], u[1]), b: v(ink[2], u[2]), a: v(255.0, u[3]) };
    }
    buf
}

impl Art {
    fn new(ui: &AppWindow, scale: f32) -> Art {
        let s = ui.global::<S>();
        let house = |svg| raster(svg, 136.0 * scale, 136.0 * scale).map(Image::from_rgba8_premultiplied).unwrap_or_default();
        s.set_housing_l(house(include_str!("../ui/icons/housing.svg")));
        s.set_housing_r(house(include_str!("../ui/icons/housing_r.svg")));
        // twice as fine as shown, so they stay crisp while they turn
        let side = (BLADES * scale * 2.0).round();
        let impellers = [shape(include_str!("../ui/icons/impeller.svg"), side), shape(include_str!("../ui/icons/impeller_r.svg"), side)];
        Art { scale, impellers, fans: Default::default(), pipes: [None; 2] }
    }

    /// Brings the pictures up to date: temperatures, fan speeds and angles of CPU and GPU.
    pub fn show(art: &mut Option<Art>, ui: &AppWindow, temps: [f32; 2], rpm: [u32; 2], angles: [f32; 2]) {
        let scale = ui.window().scale_factor();
        if art.as_ref().is_none_or(|a| a.scale != scale) {
            *art = Some(Art::new(ui, scale));
        }
        let Some(me) = art else { return };
        let s = ui.global::<S>();
        for i in 0..2 {
            let temp = temps[i].clamp(40.0, 92.0).round() as i32;
            if me.pipes[i] != Some(temp) {
                me.pipes[i] = Some(temp);
                let p = pipes(i, temp, scale).unwrap_or_default();
                if i == 0 { s.set_pipes_l(p) } else { s.set_pipes_r(p) }
            }
            // 0: stands still; else the speed in twentieths
            let step = if rpm[i] == 0 { 0 } else { 1 + (rpm[i] as f32 / 5500.0 * 20.0).round().min(20.0) as u32 };
            let fan = &mut me.fans[i];
            if fan.shown == Some((angles[i], step, temp)) || me.impellers[i].side == 0 {
                continue;
            }
            fan.shown = Some((angles[i], step, temp));
            let (sign, spin) = (if i == 0 { 1.0 } else { -1.0 }, step.saturating_sub(1) as f32 / 20.0);
            let side = (AIR * scale).round() as usize;
            if fan.blades.as_ref().is_none_or(|b| b.0 != step) {
                fan.blades = Some((step, smeared(&me.impellers[i], spin, -sign)));
            }
            if fan.air.as_ref().is_none_or(|a| a.0 != (step, temp)) {
                fan.air = Some(((step, temp), air(side, tone(temp as f32), spin)));
            }
            let (Some((_, blades)), Some((_, under))) = (&fan.blades, &fan.air) else { continue };
            let ink = if step == 0 { HAZE } else { FROST };
            let p = Image::from_rgba8_premultiplied(turned(blades, sign * angles[i], ink, under, side));
            if i == 0 { s.set_blades_l(p) } else { s.set_blades_r(p) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_as_in_the_window() {
        assert_eq!(tone(20.0), [63.0, 208.0, 255.0]);
        assert_eq!(tone(55.0), [95.0, 240.0, 184.0]);
        assert_eq!(tone(99.0), [255.0, 45.0, 111.0]);
    }

    /// A quarter turn puts what was on top to the right.
    #[test]
    fn turns_clockwise() {
        let side = 40;
        let top = Shape { side, a: (0..side * side).map(|i| if i / side < 10 && (15..25).contains(&(i % side)) { 255 } else { 0 }).collect() };
        let b = turned(&top, 90.0, FROST, &vec![[0.0; 4]; side * side], side);
        let a = |x: usize, y: usize| b.as_slice()[y * side + x].a;
        assert!(a(33, 20) > 250 && a(20, 6) == 0 && a(6, 20) == 0);
        // standing still, the blades are as drawn
        assert_eq!(smeared(&top, 0.0, 1.0).a, top.a);
    }

    #[test]
    fn pictures_are_there() {
        for i in 0..2 {
            let p = pipes(i, 60, 1.25).unwrap();
            assert_eq!((p.size().width, p.size().height), ((300.0 * 1.25) as u32, (114.0 * 1.25) as u32), "pipes {i}");
        }
        let b = shape(include_str!("../ui/icons/impeller.svg"), 200.0);
        assert_eq!(b.side, 200);
        let solid = b.a.iter().map(|a| *a as f32 / 255.0).sum::<f32>() / b.a.len() as f32;
        assert!((0.1..0.6).contains(&solid), "{solid}");
    }
}
