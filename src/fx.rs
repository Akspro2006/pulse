//! Lighting effects Pulse animates itself, besides Screen glow and Audio:
//! - Thermal: the keys show how hot the CPU and GPU are, and breathe with the load
//! - Album art: colours from the cover of what's playing, flowing slowly across the keys

use crate::glow::Zones;
use crate::keyart;
use crate::hw::Acer;
use crate::settings::GlowCfg;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// CPU temp, GPU temp (°C), CPU load, GPU load (%), refreshed by the core every poll.
pub type Readings = Arc<Mutex<[f32; 4]>>;

/// Pulse's heat scale, tuned for LEDs (they wash out pale colours): ice blue, mint, amber, ember, magma.
const HEAT: [[f32; 3]; 5] = [[0.0, 140.0, 255.0], [0.0, 255.0, 120.0], [255.0, 175.0, 0.0], [255.0, 55.0, 0.0], [255.0, 0.0, 70.0]];

pub fn heat(t: f32, lo: f32, hi: f32) -> [f32; 3] {
    let x = ((t - lo) / (hi - lo).max(5.0)).clamp(0.0, 1.0) * 4.0;
    let i = (x.floor() as usize).min(3);
    let f = x - i as f32;
    let f = f * f * (3.0 - 2.0 * f); // smoothstep: no visible steps between colours
    std::array::from_fn(|k| HEAT[i][k] + (HEAT[i + 1][k] - HEAT[i][k]) * f)
}

thread_local! {
    /// Set on the threads of the effect mixer's parts (mixer.rs): their frames go here instead
    /// of to the keyboard, and the layers come on once all parts are together.
    pub static KEYS_TO: std::cell::RefCell<Option<Arc<Mutex<keyart::Frame>>>> = const { std::cell::RefCell::new(None) };
}

fn is_part() -> bool {
    KEYS_TO.with_borrow(|k| k.is_some())
}

/// Shows a frame drawn key by key, with the layers on top. Only on per-key keyboards, where
/// the zones sent beside it go to the light bar, the tray icon and the phone.
pub fn send_keys(mut f: keyart::Frame, bright: f32) {
    for c in &mut f {
        *c = scale(*c, bright);
    }
    let part = KEYS_TO.with_borrow(|k| k.as_ref().map(|k| *k.lock().unwrap() = f).is_some());
    if part {
        return;
    }
    if let Some(l) = crate::gamekeys::now() {
        l.on_keys(&mut f);
    }
    for (i, c) in key_layers() {
        f[i] = c;
    }
    crate::lights::keyboard_keys(f.map(|c| c.map(|v| v.round().clamp(0.0, 255.0) as u8)));
}

/// Caps Lock and the muted microphone, as single keys.
pub fn key_layers() -> Vec<(usize, [f32; 3])> {
    let t = LAYER_T0.get_or_init(Instant::now).elapsed().as_secs_f32();
    let b = 0.65 + 0.35 * (t * 2.4).sin();
    keyart::layers(CAPS_ON.load(Ordering::Relaxed), MIC_MUTED.load(Ordering::Relaxed).then_some([255.0 * b, 20.0 * b, 30.0 * b]))
}

pub fn send(acer: &Mutex<Option<Acer>>, shown: &Mutex<Zones>, zones: [[f32; 3]; 4], sent: &mut [[f32; 3]; 4]) {
    let zones = layers(zones);
    let mut changed = false;
    for z in 0..4 {
        let delta = (0..3).map(|i| (zones[z][i] - sent[z][i]).abs()).fold(0.0, f32::max);
        if delta >= 1.5 {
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
}

pub fn thermal(acer: Arc<Mutex<Option<Acer>>>, cfg: Arc<Mutex<GlowCfg>>, stop: Arc<AtomicBool>, shown: Arc<Mutex<Zones>>, paused: Arc<AtomicBool>, readings: Readings) {
    let mut sent = [[-999f32; 3]; 4];
    let mut eased: Option<[f32; 4]> = None;
    let mut phase = [0f32; 4];
    let mut alarm = 0f32;
    let mut clock = 0f32;
    let mut last = Instant::now();
    let frame = Duration::from_millis(33);
    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        let dt = t0.duration_since(last).as_secs_f32().clamp(0.001, 0.2);
        last = t0;
        if paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            sent = [[-999f32; 3]; 4];
            last = Instant::now();
            continue;
        }
        let g = cfg.lock().unwrap().clone();
        let r = *readings.lock().unwrap();
        // readings arrive every second or two: glide between them
        let e = eased.get_or_insert(r);
        let k = 1.0 - (-dt / 1.2).exp();
        for i in 0..4 {
            e[i] += (r[i] - e[i]) * k;
        }
        let (lo, hi) = (g.thermal_lo as f32, (g.thermal_hi as f32).max(g.thermal_lo as f32 + 10.0));
        let (ct, gt, cl, gl) = (e[0], e[1], e[2], e[3]);
        // each zone's temperature and load: a gradient from CPU (left) to GPU (right), or the hotter chip everywhere
        let (temps, loads): ([f32; 4], [f32; 4]) = if g.thermal_mode == 1 {
            ([ct.max(gt); 4], [cl.max(gl); 4])
        } else {
            (std::array::from_fn(|z| ct + (gt - ct) * z as f32 / 3.0), std::array::from_fn(|z| cl + (gl - cl) * z as f32 / 3.0))
        };
        // past the hot point the keys pulse quickly, so it's noticed from the corner of an eye
        let over = temps.iter().cloned().fold(0.0, f32::max) >= hi + 2.0;
        alarm += ((if over { 1.0 } else { 0.0 }) - alarm) * (1.0 - (-dt * 3.0).exp());
        let bright = g.brightness as f32 / 100.0;
        clock += dt;
        let mut zones = [[0f32; 3]; 4];
        for z in 0..4 {
            // breathing: slow and deep at rest, quicker and shallower as the load climbs
            let hz = 0.18 + loads[z].clamp(0.0, 100.0) / 100.0 * 0.9;
            phase[z] = (phase[z] + dt * hz * std::f32::consts::TAU) % std::f32::consts::TAU;
            let ripple = z as f32 * 0.55;
            let depth = 0.30 - loads[z].clamp(0.0, 100.0) / 100.0 * 0.12;
            let mut v = if g.thermal_breathe { 1.0 - depth * (0.5 + 0.5 * (phase[0] - ripple).sin()) } else { 1.0 };
            let mut c = heat(temps[z], lo, hi);
            if alarm > 0.01 {
                let p = 0.5 + 0.5 * (clock * 2.2 * std::f32::consts::TAU - z as f32 * 0.8).sin();
                let flash = [255.0, 40.0 + 120.0 * p, 80.0 + 100.0 * p];
                for i in 0..3 {
                    c[i] = c[i] * (1.0 - alarm) + flash[i] * alarm;
                }
                v = v * (1.0 - alarm) + (0.55 + 0.45 * p) * alarm;
            }
            zones[z] = c.map(|x| x * v * bright);
        }
        if g.mirror {
            zones.reverse();
        }
        send(&acer, &shown, zones, &mut sent);
        if crate::lights::has_keyboard() {
            let h = keyart::Thermal { temps: (temps[0], temps[3]), range: (lo, hi), loads: (loads[0], loads[3]), breathe: g.thermal_breathe.then_some(phase[0]), alarm, clock };
            send_keys(keyart::thermal(g.mirror, &h), bright);
        }
        if let Some(rest) = frame.checked_sub(t0.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

pub fn album(acer: Arc<Mutex<Option<Acer>>>, cfg: Arc<Mutex<GlowCfg>>, stop: Arc<AtomicBool>, shown: Arc<Mutex<Zones>>, paused: Arc<AtomicBool>) {
    let mut sent = [[-999f32; 3]; 4];
    let mut cur: Option<[[f32; 3]; 4]> = None; // palette as shown, crossfading to a new cover
    let mut dim = 1f32;
    let started = Instant::now();
    let mut last = Instant::now();
    let frame = Duration::from_millis(40);
    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        let dt = t0.duration_since(last).as_secs_f32().clamp(0.001, 0.2);
        last = t0;
        if paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            sent = [[-999f32; 3]; 4];
            last = Instant::now();
            continue;
        }
        let g = cfg.lock().unwrap().clone();
        let now = crate::media::now();
        let target: [[f32; 3]; 4] = now
            .palette
            .map(|p| p.map(|c| c.map(|v| v as f32)))
            .unwrap_or([[255.0, 40.0, 110.0], [0.0, 170.0, 255.0], [140.0, 60.0, 255.0], [0.0, 220.0, 200.0]]);
        let pal = cur.get_or_insert(target);
        let k = 1.0 - (-dt / 1.5).exp(); // a new cover fades in over a couple of seconds
        for z in 0..4 {
            for i in 0..3 {
                pal[z][i] += (target[z][i] - pal[z][i]) * k;
            }
        }
        // paused or nothing playing: settle to a calmer glow
        let want = if now.playing { 1.0 } else { 0.45 };
        dim += (want - dim) * (1.0 - (-dt * 1.2).exp());
        // the colours drift one zone along every eight seconds, blending smoothly
        let p = started.elapsed().as_secs_f32() / 8.0;
        let (step, f) = (p.floor() as usize, p.fract());
        let f = f * f * (3.0 - 2.0 * f);
        let bright = g.brightness as f32 / 100.0;
        let mut zones = [[0f32; 3]; 4];
        for z in 0..4 {
            let a = pal[(z + step) % 4];
            let b = pal[(z + step + 1) % 4];
            let wave = 0.88 + 0.12 * (started.elapsed().as_secs_f32() * 0.8 + z as f32 * 0.9).sin();
            zones[z] = std::array::from_fn(|i| (a[i] + (b[i] - a[i]) * f) * dim * wave * bright);
        }
        if g.mirror {
            zones.reverse();
        }
        send(&acer, &shown, zones, &mut sent);
        if crate::lights::has_keyboard() {
            send_keys(keyart::flow(g.mirror, pal, p % 4.0, started.elapsed().as_secs_f32()), dim * bright);
        }
        if let Some(rest) = frame.checked_sub(t0.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

// ======================================================================= shared engine
// AppColors, LoadMeter, Battery, Aurora, Fire, Airflow, PowerMode, Daylight and Typing are
// drawn here, one frame every 33 ms, from what the core measures (Live).

use std::sync::atomic::AtomicU32;

/// What the core measured on its last poll, for the effects that show it.
#[derive(Clone, Default)]
pub struct Live {
    pub cpu_t: f32,
    pub gpu_t: f32,
    pub cpu_l: f32,
    pub gpu_l: f32,
    pub cpu_rpm: f32,
    pub gpu_rpm: f32,
    /// -1: no battery
    pub battery: i32,
    pub on_ac: bool,
    pub charging: bool,
    /// the mode running (Performance waits for the charger)
    pub profile: crate::hw::Profile,
    /// Strongest colours of the icon of the app in front
    pub app_palette: Option<[[u8; 3]; 4]>,
}
pub type LiveRef = Arc<Mutex<Live>>;

/// Typing ripple: the keyboard hook counts presses per zone while this is on. Only the zone
/// (which quarter of the keyboard) is counted, never which key.
pub static TYPING_ON: AtomicBool = AtomicBool::new(false);
pub static KEY_HITS: [AtomicU32; 4] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

/// Layers over the lighting, set by the core.
pub static MIC_MUTED: AtomicBool = AtomicBool::new(false);
pub static CAPS_ON: AtomicBool = AtomicBool::new(false);
/// Milliseconds since start of the layer clock, for the layers' own breathing.
static LAYER_T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Puts the layers on top of a frame: Caps Lock tints zone 1 (where the key is), a muted
/// microphone glows red on zone 4.
pub fn layers(mut zones: [[f32; 3]; 4]) -> [[f32; 3]; 4] {
    if is_part() {
        return zones;
    }
    let t = LAYER_T0.get_or_init(Instant::now).elapsed().as_secs_f32();
    // a per-key keyboard shows a game's keys themselves; its zones are for the light bar
    if let Some(l) = crate::gamekeys::now().filter(|_| !crate::lights::has_keyboard()) {
        l.on_zones(&mut zones);
    }
    if CAPS_ON.load(Ordering::Relaxed) {
        zones[0] = mix(zones[0], [235.0, 240.0, 255.0], 0.75);
    }
    if MIC_MUTED.load(Ordering::Relaxed) {
        let b = 0.65 + 0.35 * (t * 2.4).sin();
        zones[3] = mix(zones[3], [255.0 * b, 20.0 * b, 30.0 * b], 0.9);
    }
    zones
}

/// True while a layer is showing, so Static gets redrawn with it.
pub fn layers_active() -> bool {
    CAPS_ON.load(Ordering::Relaxed) || MIC_MUTED.load(Ordering::Relaxed) || crate::gamekeys::now().is_some()
}

pub fn mix(a: [f32; 3], b: [f32; 3], f: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
}

pub fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    a.map(|v| v * k)
}

pub fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [(r + m) * 255.0, (g + m) * 255.0, (b + m) * 255.0]
}

/// A small fast random number generator (xorshift), for Fire's flicker.
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}

const AURORA: [[[f32; 3]; 3]; 4] = [
    [[0.0, 255.0, 140.0], [0.0, 160.0, 255.0], [150.0, 40.0, 255.0]],   // northern lights
    [[255.0, 60.0, 20.0], [255.0, 150.0, 0.0], [255.0, 30.0, 110.0]],   // sunset
    [[0.0, 90.0, 255.0], [0.0, 220.0, 220.0], [0.0, 255.0, 150.0]],     // ocean
    [[255.0, 0.0, 170.0], [120.0, 0.0, 255.0], [0.0, 200.0, 255.0]],    // synthwave
];

/// Daylight: (hour, colour, brightness) through the day.
const DAY: [(f32, [f32; 3], f32); 9] = [
    (0.0, [255.0, 80.0, 20.0], 0.22),
    (5.5, [255.0, 80.0, 20.0], 0.22),
    (7.0, [255.0, 140.0, 60.0], 0.6),
    (9.0, [255.0, 210.0, 160.0], 0.9),
    (12.0, [240.0, 240.0, 255.0], 1.0),
    (17.0, [255.0, 205.0, 150.0], 0.95),
    (19.5, [255.0, 130.0, 50.0], 0.7),
    (22.0, [255.0, 90.0, 25.0], 0.35),
    (24.0, [255.0, 80.0, 20.0], 0.22),
];

pub fn local_hour() -> f32 {
    #[cfg(windows)]
    let (h, m, s) = {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        (t.wHour, t.wMinute, t.wSecond)
    };
    #[cfg(target_os = "linux")]
    let (h, m, s) = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut t);
        (t.tm_hour, t.tm_min, t.tm_sec)
    };
    h as f32 + m as f32 / 60.0 + s as f32 / 3600.0
}

struct Spark {
    origin: f32,
    /// where in that quarter its ring starts on a per-key keyboard: made up, not the key's place
    at: (f32, f32),
    born: f32,
    hue: f32,
}

pub fn run(effect: crate::settings::Effect, acer: Arc<Mutex<Option<Acer>>>, cfg: Arc<Mutex<GlowCfg>>, stop: Arc<AtomicBool>, shown: Arc<Mutex<Zones>>, paused: Arc<AtomicBool>, live: LiveRef) {
    use crate::settings::Effect as E;
    let mut sent = [[-999f32; 3]; 4];
    let mut last = Instant::now();
    let mut clock = 0f32;
    let frame = Duration::from_millis(33);
    // eased readings
    let mut load = None::<f32>;
    let mut temp = 50f32;
    let mut peak = 0f32;
    let mut rpm = None::<f32>;
    let mut chase = 0f32;
    // App colours: palette as shown, crossfading
    let mut pal: Option<[[f32; 3]; 4]> = None;
    // Battery: plugging in flashes once
    let mut was_ac = None::<bool>;
    let mut plug_flash = 0f32;
    // Power mode: the sweep to a new colour
    let mut mode_from = None::<[f32; 3]>;
    let mut mode_to = [0f32; 3];
    let mut sweep = 1f32;
    // Fire
    let mut rng = Rng(0x9E37_79B9);
    let mut flame = [0.6f32; 4];
    let mut flame_goal = [0.6f32; 4];
    let mut flame_next = 0f32;
    let mut burn = 0f32;
    // the effects that need every key
    let mut show = effect.per_key_only().then(|| crate::keyshow::Show::new(0x2545_F491));
    // Typing
    let mut sparks: Vec<Spark> = Vec::new();
    let mut hits_seen: [u32; 4] = std::array::from_fn(|z| KEY_HITS[z].load(Ordering::Relaxed));
    let mut next_hue = 0f32;
    if effect == E::Typing {
        TYPING_ON.store(true, Ordering::Relaxed);
    }
    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        let dt = t0.duration_since(last).as_secs_f32().clamp(0.001, 0.2);
        last = t0;
        if paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            sent = [[-999f32; 3]; 4];
            last = Instant::now();
            continue;
        }
        clock += dt;
        let g = cfg.lock().unwrap().clone();
        let lv = live.lock().unwrap().clone();
        let speed = g.speed.clamp(1, 9) as f32 / 5.0; // 0.2 .. 1.8, 1 in the middle
        let user = g.color.map(|v| v as f32);
        let ease = |cur: &mut Option<f32>, goal: f32, secs: f32| -> f32 {
            let c = cur.get_or_insert(goal);
            *c += (goal - *c) * (1.0 - (-dt / secs).exp());
            *c
        };
        let per_key = crate::lights::has_keyboard();
        let mut keys = None::<keyart::Frame>;
        let mut zones = [[0f32; 3]; 4];
        match effect {
            E::AppColors => {
                let target: [[f32; 3]; 4] = lv
                    .app_palette
                    .map(|p| p.map(|c| c.map(|v| v as f32)))
                    .unwrap_or([user, scale(user, 0.7), user, scale(user, 0.7)]);
                let p = pal.get_or_insert(target);
                let k = 1.0 - (-dt / 0.6).exp();
                for z in 0..4 {
                    p[z] = mix(p[z], target[z], k);
                }
                // the colours drift slowly along the keys
                let pos = clock / 10.0;
                let (step, f) = (pos.floor() as usize, pos.fract());
                let f = f * f * (3.0 - 2.0 * f);
                for z in 0..4 {
                    let wave = 0.9 + 0.1 * (clock * 0.7 + z as f32 * 1.1).sin();
                    zones[z] = scale(mix(p[(z + step) % 4], p[(z + step + 1) % 4], f), wave);
                }
                keys = per_key.then(|| keyart::flow(g.mirror, p, pos % 4.0, clock));
            }
            E::LoadMeter => {
                let (l, t) = match g.meter_src {
                    0 => (lv.cpu_l, lv.cpu_t),
                    1 => (lv.gpu_l, lv.gpu_t),
                    _ => if lv.cpu_l >= lv.gpu_l { (lv.cpu_l, lv.cpu_t) } else { (lv.gpu_l, lv.gpu_t) },
                };
                let v = ease(&mut load, l.clamp(0.0, 100.0), 0.35);
                temp += (t - temp) * (1.0 - (-dt / 1.5).exp());
                // the peak marker holds a moment, then falls slowly
                peak = if v > peak { v } else { (peak - dt * 12.0).max(v) };
                let fill = v / 100.0 * 4.0;
                let c = heat(temp, g.thermal_lo as f32, g.thermal_hi as f32);
                for z in 0..4 {
                    let lit = (fill - z as f32).clamp(0.0, 1.0);
                    zones[z] = mix(scale(c, 0.07), c, lit);
                }
                let pz = ((peak / 100.0 * 4.0).ceil() as usize).clamp(1, 4) - 1;
                if peak > 3.0 {
                    zones[pz] = mix(zones[pz], [255.0, 255.0, 255.0], 0.35);
                }
                keys = per_key.then(|| keyart::meter(g.mirror, v / 100.0, peak / 100.0, c));
            }
            E::Battery => {
                let pct = if lv.battery < 0 { 100.0 } else { lv.battery as f32 };
                if was_ac == Some(false) && lv.on_ac {
                    plug_flash = 1.0;
                }
                was_ac = Some(lv.on_ac);
                let c = if pct > 50.0 {
                    mix([255.0, 170.0, 0.0], [30.0, 255.0, 80.0], ((pct - 50.0) / 20.0).clamp(0.0, 1.0))
                } else {
                    mix([255.0, 25.0, 15.0], [255.0, 170.0, 0.0], ((pct - 15.0) / 20.0).clamp(0.0, 1.0))
                };
                let fill = (pct / 100.0 * 4.0).max(0.35);
                // low on battery: breathe slowly so it's noticed
                let breathe = if !lv.on_ac && pct < 20.0 { 0.6 + 0.4 * (clock * 2.0).sin().abs() } else { 1.0 };
                for z in 0..4 {
                    let lit = (fill - z as f32).clamp(0.0, 1.0);
                    zones[z] = scale(mix(scale(c, 0.06), c, lit), breathe);
                }
                if lv.charging {
                    // light flows up to the charge level, again and again
                    let head = (clock * 1.6 * speed) % (fill + 1.0);
                    for z in 0..4 {
                        let d = (head - z as f32 - 0.5).abs();
                        let band = (1.0 - d).clamp(0.0, 1.0);
                        if (z as f32) < fill {
                            zones[z] = mix(zones[z], [255.0, 255.0, 255.0], band * 0.45);
                        }
                    }
                }
                if plug_flash > 0.0 {
                    plug_flash = (plug_flash - dt * 1.6).max(0.0);
                    for z in 0..4 {
                        zones[z] = mix(zones[z], [60.0, 255.0, 120.0], plug_flash);
                    }
                }
                let flow = lv.charging.then(|| (clock * 0.45 * speed).fract());
                keys = per_key.then(|| keyart::battery(g.mirror, (pct / 100.0).max(0.04), scale(c, breathe), flow, plug_flash));
            }
            E::Aurora => {
                let pal = AURORA[(g.aurora_palette as usize).min(3)];
                for z in 0..4 {
                    let x = z as f32;
                    let u = 0.5
                        + 0.25 * (clock * 0.23 * speed + x * 0.55).sin()
                        + 0.18 * (clock * 0.37 * speed - x * 0.9 + 1.3).sin()
                        + 0.07 * (clock * 0.71 * speed + x * 1.7).sin();
                    let p = (u.clamp(0.0, 1.0)) * 2.0;
                    let (i, f) = ((p.floor() as usize).min(1), p - p.floor().min(1.0));
                    let f = f * f * (3.0 - 2.0 * f);
                    let v = 0.72 + 0.28 * (clock * 0.5 * speed + x * 2.1).sin().abs();
                    zones[z] = scale(mix(pal[i], pal[i + 1], f), v);
                }
                keys = per_key.then(|| keyart::aurora(g.mirror, &pal, clock * speed));
            }
            E::Fire => {
                let heat_l = if g.fire_load { (lv.cpu_l / 100.0).clamp(0.0, 1.0) } else { 0.5 };
                let rate = (0.6 + heat_l) * speed;
                flame_next -= dt * rate;
                if flame_next <= 0.0 {
                    flame_next = 0.08 + rng.next() * 0.1;
                    for z in 0..4 {
                        flame_goal[z] = 0.35 + rng.next() * 0.65;
                    }
                }
                let k = 1.0 - (-dt * 9.0 * rate).exp();
                for z in 0..4 {
                    flame[z] += (flame_goal[z] - flame[z]) * k;
                    let i = (flame[z] * (0.6 + 0.4 * heat_l)).clamp(0.0, 1.0);
                    let c = if i < 0.5 {
                        mix([150.0, 10.0, 0.0], [255.0, 70.0, 0.0], i * 2.0)
                    } else {
                        mix([255.0, 70.0, 0.0], [255.0, 170.0, 30.0], (i - 0.5) * 2.0)
                    };
                    zones[z] = scale(c, 0.45 + 0.55 * i);
                }
                burn += dt * rate;
                keys = per_key.then(|| keyart::fire(g.mirror, burn, heat_l));
            }
            E::Airflow => {
                let r = ease(&mut rpm, (lv.cpu_rpm + lv.gpu_rpm) / 2.0, 1.0);
                if r < 300.0 {
                    // fans stopped: a slow, faint breath
                    let b = 0.12 + 0.08 * (clock * 1.2).sin();
                    zones = [scale(user, b); 4];
                    keys = per_key.then(|| keyart::draw(false, |x, y| scale(user, 0.12 + 0.08 * (clock * 1.2 - x * 2.0 - y).sin())));
                } else {
                    // zones per second: about one at 2000 rpm, four at 6000
                    chase = (chase + dt * (r / 1700.0) * speed) % 5.0;
                    for z in 0..4 {
                        let behind = (chase - z as f32).rem_euclid(5.0);
                        let b = (-behind * 1.4).exp().max(0.07);
                        zones[z] = scale(user, b);
                    }
                    keys = per_key.then(|| keyart::airflow(g.mirror, user, chase));
                }
            }
            E::PowerMode => {
                let want = lv.profile.colour().map(f32::from);
                match mode_from {
                    None => {
                        mode_from = Some(want);
                        mode_to = want;
                    }
                    Some(_) if want != mode_to => {
                        mode_from = Some(mode_to);
                        mode_to = want;
                        sweep = 0.0;
                    }
                    _ => {}
                }
                sweep = (sweep + dt / 0.7).min(1.0);
                let from = mode_from.unwrap_or(want);
                let edge = sweep * 5.0 - 0.5;
                for z in 0..4 {
                    let f = (edge - z as f32).clamp(0.0, 1.0);
                    let mut c = mix(from, mode_to, f);
                    // a bright edge as the new colour passes
                    let near = 1.0 - (edge - z as f32 - 0.5).abs().min(1.0);
                    if sweep < 1.0 {
                        c = mix(c, [255.0, 255.0, 255.0], near * 0.5);
                    }
                    zones[z] = scale(c, 0.9 + 0.1 * (clock * 0.8).sin());
                }
                keys = per_key.then(|| keyart::sweep(g.mirror, scale(from, 0.9), scale(mode_to, 0.9), sweep));
            }
            E::Daylight => {
                let h = local_hour();
                let i = DAY.windows(2).position(|w| h >= w[0].0 && h < w[1].0).unwrap_or(0);
                let (a, b) = (DAY[i], DAY[i + 1]);
                let f = ((h - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
                let c = scale(mix(a.1, b.1, f), a.2 + (b.2 - a.2) * f);
                for z in 0..4 {
                    zones[z] = scale(c, 0.94 + 0.06 * (clock * 0.3 + z as f32).sin());
                }
                keys = per_key.then(|| keyart::daylight(g.mirror, c, h, clock));
            }
            E::Typing => {
                // new presses, per zone
                for z in 0..4 {
                    let n = KEY_HITS[z].load(Ordering::Relaxed);
                    let new = n.wrapping_sub(hits_seen[z]).min(4);
                    hits_seen[z] = n;
                    for _ in 0..new {
                        let hue = if g.typing_style == 0 {
                            next_hue = (next_hue + 47.0) % 360.0;
                            next_hue
                        } else {
                            let (h, _, _) = rgb_to_hsv(user);
                            h + (rng.next() - 0.5) * 30.0
                        };
                        let at = ((z as f32 + 0.25 + 0.5 * rng.next()) / 4.0, 0.25 + 0.5 * rng.next());
                        sparks.push(Spark { origin: z as f32, at, born: clock, hue });
                    }
                }
                if sparks.len() > 40 {
                    sparks.drain(..sparks.len() - 40);
                }
                sparks.retain(|s| clock - s.born < 1.6);
                // resting glow
                let rest = if g.typing_style == 0 { scale(hsv(clock * 12.0, 0.9, 1.0), 0.07) } else { scale(user, 0.08) };
                let spread = 5.0 + 4.0 * speed; // zones per second
                let mut acc = [[0f32; 3]; 4];
                for s in &sparks {
                    let age = clock - s.born;
                    let r = age * spread;
                    for z in 0..4 {
                        let d = (z as f32 - s.origin).abs();
                        // the pressed zone flashes, then a ring travels outwards, each zone it
                        // reaches lighting up in the next colour along: a chain reaction
                        let ring = (-((d - r) * (d - r)) / 0.22).exp();
                        let hit = if d < 0.5 { (-age * 5.0).exp() } else { 0.0 };
                        let k = (ring * (-age * 2.2).exp() + hit).min(1.0);
                        if k > 0.01 {
                            let c = hsv(s.hue + d * 38.0, 0.95, 1.0);
                            for i in 0..3 {
                                acc[z][i] += c[i] * k;
                            }
                        }
                    }
                }
                for z in 0..4 {
                    zones[z] = std::array::from_fn(|i| (rest[i] + acc[z][i]).min(255.0));
                }
                keys = per_key.then(|| {
                    let r: Vec<keyart::Ring> = sparks.iter().map(|s| keyart::Ring { x: s.at.0, y: s.at.1, age: clock - s.born, hue: s.hue }).collect();
                    keyart::rings(g.mirror, &r, rest, spread * 0.7)
                });
            }
            E::Custom => {
                // the middle of each quarter; an average would mix neighbouring colours to mud
                zones = std::array::from_fn(|z| g.custom.colour(clock, (z as f32 + 0.5) / 4.0, 0.5));
                keys = per_key.then(|| keyart::draw(g.mirror, |x, y| g.custom.colour(clock, x, y)));
            }
            _ => {}
        }
        if let Some(show) = &mut show {
            let f = show.step(effect, g.mirror && per_key, dt * speed, user, &AURORA[(g.aurora_palette as usize).min(3)]);
            // four-zone keyboards, the light bar and the logo get each quarter's average
            zones = keyart::quarters(&f);
            keys = per_key.then_some(f);
        }
        let bright = g.brightness as f32 / 100.0;
        let mut zones = zones.map(|c| scale(c, bright));
        if g.mirror {
            zones.reverse();
        }
        send(&acer, &shown, zones, &mut sent);
        if let Some(k) = keys {
            send_keys(k, bright);
        }
        if let Some(rest) = frame.checked_sub(t0.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    if effect == E::Typing {
        TYPING_ON.store(false, Ordering::Relaxed);
    }
}

fn rgb_to_hsv(c: [f32; 3]) -> (f32, f32, f32) {
    let (r, g, b) = (c[0] / 255.0, c[1] / 255.0, c[2] / 255.0);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let h = if d == 0.0 {
        0.0
    } else if mx == r {
        60.0 * (((g - b) / d).rem_euclid(6.0))
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if mx == 0.0 { 0.0 } else { d / mx }, mx)
}
