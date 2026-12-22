//! Lights that aren't the firmware's four keyboard zones: per-key keyboards (Predator Helios
//! 16 / 18, Triton 17 X), the light bars and the lid logo. Most are USB devices (hid.rs), a
//! few sit behind the firmware (hw/features.rs).
//!
//! The rest of Pulse goes on setting four zones and effects as on any laptop; hw/features.rs
//! passes those on here, and one thread draws them on what this laptop has. With no such
//! light, no thread runs and nothing here costs anything. Protocols: docs/firmware.md.

use crate::barart::{self, Now};
use crate::hid::{self, Found, Hid};
use crate::hw::Acer;
use crate::keyart::{KEYS, spots};
use crate::keymap::{CELLS, Make, Scan, cell_keys};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

type Rgb = [f32; 3];

/// A light bar or the logo.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct LightCfg {
    /// 0 leave it to the laptop, 1 like the keyboard, 2 its own colour, 3 off, 4 an effect of its own
    pub mode: u8,
    pub color: [u8; 3],
    pub brightness: u8,
    /// which effect (barart::Fx), and how fast, 1..=9
    pub effect: u8,
    pub speed: u8,
}

impl Default for LightCfg {
    fn default() -> Self {
        LightCfg { mode: 0, color: [0, 200, 255], brightness: 100, effect: 2, speed: 5 }
    }
}

/// Which lights there are besides the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Have {
    pub bar: bool,
    pub logo: bool,
    /// one of them sits behind the firmware, which takes two changes a second
    pub slow: bool,
}

/// What the keyboard is asked to show.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Scene {
    /// four colours, at a brightness; `sharp`: each key its zone's colour, else blended
    Zones { brightness: u8, sharp: bool },
    /// one of Pulse's effects, drawn for every key (`Want::keys`)
    Keys,
    /// one of the firmware's own effects, drawn by Pulse here
    Effect { mode: u8, speed: u8, brightness: u8, direction: u8, rgb: [u8; 3] },
}

struct Want {
    scene: Scene,
    zones: [[u8; 3]; 4],
    keys: [[u8; 3]; KEYS],
    /// keys with a colour of their own, already dimmed
    painted: Vec<(Scan, [u8; 3])>,
    bar: LightCfg,
    logo: LightCfg,
    /// the laptop's readings: as told, and as shown (easing towards them)
    told: Now,
    now: Now,
    now_at: f32,
    changed: bool,
    quit: bool,
}

static WANT: Mutex<Want> = Mutex::new(Want {
    scene: Scene::Zones { brightness: 100, sharp: false },
    zones: [[0; 3]; 4],
    keys: [[0; 3]; KEYS],
    painted: Vec::new(),
    bar: LightCfg { mode: 0, color: [0; 3], brightness: 100, effect: 2, speed: 5 },
    logo: LightCfg { mode: 0, color: [0; 3], brightness: 100, effect: 2, speed: 5 },
    told: Now::START,
    now: Now::START,
    now_at: 0.0,
    changed: false,
    quit: false,
});
static WAKE: Condvar = Condvar::new();
static ON: AtomicBool = AtomicBool::new(false);
static KEYBOARD: AtomicBool = AtomicBool::new(false);
static HAVE: OnceLock<Have> = OnceLock::new();

/// This laptop's keyboard is a per-key one that Pulse reaches over USB.
pub fn has_keyboard() -> bool {
    KEYBOARD.load(Ordering::Relaxed)
}

pub fn have() -> Have {
    HAVE.get().copied().unwrap_or_default()
}

/// For development: pretend the bar and logo are there (PULSE_FEATURES=all).
pub fn pretend() {
    let _ = HAVE.set(Have { bar: true, logo: true, slow: false });
}

fn change(f: impl FnOnce(&mut Want)) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let mut w = WANT.lock().unwrap();
    f(&mut w);
    w.changed = true;
    WAKE.notify_one();
}

pub fn keyboard_effect(mode: u8, speed: u8, brightness: u8, direction: u8, rgb: [u8; 3]) {
    change(|w| {
        w.painted.clear();
        w.scene = if mode == 0 { Scene::Zones { brightness, sharp: false } } else { Scene::Effect { mode, speed, brightness, direction, rgb } };
    });
}

pub fn keyboard_zone(zone: usize, rgb: [u8; 3]) {
    change(|w| w.zones[zone.min(3)] = rgb);
}

/// A frame of one of Pulse's effects: a colour for every key of the window's picture. The
/// zones it also sets stay what the light bar and logo follow.
pub fn keyboard_keys(keys: [[u8; 3]; KEYS]) {
    change(|w| {
        w.scene = Scene::Keys;
        w.keys = keys;
    });
}

/// What the per-key keyboard shows now, for the window's picture.
pub fn keys_now() -> [[u8; 3]; KEYS] {
    frame(&WANT.lock().unwrap(), seconds())
}

fn seconds() -> f32 {
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_secs_f32()
}

/// The laptop's readings, for the light bar's and logo's effects. Doesn't wake the thread: it
/// draws all the time while such an effect is on.
pub fn readings(l: &crate::fx::Live) {
    if ON.load(Ordering::Relaxed) {
        WANT.lock().unwrap().told = Now::of(l);
    }
}

/// Lamps in the window's picture of the light bar
pub const BAR: usize = 28;

/// What the light bar and logo show now, for the window's picture; None: left to the laptop.
pub fn extras_now() -> (Option<[[u8; 3]; BAR]>, Option<[u8; 3]>) {
    let mut w = WANT.lock().unwrap();
    let t = seconds();
    w.ease(t);
    let bar = |i: usize| extra(&w.bar, &w.scene, &w.zones, &w.now, t, Some(i as f32 / (BAR - 1) as f32));
    (bar(0).map(|_| std::array::from_fn(|i| bar(i).unwrap_or_default())), extra(&w.logo, &w.scene, &w.zones, &w.now, t, None))
}

/// For the demo: the settings and the pictures work, no thread and no device.
pub fn pretend_on() {
    ON.store(true, Ordering::Relaxed);
}

/// For the demo: act as if there were a per-key keyboard.
pub fn pretend_keyboard() {
    pretend_on();
    KEYBOARD.store(true, Ordering::Relaxed);
}

/// The Static effect: hard edges between the zones, and keys with colours of their own.
pub fn keyboard_static(painted: Vec<(Scan, [u8; 3])>) {
    change(|w| {
        w.painted = painted;
        if let Scene::Zones { sharp, .. } = &mut w.scene {
            *sharp = true;
        }
    });
}

pub fn set_extras(bar: LightCfg, logo: LightCfg) {
    // sound is listened to only while one of the two shows it
    let have = have();
    let hears = |c: &LightCfg| c.mode == 4 && c.brightness > 0 && barart::Fx::from(c.effect).hears();
    crate::audio::listen(ON.load(Ordering::Relaxed) && (have.bar && hears(&bar) || have.logo && hears(&logo)));
    change(|w| {
        w.bar = bar;
        w.logo = logo;
    });
}

// ---------------------------------------------------------------------- drawing
fn lerp(a: Rgb, b: Rgb, f: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
}

fn wheel(turn: f32) -> Rgb {
    crate::glow::hsv_to_rgb(turn.rem_euclid(1.0), 1.0, 1.0).map(|v| v * 255.0)
}

/// Four zone colours read at a place from left (0) to right (1), blended between the zones' middles.
fn blend(z: &[[u8; 3]; 4], x: f32) -> Rgb {
    let p = (x * 4.0 - 0.5).clamp(0.0, 3.0);
    let i = (p as usize).min(2);
    lerp(z[i].map(f32::from), z[i + 1].map(f32::from), p - i as f32)
}

/// The firmware's own effects at time t (seconds) and a place (x, y), 0..1 from the top left.
fn effect_at(mode: u8, speed: u8, direction: u8, rgb: [u8; 3], t: f32, (x, y): (f32, f32)) -> Rgb {
    let pace = 0.15 + 0.1 * speed.clamp(1, 9) as f32;
    let col = rgb.map(f32::from);
    let from_middle = ((x - 0.5).powi(2) * 4.0 + (y - 0.5).powi(2) * 0.4).sqrt();
    // moving colours lean a little, which looks livelier than upright bars
    let x = if direction == 1 { x } else { -x } + (y - 0.5) * 0.08;
    match mode {
        1 => col.map(|c| c * (0.5 - 0.5 * (t * pace * std::f32::consts::TAU).cos())),
        2 => wheel(t * pace * 0.35),
        3 => wheel(t * pace * 0.6 + x * 0.8),
        4 => {
            // a band of light passing over the keys
            let d = (t * pace + x).rem_euclid(1.0) - 0.5;
            col.map(|c| c * (1.0 - (d.abs() * 3.2)).clamp(0.0, 1.0))
        }
        _ => {
            // from the middle outwards
            let d = (t * pace - from_middle * 0.6).rem_euclid(1.0) - 0.5;
            col.map(|c| c * (1.0 - (d.abs() * 2.8)).clamp(0.0, 1.0))
        }
    }
}

impl Want {
    /// Moves the shown readings towards the latest ones.
    fn ease(&mut self, t: f32) {
        let dt = (t - self.now_at).clamp(0.0, 1.0);
        self.now_at = t;
        let told = self.told;
        self.now.follow(&told, 1.0 - (-dt / 0.6).exp());
        self.now.sound = crate::audio::heard();
    }
}

impl Scene {
    fn moving(&self) -> bool {
        matches!(self, Scene::Effect { .. })
    }

    /// The keyboard's colour at a place, for keys, bars and the logo.
    fn at(&self, zones: &[[u8; 3]; 4], t: f32, x: f32, y: f32) -> Rgb {
        let (c, b) = match *self {
            Scene::Zones { brightness, .. } => (blend(zones, x), brightness),
            Scene::Keys => (blend(zones, x), 100),
            Scene::Effect { mode, speed, brightness, direction, rgb } => (effect_at(mode, speed, direction, rgb, t, (x, y)), brightness),
        };
        c.map(|v| v * b.min(100) as f32 / 100.0)
    }
}

fn bytes(c: Rgb) -> [u8; 3] {
    c.map(|v| v.round().clamp(0.0, 255.0) as u8)
}

/// The colour of every key in the window's picture.
fn frame(w: &Want, t: f32) -> [[u8; 3]; KEYS] {
    let spots = spots();
    if w.scene == Scene::Keys {
        return w.keys;
    }
    let mut f = std::array::from_fn(|i| match w.scene {
        Scene::Zones { brightness, sharp: true } => bytes(w.zones[spots[i].zone].map(|v| v as f32 * brightness.min(100) as f32 / 100.0)),
        s => bytes(s.at(&w.zones, t, spots[i].x, spots[i].y)),
    });
    // a game's keys over the keyboard's own effects; Static brings them along as painted keys
    if let (Scene::Effect { .. }, Some(l)) = (w.scene, crate::gamekeys::now()) {
        let mut g: crate::keyart::Frame = f.map(|c: [u8; 3]| c.map(f32::from));
        l.on_keys(&mut g);
        f = g.map(bytes);
    }
    for (scan, rgb) in &w.painted {
        if let Some(i) = spots.iter().position(|s| s.scan == *scan) {
            f[i] = *rgb;
        }
    }
    f
}

/// Far enough apart to be worth sending again.
fn differs(a: &[[u8; 3]; CELLS], b: &[[u8; 3]; CELLS]) -> bool {
    a.iter().flatten().zip(b.iter().flatten()).any(|(a, b)| a.abs_diff(*b) >= 2 || (*a == 0) != (*b == 0))
}

// ---------------------------------------------------------------------- the per-key keyboard
const KB_CHICONY: [u16; 3] = [0x0117, 0x0119, 0x011A];

fn is_keyboard(vid: u16, pid: u16, page: u16) -> bool {
    let sunrex = matches!(pid, 0x666A..=0x668E | 0x766A..=0x767E | 0x866A..=0x868E) && (0xA..=0xE).contains(&(pid & 0xF));
    page == 0xFF02 && (vid == 0x04F2 && KB_CHICONY.contains(&pid) || vid == 0x05AF && sunrex)
}

/// Seven bytes with their checksum, as the feature report the keyboard takes.
fn command(b: [u8; 7]) -> [u8; 9] {
    let sum = b.iter().fold(0u8, |s, v| s.wrapping_add(*v));
    [0, b[0], b[1], b[2], b[3], b[4], b[5], b[6], 0xFF - sum]
}

struct Keys {
    dev: Hid,
    /// which key of the picture each cell shows
    cells: [usize; CELLS],
}

impl Keys {
    fn open(f: &Found) -> Result<Keys, String> {
        let make = if f.vid == 0x05AF { Make::Sunrex } else { Make::Chicony };
        Ok(Keys { dev: Hid::open(f)?, cells: cell_keys(make) })
    }

    fn show(&self, f: &[[u8; 3]; CELLS]) -> Result<(), String> {
        self.dev.set_feature(&command([0x88, 0, 0, 0, 0, 0, 0]))?;
        self.dev.set_feature(&command([0x12, 0, 0, 0x08, 0, 0, 0]))?;
        for part in f.chunks(16) {
            let mut b = [0u8; 65]; // report 0, then 16 x {0, red, green, blue}
            for (i, c) in part.iter().enumerate() {
                b[2 + i * 4..5 + i * 4].copy_from_slice(c);
            }
            self.dev.write(&b)?;
        }
        self.dev.set_feature(&command([0x08, 0x02, 0x33, 0x05, 100, 0x08, 0x01]))
    }

    /// Leaves the keyboard on its own rainbow, for when Pulse isn't there to draw.
    fn own_wave(&self, brightness: u8) -> Result<(), String> {
        self.dev.set_feature(&command([0x88, 0, 0, 0, 0, 0, 0]))?;
        self.dev.set_feature(&command([0xB1, 0, 0, 0, 0, 0, 0]))?;
        self.dev.set_feature(&command([0x14, 0, 0, 0, 0, 0, 0]))?;
        self.dev.set_feature(&command([0x08, 0x02, 0x03, 0x05, brightness.min(100), 0x01, 0x05]))
    }
}

// ---------------------------------------------------------------------- USB lamps (HID LampArray)
fn is_lamps(vid: u16, pid: u16, page: u16) -> bool {
    vid == 0x0D62 && (pid == 0xA20A || pid == 0xA00A) && page == 0x59
}

/// How a run of lamps belongs to the bar or the logo, and where each lamp is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Bar(f32),
    Logo,
}

/// Which light lamp `i` is part of, by the kind the device says it is: 7 the front strip
/// with the palm rest logo, 5 the lid logo, 10 the bar at the back.
fn part(kind: u32, count: usize, i: usize) -> Part {
    match kind {
        5 => Part::Logo,
        7 if i >= 18 => Part::Logo,
        7 => Part::Bar(i.saturating_sub(4) as f32 / 13.0),
        _ => Part::Bar(i as f32 / count.saturating_sub(1).max(1) as f32),
    }
}

struct Lamps {
    dev: Hid,
    kind: u32,
    count: usize,
    /// what was last sent, and whether Pulse holds the lamps now
    sent: Vec<Option<[u8; 3]>>,
    ours: bool,
}

impl Lamps {
    fn open(f: &Found) -> Result<Lamps, String> {
        let dev = Hid::open(f)?;
        // right after a write these refuse reads for a moment
        let mut last = String::new();
        for _ in 0..8 {
            match dev.get_feature(1, 23) {
                Ok(b) => {
                    let count = u16::from_le_bytes([b[1], b[2]]) as usize;
                    let kind = u32::from_le_bytes([b[15], b[16], b[17], b[18]]);
                    if (1..=64).contains(&count) {
                        return Ok(Lamps { dev, kind, count, sent: vec![None; count], ours: false });
                    }
                    last = format!("{count} lamps");
                }
                Err(e) => last = e,
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err(last)
    }

    fn has(&self) -> Have {
        let parts = || (0..self.count).map(|i| part(self.kind, self.count, i));
        Have { bar: parts().any(|p| p != Part::Logo), logo: parts().any(|p| p == Part::Logo), slow: false }
    }

    /// `at` gives a lamp's colour, or None to leave that light to the laptop. The device is
    /// held or let go as a whole: a strip with both lights stays Pulse's while either is.
    fn show(&mut self, at: impl Fn(Part) -> Option<[u8; 3]>) -> Result<(), String> {
        let want: Vec<Option<[u8; 3]>> = (0..self.count).map(|i| at(part(self.kind, self.count, i))).collect();
        if want.iter().all(Option::is_none) {
            return self.let_go();
        }
        if !self.ours {
            self.dev.set_feature(&[6, 0])?;
            self.ours = true;
            self.sent = vec![None; self.count];
        }
        let new: Vec<(usize, [u8; 3])> = want.iter().map(|c| c.unwrap_or_default()).enumerate().filter(|(i, c)| self.sent[*i] != Some(*c)).collect();
        let n = new.len().div_ceil(8);
        for (k, part) in new.chunks(8).enumerate() {
            let mut b = [0u8; 51];
            b[0] = 4;
            b[1] = part.len() as u8;
            b[2] = (k + 1 == n) as u8; // the last one: show them all now
            for (j, (i, c)) in part.iter().enumerate() {
                b[3 + j * 2..5 + j * 2].copy_from_slice(&(*i as u16).to_le_bytes());
                b[19 + j * 4..22 + j * 4].copy_from_slice(c);
                b[22 + j * 4] = 255;
            }
            self.dev.set_feature(&b)?;
        }
        for (i, c) in new {
            self.sent[i] = Some(c);
        }
        Ok(())
    }

    fn let_go(&mut self) -> Result<(), String> {
        if self.ours {
            self.dev.set_feature(&[6, 1])?;
            self.ours = false;
        }
        Ok(())
    }
}

/// A light's colour now, or None when it's left to the laptop.
/// `x`: a lamp's place on the bar, None for the logo.
fn extra(cfg: &LightCfg, scene: &Scene, zones: &[[u8; 3]; 4], now: &Now, t: f32, x: Option<f32>) -> Option<[u8; 3]> {
    let dim = |c: Rgb| bytes(c.map(|v| v * cfg.brightness.min(100) as f32 / 100.0));
    match cfg.mode {
        1 => Some(dim(scene.at(zones, t, x.unwrap_or(0.5), 0.5))),
        2 => Some(dim(cfg.color.map(f32::from))),
        3 => Some([0; 3]),
        4 => Some(dim(barart::colour(barart::Fx::from(cfg.effect), cfg.color.map(f32::from), cfg.speed, now, t, x))),
        _ => None,
    }
}

// ---------------------------------------------------------------------- the thread
/// Lights behind the firmware
#[derive(Default)]
struct Firmware {
    bar: bool,
    logo: bool,
    /// the logo as it was, to put back when Pulse lets go of it
    logo_was: Option<[u8; 5]>,
    bar_sent: Option<[[u8; 3]; 3]>,
    logo_sent: Option<[u8; 5]>,
    next: Option<Instant>,
}

type AcerRef = Arc<Mutex<Option<Acer>>>;

impl Firmware {
    /// At most twice a second: these calls are slow, and a colour a moment late is fine here.
    /// True when it was too soon and there may be more to show.
    fn show(&mut self, acer: &AcerRef, w: &View, t: f32) -> bool {
        if !self.bar && !self.logo {
            return false;
        }
        if self.next.is_some_and(|n| Instant::now() < n) {
            return true;
        }
        self.next = Some(Instant::now() + Duration::from_millis(500));
        let call = |f: &dyn Fn(&Acer) -> Result<(), String>| {
            if let Some(Err(e)) = acer.lock().unwrap().as_ref().map(f) {
                crate::log(&format!("lights: {e}"));
            }
        };
        if self.bar {
            let at = |x| extra(&w.bar, &w.scene, &w.zones, &w.now, t, Some(x));
            let want = at(0.1).zip(at(0.5)).zip(at(0.9)).map(|((a, b), c)| [a, b, c]);
            if let Some(z) = want.filter(|z| self.bar_sent != Some(*z)) {
                call(&|a| a.set_bar(z, 100));
            }
            self.bar_sent = want;
        }
        if self.logo {
            let want = match extra(&w.logo, &w.scene, &w.zones, &w.now, t, None) {
                Some(c) => Some([c[0], c[1], c[2], 100, (c != [0; 3]) as u8]),
                None if self.logo_sent.is_some() => self.logo_was,
                None => None,
            };
            if let Some(v) = want.filter(|v| self.logo_sent != Some(*v)) {
                call(&|a| a.set_logo(v));
            }
            self.logo_sent = if w.logo.mode == 0 { None } else { want };
        }
        false
    }
}

/// What the thread draws from, copied so the lock is held for a moment only.
struct View {
    scene: Scene,
    zones: [[u8; 3]; 4],
    bar: LightCfg,
    logo: LightCfg,
    now: Now,
}

/// Looks for the lights, once, and starts the thread if there are any. `fw_bar`, `fw_logo`:
/// the firmware has these.
pub fn start(acer: AcerRef, fw_bar: bool, fw_logo: bool) -> Option<JoinHandle<()>> {
    let found = hid::find(|v, p, u| is_keyboard(v, p, u) || is_lamps(v, p, u));
    for f in &found {
        crate::log(&format!("light device {:04X}:{:04X}, usage page {:#x}", f.vid, f.pid, f.usage_page));
    }
    let keys = open_keys(&found);
    let lamps = open_lamps(&found);
    let mut have = Have { bar: fw_bar, logo: fw_logo, slow: fw_bar || fw_logo };
    for l in &lamps {
        have.bar |= l.has().bar;
        have.logo |= l.has().logo;
    }
    let _ = HAVE.set(have);
    KEYBOARD.store(keys.is_some(), Ordering::Relaxed);
    if keys.is_none() && !have.bar && !have.logo {
        return None;
    }
    ON.store(true, Ordering::Relaxed);
    let logo_was = if fw_logo { acer.lock().unwrap().as_ref().and_then(|a| a.logo()) } else { None };
    let fw = Firmware { bar: fw_bar, logo: fw_logo, logo_was, ..Default::default() };
    std::thread::Builder::new().name("lights".into()).spawn(move || run(acer, keys, lamps, fw)).ok()
}

fn open_keys(found: &[Found]) -> Option<Keys> {
    let f = found.iter().find(|f| is_keyboard(f.vid, f.pid, f.usage_page))?;
    Keys::open(f).map_err(|e| crate::log(&format!("per-key keyboard: {e}"))).ok()
}

fn open_lamps(found: &[Found]) -> Vec<Lamps> {
    found.iter().filter(|f| f.usage_page == 0x59).filter_map(|f| Lamps::open(f).map_err(|e| crate::log(&format!("light bar or logo: {e}"))).ok()).collect()
}

fn run(acer: AcerRef, mut keys: Option<Keys>, mut lamps: Vec<Lamps>, mut fw: Firmware) {
    const FRAME: Duration = Duration::from_millis(50);
    let lamps_there = lamps.len();
    let mut keys_sent: Option<([[u8; 3]; CELLS], Instant)> = None;
    let mut retry: Option<Instant> = None;
    loop {
        let began = Instant::now();
        let t = seconds();
        let (view, cells, quit) = {
            let mut w = WANT.lock().unwrap();
            w.changed = false;
            w.ease(t);
            let cells = keys.as_ref().map(|k| {
                let f = frame(&w, t);
                k.cells.map(|i| f[i])
            });
            (View { scene: w.scene, zones: w.zones, bar: w.bar, logo: w.logo, now: w.now }, cells, w.quit)
        };
        let mut failed = None;
        if let (Some(k), Some(c)) = (&keys, cells) {
            // sent again now and then: the keyboard drops a frame it has shown for long
            let due = keys_sent.is_none_or(|(s, at)| differs(&s, &c) || at.elapsed() > Duration::from_secs(20));
            if due {
                match k.show(&c) {
                    Ok(()) => keys_sent = Some((c, Instant::now())),
                    Err(e) => failed = Some(e),
                }
            }
        }
        for l in &mut lamps {
            let r = l.show(|p| match p {
                Part::Bar(x) => extra(&view.bar, &view.scene, &view.zones, &view.now, t, Some(x)),
                Part::Logo => extra(&view.logo, &view.scene, &view.zones, &view.now, t, None),
            });
            failed = r.err().or(failed);
        }
        let behind = fw.show(&acer, &view, t);
        if quit {
            if let (Some(k), Scene::Effect { brightness, .. }) = (&keys, view.scene) {
                let _ = k.own_wave(brightness);
            }
            for l in &mut lamps {
                let _ = l.let_go();
            }
            return;
        }
        if let Some(e) = failed {
            // gone for a moment (sleep, a USB reset): look for the devices again, not too often
            if retry.is_none() {
                crate::log(&format!("lights: {e}; opening them again"));
            }
            retry = Some(Instant::now() + Duration::from_secs(5));
            keys = None;
            lamps.clear();
        }
        if retry.is_some_and(|r| Instant::now() >= r) {
            let found = hid::find(|v, p, u| is_keyboard(v, p, u) || is_lamps(v, p, u));
            keys = open_keys(&found);
            lamps = open_lamps(&found);
            keys_sent = None;
            retry = if has_keyboard() && keys.is_none() || lamps.len() < lamps_there { Some(Instant::now() + Duration::from_secs(30)) } else { None };
        }
        // moving scenes redraw at 20 a second; anything else waits for a change
        let follows = keys.is_some() || view.bar.mode == 1 || view.logo.mode == 1;
        // the firmware's own bar and logo take two changes a second at most, so with only those
        // there is no need to draw faster
        let own = view.bar.mode == 4 || view.logo.mode == 4;
        let wait = if own && lamps.is_empty() {
            Duration::from_millis(500)
        } else if own || view.scene.moving() && follows {
            FRAME
        } else if behind {
            Duration::from_millis(500)
        } else {
            Duration::from_secs(if retry.is_some() { 5 } else { 20 })
        };
        let w = WANT.lock().unwrap();
        if !w.changed && !w.quit {
            drop(WAKE.wait_timeout_while(w, wait, |w| !w.changed && !w.quit).unwrap());
        } else {
            drop(w);
        }
        if let Some(rest) = FRAME.checked_sub(began.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

/// Hands the lights back; waits for the thread to have done it.
pub fn stop(thread: Option<JoinHandle<()>>) {
    crate::audio::listen(false);
    if let Some(h) = thread {
        WANT.lock().unwrap().quit = true;
        WAKE.notify_one();
        let _ = h.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::cell_of;

    /// The frames written down in the protocol notes, checksums included.
    #[test]
    fn keyboard_commands() {
        assert_eq!(command([0x88, 0, 0, 0, 0, 0, 0])[8], 0x77);
        assert_eq!(command([0x12, 0, 0, 0x08, 0, 0, 0])[8], 0xE5);
        assert_eq!(command([0xB1, 0, 0, 0, 0, 0, 0])[8], 0x4E);
        assert_eq!(command([0x14, 0, 0, 0xFF, 0, 0, 0])[8], 0xEC);
        assert_eq!(command([0x08, 0x02, 0x01, 0x01, 0x32, 0x01, 0x05])[8], 0xBB);
        assert_eq!(command([0x08, 0x02, 0x33, 0x05, 0x19, 0x08, 0x01])[8], 0x9B);
    }

    #[test]
    fn only_lighting_interfaces() {
        assert!(is_keyboard(0x05AF, 0x667B, 0xFF02));
        assert!(is_keyboard(0x04F2, 0x0117, 0xFF02));
        assert!(!is_keyboard(0x05AF, 0x667B, 0x01)); // where typed keys arrive
        assert!(!is_keyboard(0x05AF, 0x6679, 0xFF02));
        assert!(!is_lamps(0x0D62, 0xA20A, 0xFF01));
    }

    fn want(scene: Scene) -> Want {
        Want { scene, keys: [[0; 3]; KEYS], zones: [[200, 0, 0], [0, 200, 0], [0, 0, 200], [100, 100, 100]], painted: vec![(0x01, [1, 2, 3])], bar: LightCfg::default(), logo: LightCfg::default(), told: Now::START, now: Now::START, now_at: 0.0, changed: false, quit: false }
    }

    #[test]
    fn static_has_hard_edges_and_painted_keys() {
        let w = want(Scene::Zones { brightness: 50, sharp: true });
        for make in [Make::Sunrex, Make::Chicony] {
            let f = frame(&w, 0.0);
            let f = cell_keys(make).map(|i| f[i]);
            assert_eq!(f[cell_of(0x01, make).unwrap()], [1, 2, 3]);
            assert_eq!(f[cell_of(0x1E, make).unwrap()], [100, 0, 0]); // A
            assert_eq!(f[cell_of(0x4D, make).unwrap()], [50, 50, 50]); // number pad 6
        }
    }

    #[test]
    fn effects_stay_in_range() {
        for mode in 1..=5 {
            for i in 0..200 {
                let c = effect_at(mode, 9, 1 + i as u8 % 2, [255, 128, 0], i as f32 * 0.13, (i as f32 / 199.0, i as f32 % 7.0 / 6.0));
                assert!(c.iter().all(|v| (0.0..=255.01).contains(v)), "{mode} {c:?}");
            }
        }
    }

    #[test]
    fn lamp_parts() {
        assert_eq!(part(5, 14, 3), Part::Logo);
        assert_eq!(part(10, 16, 15), Part::Bar(1.0));
        assert_eq!(part(7, 33, 17), Part::Bar(1.0));
        assert_eq!(part(7, 33, 18), Part::Logo);
        assert_eq!(extra(&LightCfg::default(), &Scene::Zones { brightness: 100, sharp: true }, &[[9; 3]; 4], &Now::START, 0.0, Some(0.0)), None);
    }
}
