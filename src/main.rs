#![recursion_limit = "512"]
#![windows_subsystem = "windows"]

mod acpi;
mod appinfo;
mod actions;
mod audio;
mod barart;
mod battery;
mod core;
mod custom;
mod gamekeys;
mod learn;
#[cfg(target_os = "linux")]
mod desktop;
mod extras;
mod fps;
mod fx;
mod glow;
mod gpu;
mod hid;
mod hold;
mod hw;
mod insights;
mod keyart;
mod keymap;
mod keyshow;
mod keys;
mod lights;
mod maker;
#[cfg(target_os = "linux")]
mod linux_app;
#[cfg(target_os = "linux")]
mod linux_check;
mod machine;
mod media;
mod mixer;
mod model;
mod notify;
mod phone;
mod popups;
mod remote;
mod settings;
#[cfg(windows)]
mod setup;
mod sounds;
mod stats;
mod sys;
#[cfg(windows)]
mod uninstall;
mod wheel;

use crate::core::{Cmd, Shared, Telemetry};
use crate::hw::{FanMode, Profile};
use crate::settings::{AppRule, Effect, Settings};
use slint::winit_030::WinitWindowAccessor;
use slint::{Color, ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::Write;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

slint::include_modules!();

// ---------------------------------------------------------------------- logging
pub fn log(msg: &str) {
    let path = settings::dir().join("pulse.log");
    if std::fs::metadata(&path).map(|m| m.len() > 512 * 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let _ = writeln!(f, "[{t}] {msg}");
    }
}

// ---------------------------------------------------------------------- history / graphs
const HIST: usize = 90;
const GW: f32 = 520.0;
const GH: f32 = 150.0;

#[derive(Default)]
struct History {
    cpu_t: VecDeque<f32>,
    cpu_l: VecDeque<f32>,
    gpu_t: VecDeque<f32>,
    gpu_l: VecDeque<f32>,
}

impl History {
    fn push(&mut self, t: &Telemetry) {
        let (cl, gl) = t.stats.map(|s| (s.cpu_load, s.gpu_load)).unwrap_or((
            self.cpu_l.back().copied().unwrap_or(0.0),
            self.gpu_l.back().copied().unwrap_or(0.0),
        ));
        for (q, v) in [(&mut self.cpu_t, t.sensors.cpu_temp), (&mut self.cpu_l, cl), (&mut self.gpu_t, t.sensors.gpu_temp), (&mut self.gpu_l, gl)] {
            q.push_back(v);
            if q.len() > HIST {
                q.pop_front();
            }
        }
    }
}

/// Polyline (and closed fill) in a GW x GH box; newest sample on the right.
fn graph_path(q: &VecDeque<f32>, lo: f32, hi: f32, closed: bool) -> SharedString {
    if q.len() < 2 {
        return SharedString::default();
    }
    let step = GW / (HIST - 1) as f32;
    let x0 = GW - step * (q.len() - 1) as f32;
    let mut s = String::with_capacity(q.len() * 16);
    for (i, v) in q.iter().enumerate() {
        let y = GH - ((v - lo) / (hi - lo)).clamp(0.0, 1.0) * (GH - 6.0) - 3.0;
        s += &format!("{} {:.1} {:.1} ", if i == 0 { "M" } else { "L" }, x0 + step * i as f32, y);
    }
    if closed {
        s += &format!("L {GW:.1} {GH:.1} L {x0:.1} {GH:.1} Z");
    }
    s.into()
}

fn min_max(q: &VecDeque<f32>) -> (f32, f32) {
    let it = q.iter().copied().filter(|v| *v > 0.0);
    (it.clone().fold(f32::MAX, f32::min).min(999.0), it.fold(0.0, f32::max))
}

// ---------------------------------------------------------------------- keyboard layout
fn key_layout(painted: &[(u16, [u8; 3])]) -> Vec<KeyCap> {
    keymap::picture()
        .iter()
        .map(|k| {
            let own = painted.iter().find(|p| p.0 == k.scan && k.scan != 0).map(|p| p.1);
            KeyCap { x: k.x, y: k.y, w: k.w, h: k.h, zone: k.zone as i32, scan: k.scan as i32, painted: own.is_some(), colour: rgb(own.unwrap_or([0; 3])) }
        })
        .collect()
}

// ---------------------------------------------------------------------- colours
fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb_u8(c[0], c[1], c[2])
}
fn from_color(c: Color) -> [u8; 3] {
    [c.red(), c.green(), c.blue()]
}

/// UI accent: the keyboard's current colour, made vivid enough to read.
fn accent_for(s: &Settings, zones: &glow::Zones) -> [f32; 3] {
    let l = &s.lighting;
    let src: Vec<[u8; 3]> = match l.effect {
        Effect::Static => (0..4).filter(|z| l.zone_on[*z]).map(|z| l.zone_colors[z]).collect(),
        Effect::Breathing | Effect::Shifting | Effect::Zoom => vec![l.color],
        Effect::ScreenGlow | Effect::Thermal | Effect::Audio | Effect::AlbumArt | Effect::Mix => zones.iter().copied().filter(|c| c.iter().any(|v| *v > 24)).collect(),
        _ => vec![],
    };
    if src.is_empty() {
        return [1.0, 0.2, 0.345];
    }
    let mut avg = [0f32; 3];
    for c in &src {
        for i in 0..3 {
            avg[i] += c[i] as f32 / 255.0 / src.len() as f32;
        }
    }
    let m = avg[0].max(avg[1]).max(avg[2]).max(1e-3);
    let (h, s, _) = glow::rgb_to_hsv([avg[0] / m, avg[1] / m, avg[2] / m]);
    if s < 0.15 { glow::hsv_to_rgb(0.62, 0.35, 1.0) } else { glow::hsv_to_rgb(h, s.max(0.6), 1.0) }
}

/// Tray icon: a heartbeat line on a night-blue tile; each quarter of the line takes the
/// colour of the keyboard zone under it, so the icon shows the lighting at a glance.
/// Drawn with signed distances, so the edges are anti-aliased without supersampling.
pub fn pulse_icon(n: u32, cols: [[u8; 3]; 4]) -> Vec<[u8; 4]> {
    // the line, in 0..1 tile coordinates
    const PTS: [(f32, f32); 7] = [(0.12, 0.57), (0.31, 0.57), (0.41, 0.22), (0.53, 0.80), (0.61, 0.48), (0.67, 0.57), (0.88, 0.57)];
    let lift = |c: [u8; 3]| -> [f32; 3] {
        let m = c[0].max(c[1]).max(c[2]) as f32;
        if m < 40.0 {
            [131.0, 145.0, 174.0] // zone off: haze
        } else {
            let k = 255.0 / m;
            [c[0] as f32 * k, c[1] as f32 * k, c[2] as f32 * k]
        }
    };
    let zc: Vec<[f32; 3]> = cols.iter().map(|c| lift(*c)).collect();
    let nf = n as f32;
    let px = 1.0 / nf; // one pixel in tile units
    let half_w = 0.075_f32.max(1.3 * px);
    let radius = 0.24;
    let mut out = vec![[0u8; 4]; (n * n) as usize];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = ((x as f32 + 0.5) / nf, (y as f32 + 0.5) / nf);
            // rounded tile
            let (qx, qy) = ((u - 0.5).abs() - (0.5 - radius), (v - 0.5).abs() - (0.5 - radius));
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius;
            let tile_a = (0.5 - outside / px).clamp(0.0, 1.0);
            if tile_a <= 0.0 {
                continue;
            }
            let mut col = [12.0f32, 19.0, 34.0];
            // hairline edge so the tile holds on a dark taskbar
            let edge = (1.0 - (outside / px + 1.0).abs()).clamp(0.0, 1.0) * 0.8;
            for i in 0..3 {
                col[i] += ([42.0, 58.0, 92.0][i] - col[i]) * edge;
            }
            // distance to the line
            let mut d = f32::MAX;
            for w in PTS.windows(2) {
                let ((ax, ay), (bx, by)) = (w[0], w[1]);
                let (dx, dy) = (bx - ax, by - ay);
                let t = (((u - ax) * dx + (v - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                d = d.min(((u - ax - t * dx).powi(2) + (v - ay - t * dy).powi(2)).sqrt());
            }
            // colour along the line: a smooth blend through the four zones
            let f = ((u - 0.12) / 0.76).clamp(0.0, 1.0) * 3.0;
            let (i0, k) = ((f.floor() as usize).min(2), f - f.floor().min(2.0));
            let lc: [f32; 3] = std::array::from_fn(|c| zc[i0][c] + (zc[i0 + 1][c] - zc[i0][c]) * k);
            let glow = (1.0 - (d - half_w) / (3.0 * px).max(0.06)).clamp(0.0, 1.0) * if n <= 24 { 0.12 } else { 0.28 };
            let stroke = (0.5 - (d - half_w) / px).clamp(0.0, 1.0);
            let a = (glow + stroke * (1.0 - glow)).min(1.0);
            for c in 0..3 {
                col[c] += (lc[c] - col[c]) * a;
            }
            // a touch of white in the core keeps dark colours readable
            let core = (0.5 - (d - half_w * 0.35) / px).clamp(0.0, 1.0) * 0.25;
            for c in 0..3 {
                col[c] += (255.0 - col[c]) * core;
            }
            out[(y * n + x) as usize] = [col[0] as u8, col[1] as u8, col[2] as u8, (tile_a * 255.0) as u8];
        }
    }
    out
}

fn tray_image(cols: [[u8; 3]; 4]) -> slint::Image {
    let n = 32u32;
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(n, n);
    for (p, q) in buf.make_mut_slice().iter_mut().zip(pulse_icon(n, cols)) {
        *p = Rgba8Pixel { r: q[0], g: q[1], b: q[2], a: q[3] };
    }
    slint::Image::from_rgba8(buf)
}

fn rainbow4() -> [[u8; 3]; 4] {
    [[255, 40, 60], [255, 200, 30], [40, 220, 120], [60, 110, 255]]
}

// ---------------------------------------------------------------------- app state (UI thread)
struct App {
    ui: Option<AppWindow>,
    tray: Tray,
    sh: Arc<Shared>,
    tx: Sender<Cmd>,
    last: Telemetry,
    hist: History,
    keys: Rc<VecModel<KeyCap>>,
    /// each key's colour now, on per-key keyboards
    live_keys: Rc<VecModel<slint::Color>>,
    live_bar: Rc<VecModel<slint::Color>>,
    extras: extras::Extras,
    /// a keyboard light key is being taught until then
    teach_until: Option<Instant>,
    /// the Turbo button: last press, and the mode to go back to
    #[cfg_attr(not(windows), allow(dead_code))]
    last_turbo: Instant,
    #[cfg_attr(not(windows), allow(dead_code))]
    before_turbo: Option<Profile>,
    anim: Timer,
    accent_timer: Timer,
    toast_timer: Timer,
    accent_cur: [f32; 3],
    accent_from: [f32; 3],
    accent_to: [f32; 3],
    accent_t0: Instant,
    angles: (f32, f32),
    art: Option<machine::Art>,
    anim_last: Instant,
    clock: f32,
    drag: Option<((i32, i32), (i32, i32))>,
    /// the NitroSense key: tapped or held
    nitro: hold::Key,
    /// waiting to see whether it is held
    launch_wait: Timer,
    /// this press of it opened the window
    launch_opened: bool,
    learn_until: Option<Instant>,
    nitro_state: String,
    tray_cols: [[u8; 3]; 4],
    /// cpu temp, gpu temp, cpu load, gpu load as drawn (eased towards the latest readings)
    shown: [f32; 4],
    overlay: Option<Overlay>,
    /// hides the overlay again after a temperature alert brought it up
    overlay_timer: Timer,
    alert_text: String,
    /// apps seen in front lately, offered for game profiles
    recent: Vec<String>,
    /// phone remote server, while switched on
    remote: Option<remote::Remote>,
    /// session reports, cooling health, alerts for the phone
    insights: insights::Insights,
    last_tick: Instant,
    /// frame rate of the app in front, and the last ten seconds' frame times
    fps: Option<f32>,
    fps_hist: VecDeque<Vec<u32>>,
    /// game boost: heavy apps found, and memory in use before closing them
    boost: Vec<actions::Heavy>,
    boost_scanning: bool,
    /// the tray's quick panel, while open
    quick: Option<QuickPanel>,
    quick_timer: Timer,
    quick_shown: Instant,
    quick_closed: Instant,
    tray_click: Instant,
    /// the lock-key pop-up, while it shows
    lock: Option<LockPopup>,
    lock_timer: Timer,
    /// the quick wheel, while open
    wheel: Option<wheel::Wheel>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

impl App {
    fn settings(&self) -> Settings {
        self.sh.settings.lock().unwrap().clone()
    }
    fn edit(&self, f: impl FnOnce(&mut Settings)) {
        let mut s = self.sh.settings.lock().unwrap();
        f(&mut s);
        s.save();
    }
    fn toast(&self, msg: &str) {
        if let Some(ui) = &self.ui {
            let s = ui.global::<S>();
            s.set_toast(msg.into());
            s.set_toast_shown(true);
            let w = ui.as_weak();
            self.toast_timer.start(TimerMode::SingleShot, Duration::from_millis(2400), move || {
                if let Some(ui) = w.upgrade() {
                    ui.global::<S>().set_toast_shown(false);
                }
            });
        }
    }
    fn refresh_tray(&mut self) {
        let s = self.settings();
        self.tray.set_profile(s.profile.index());
        self.tray.set_fan(fan_ui(&s));
        self.tray.set_effect(s.lighting.effect.index());
        let cols = match s.lighting.effect {
            Effect::Static => std::array::from_fn(|z| if s.lighting.zone_on[z] { s.lighting.zone_colors[z] } else { [0; 3] }),
            Effect::Breathing | Effect::Shifting | Effect::Zoom => [s.lighting.color; 4],
            e if e.software() => self.last.zones,
            _ => rainbow4(),
        };
        // a dark keyboard (Screen glow on a black screen, lights off) would draw an invisible icon
        let cols = if cols.iter().flatten().all(|v| *v < 40) { rainbow4() } else { cols };
        let changed = (0..4).any(|z| (0..3).any(|i| (cols[z][i] as i32 - self.tray_cols[z][i] as i32).abs() > 10));
        if changed {
            self.tray_cols = cols;
            self.tray.set_tray_image(tray_image(cols));
        }
        push_quick(self);
    }
    fn retarget_accent(&mut self) {
        let to = accent_for(&self.settings(), &self.last.zones);
        if (0..3).any(|i| (to[i] - self.accent_to[i]).abs() > 0.02) {
            self.accent_from = self.accent_cur;
            self.accent_to = to;
            self.accent_t0 = Instant::now();
            if self.ui.is_some() {
                self.accent_timer.start(TimerMode::Repeated, Duration::from_millis(33), || {
                    with_app(|a| a.step_accent());
                });
            } else {
                self.accent_cur = to;
            }
        }
    }
    fn step_accent(&mut self) {
        let t = (self.accent_t0.elapsed().as_secs_f32() / 0.8).min(1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        for i in 0..3 {
            self.accent_cur[i] = self.accent_from[i] + (self.accent_to[i] - self.accent_from[i]) * e;
        }
        if let Some(ui) = &self.ui {
            ui.global::<S>().set_accent(fcolor(self.accent_cur));
        }
        if t >= 1.0 {
            self.accent_timer.stop();
        }
    }
}

fn fcolor(c: [f32; 3]) -> Color {
    Color::from_rgb_f32(c[0], c[1], c[2])
}
fn fan_idx(m: FanMode) -> i32 {
    match m {
        FanMode::Auto => 0,
        FanMode::Max => 1,
        FanMode::Custom => 2,
    }
}
/// Fan mode as the UI shows it: Custom with the curve switched on is "Curve" (3).
fn fan_ui(st: &Settings) -> i32 {
    if st.fan_mode == FanMode::Custom && st.fan_curve { 3 } else { fan_idx(st.fan_mode) }
}
fn fan_from(i: i32) -> FanMode {
    [FanMode::Auto, FanMode::Max, FanMode::Custom][i.clamp(0, 2) as usize]
}

fn key_name(vk: u32, scan: u32) -> String {
    match vk {
        1.. if cfg!(target_os = "linux") => format!("Key {vk}"),
        0 => "Not set".into(),
        0x2C => format!("Print-code key (scan {scan:#04x})"),
        _ => format!("Key {vk:#04x} (scan {scan:#04x})"),
    }
}

fn launch_desc(st: &Settings) -> String {
    let hw = (!st.launch_hw.is_empty()).then(|| {
        if matches!(st.launch_hw.as_slice(), [0x07, 0x05] | [0x07, 0x04]) {
            format!("the {} key", model::get().acer_app)
        } else {
            format!("Acer key {}", st.launch_hw.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "))
        }
    });
    match (hw, st.launch_vk) {
        (Some(h), 0) => h,
        (Some(h), 0x2C) => format!("{h} + print-code key"),
        (Some(h), vk) => format!("{h} + key {vk:#04x}"),
        (None, vk) => key_name(vk, st.launch_scan),
    }
}

fn nitro_state_text(replace: bool, installed: bool, disabled: bool) -> String {
    let app = model::get().acer_app;
    match (replace, installed, disabled) {
        (true, false, _) => format!("The {app} key opens Pulse."),
        (true, true, true) => format!("The {app} key opens Pulse, and {app} is switched off."),
        (true, true, false) => format!("Switching {app} off. This needs Pulse to run as administrator."),
        (false, _, _) if cfg!(target_os = "linux") => format!("Off: the {app} key switches power modes, and Pulse follows."),
        (false, _, _) => format!("Turn on to make the {app} key open Pulse and switch {app} off."),
    }
}

/// NitroSense key, from any source. Debounced: the key can arrive both as a firmware event
/// and as a key press, which must not open and immediately close the window.
fn launch_pressed(at: Instant) {
    if is_demo() {
        return; // the key belongs to the real Pulse
    }
    with_app(|a| match a.nitro.press(at) {
        hold::Is::First => {
            #[cfg(windows)]
            if a.settings().replace_nitrosense {
                sys::keep_sense_closed();
            }
            a.launch_opened = false;
            if a.wheel.is_some() {
                // pressed in the wheel: Pulse itself
                a.nitro.done();
                wheel::close(a);
                open_window(a);
            } else if wheel::wanted(a) {
                wheel::open(a);
            } else if showing(a) {
                close_window(a);
            } else if wheel::on_hold(a) && (a.settings().launch_vk != 0 || a.nitro.repeats()) {
                let wait = a.nitro.wait().saturating_sub(at.elapsed());
                a.launch_wait.start(TimerMode::SingleShot, wait, || {
                    with_app(|a| {
                        // it did repeat; that news is next in line
                        if !a.nitro.still_down(hold::last_heard()) {
                            launch_tap(a);
                        }
                    });
                });
            } else {
                launch_tap(a);
            }
        }
        hold::Is::Held if wheel::on_hold(a) => {
            a.launch_wait.stop();
            log(&format!("the app key is held, heard {} ms after it went down", a.nitro.since_first(at).as_millis()));
            // the keyboard was slower to repeat than expected: Pulse makes way again
            if std::mem::take(&mut a.launch_opened) {
                close_window(a);
            }
            wheel::open(a);
        }
        _ => {
            // measured: remembered, so a tap needn't wait longer than it has to
            let ms = a.nitro.seen().map_or(0, |d| d.as_millis() as u32);
            if ms != 0 && ms.abs_diff(a.settings().launch_repeat) > 40 {
                log(&format!("the app key repeats after {ms} ms when held"));
                a.edit(|st| st.launch_repeat = ms);
            }
        }
    });
}

fn launch_tap(a: &mut App) {
    a.launch_opened = true;
    open_window(a);
}

#[cfg(windows)]
fn cursor_pos() -> (i32, i32) {
    let mut p = windows::Win32::Foundation::POINT::default();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

#[cfg(not(windows))]
fn cursor_pos() -> (i32, i32) {
    desktop::x11::cursor().unwrap_or_default()
}

/// Linux: the window manager moves the window (X11 and Wayland both offer this); Windows
/// moves it from Pulse's own drag code instead. True when the system took the drag over.
fn system_drag(ui: &AppWindow) -> bool {
    if cfg!(windows) {
        return false;
    }
    ui.window().with_winit_window(|w| w.drag_window().is_ok()).unwrap_or(false)
}

/// What this system lets Pulse do, for the UI. Everything on Windows; on Linux some switches
/// need something the desktop or the installer provides (docs/linux.md), and are hidden without it.
#[cfg(windows)]
fn set_platform(s: &S) {
    s.set_os_name("Windows".into());
    s.set_has_fan_control(model::get().fan_control);
}

#[cfg(target_os = "linux")]
fn set_platform(s: &S) {
    s.set_os_name("Linux".into());
    s.set_has_fan_control(model::get().fan_control);
    s.set_has_overlay(desktop::x11::there());
    s.set_has_sticky(sys::sticky_supported());
    s.set_has_key_lock(keys::available());
    s.set_has_idle(sys::idle_ms().is_some());
    let auto = sys::auto_update();
    s.set_has_updates(auto.is_some());
    s.set_auto_update(auto.unwrap_or(false));
}

// ---------------------------------------------------------------------- telemetry -> UI
fn push_telemetry(ui: &AppWindow, t: &Telemetry, h: &History) {
    let s = ui.global::<S>();
    // cpu/gpu temperature and load are eased towards these values by the animation clock
    s.set_sys_temp(t.sensors.sys_temp);
    s.set_cpu_rpm(t.sensors.cpu_rpm as i32);
    s.set_gpu_rpm(t.sensors.gpu_rpm as i32);
    if let Some(st) = t.stats {
        s.set_cpu_mhz(st.cpu_mhz);
        s.set_gpu_mhz(st.gpu_mhz.unwrap_or(-1.0));
        s.set_ram_used(st.ram_used_gb);
        s.set_ram_total(st.ram_total_gb);
    }
    s.set_battery(t.power.battery_pct);
    s.set_on_ac(t.power.on_ac);
    s.set_charging(t.power.charging);
    s.set_guard_active(t.guard_active);
    s.set_kb_idle_off(t.kb_idle_off);
    s.set_effective_profile(t.effective_profile.index());
    s.set_live_zones(ModelRc::new(VecModel::from(t.zones.iter().map(|c| rgb(*c)).collect::<Vec<_>>())));
    s.set_cpu_temp_path(graph_path(&h.cpu_t, 20.0, 100.0, false));
    s.set_cpu_temp_fill(graph_path(&h.cpu_t, 20.0, 100.0, true));
    s.set_cpu_load_path(graph_path(&h.cpu_l, 0.0, 100.0, false));
    s.set_gpu_temp_path(graph_path(&h.gpu_t, 20.0, 100.0, false));
    s.set_gpu_temp_fill(graph_path(&h.gpu_t, 20.0, 100.0, true));
    s.set_gpu_load_path(graph_path(&h.gpu_l, 0.0, 100.0, false));
    let (a, b) = min_max(&h.cpu_t);
    s.set_cpu_min(a);
    s.set_cpu_max(b);
    let (a, b) = min_max(&h.gpu_t);
    s.set_gpu_min(a);
    s.set_gpu_max(b);
    if let Some(e) = &t.hw_error {
        s.set_hw_error(e.into());
    }
}

fn targets(t: &Telemetry) -> [f32; 4] {
    let (cl, gl) = t.stats.map(|s| (s.cpu_load, s.gpu_load)).unwrap_or((0.0, 0.0));
    [t.sensors.cpu_temp, t.sensors.gpu_temp, cl, gl]
}

/// The laptop's fans and heat pipes.
fn show_machine(a: &mut App) {
    let Some(ui) = &a.ui else { return };
    let t = &a.last.sensors;
    machine::Art::show(&mut a.art, ui, [a.shown[0], a.shown[1]], [t.cpu_rpm, t.gpu_rpm], [a.angles.0, a.angles.1]);
}

fn set_shown(ui: &AppWindow, v: [f32; 4]) {
    let s = ui.global::<S>();
    s.set_cpu_temp(v[0]);
    s.set_gpu_temp(v[1]);
    s.set_cpu_load(v[2]);
    s.set_gpu_load(v[3]);
}

fn on_telemetry(t: Telemetry) {
    with_app(|a| {
        a.hist.push(&t);
        // frame rate of the app in front
        let sample = fps::take(sys::foreground_pid());
        let demo_fps = settings::NO_SAVE.load(std::sync::atomic::Ordering::Relaxed).then_some(a.fps).flatten();
        a.fps = sample.as_ref().map(|f| f.fps).or(demo_fps);
        match &sample {
            Some(f) => {
                a.fps_hist.push_back(f.hist.clone());
                if a.fps_hist.len() > 10 {
                    a.fps_hist.pop_front();
                }
            }
            None => a.fps_hist.clear(),
        }
        // game boost: offer to free memory when a game profile comes on
        let rule_started = t.rule.is_some() && a.last.rule.is_none();
        if rule_started && !sys::is_shell_exe(&t.fg_exe) {
            boost_scan(a, true);
        }
        // session reports, cooling health, low battery
        let st = a.settings();
        let dt = a.last_tick.elapsed().as_secs().clamp(1, 10) as u32;
        a.last_tick = Instant::now();
        if let Some(rep) = a.insights.tick(&t, sample.as_ref(), |exe| st.app_rules.iter().any(|r| r.exe == exe), st.fahrenheit, dt) {
            let hot = if rep.cpu_throttle_secs >= 20 || rep.gpu_throttle_secs >= 20 { ". It slowed down from heat" } else { "" };
            a.toast(&format!("Session report ready: {}, {} min{hot}", insights::pretty(&rep.exe), (rep.secs + 30) / 60));
        }
        if let Some(n) = &t.news {
            a.insights.event("info", "Graphics clocks".into(), n.clone());
            a.toast(n);
        }
        // apps seen in front, for adding game profiles
        let fg = t.fg_exe.clone();
        if !sys::is_shell_exe(&fg) && a.recent.first() != Some(&fg) && !a.settings().app_rules.iter().any(|r| r.exe == fg) {
            a.recent.retain(|r| r != &fg);
            a.recent.insert(0, fg);
            a.recent.truncate(4);
            push_recent(a);
        }
        if let Some(ui) = &a.ui {
            let s = ui.global::<S>();
            s.set_active_rule(t.rule.clone().unwrap_or_default().into());
            let m = media::now();
            let title = if m.artist.is_empty() { m.title.clone() } else { format!("{}, {}", m.title, m.artist) };
            s.set_media_title(title.into());
            s.set_media_palette(ModelRc::new(VecModel::from(m.palette.map(|p| p.iter().map(|c| rgb(*c)).collect::<Vec<_>>()).unwrap_or_default())));
        }
        if let Some((who, temp)) = &t.alert {
            let f = a.settings().fahrenheit;
            let shown = if f { format!("{:.0}°F", temp * 9.0 / 5.0 + 32.0) } else { format!("{temp:.0}°C") };
            a.alert_text = format!("{who} at {shown}");
            a.insights.event("hot", format!("{who} at {shown}"), "Pulse flashed the keyboard red. Check the fans or switch to Max.".into());
            a.toast(&format!("Hot: {}", a.alert_text));
            // bring the overlay up for a while, even if it is switched off
            show_overlay(a);
            a.overlay_timer.start(TimerMode::SingleShot, Duration::from_secs(12), || {
                with_app(|a| {
                    a.alert_text.clear();
                    if a.settings().overlay_on {
                        push_overlay(a);
                    } else {
                        hide_overlay(a);
                    }
                });
            });
        }
        a.last = t;
        // Linux: the kernel's mode key may have changed the power mode (core follows it)
        #[cfg(target_os = "linux")]
        if let Some(ui) = &a.ui {
            ui.global::<S>().set_profile(a.settings().profile.index());
        }
        // Linux: an update replaced Pulse's file; start the new one once nobody is looking
        #[cfg(target_os = "linux")]
        if a.ui.is_none() && a.quick.is_none() && a.last.rule.is_none() && linux_app::updated() {
            log("Pulse was updated, starting the new version");
            let _ = slint::quit_event_loop();
        }
        push_overlay(a);
        phone::push(a);
        a.refresh_tray();
        a.retarget_accent();
        if let Some(ui) = &a.ui {
            push_telemetry(ui, &a.last, &a.hist);
            let (text, bad) = extras::clocks_text(a);
            let s = ui.global::<S>();
            s.set_clocks_now(text.into());
            s.set_clocks_bad(bad);
            s.set_night_now(a.last.night as i32);
            maker::follow_curves(a);
            popups::push_battery(a);
        }
    });
}

fn fill_settings(ui: &AppWindow, st: &Settings) {
    let s = ui.global::<S>();
    let l = &st.lighting;
    s.set_fan_mode(fan_ui(st));
    s.set_fan_cpu(st.fan_cpu as f32);
    s.set_fan_gpu(st.fan_gpu as f32);
    s.set_fan_guard(st.fan_guard);
    s.set_profile(st.profile.index());
    s.set_sync_power(st.sync_windows_power);
    s.set_effect(l.effect.index());
    s.set_zone_colors(ModelRc::new(VecModel::from(l.zone_colors.iter().map(|c| rgb(*c)).collect::<Vec<_>>())));
    s.set_zone_on(ModelRc::new(VecModel::from(l.zone_on.to_vec())));
    s.set_fx_color(rgb(l.color));
    s.set_speed(l.speed as f32);
    s.set_direction(l.direction as i32);
    s.set_brightness(l.brightness as f32);
    s.set_recent(ModelRc::new(VecModel::from(l.recent.iter().map(|c| rgb(*c)).collect::<Vec<_>>())));
    s.set_glow_single(l.glow.single);
    s.set_glow_reaction(l.glow.reaction as i32);
    s.set_glow_punch(l.glow.punch as i32);
    s.set_glow_keep_lit(l.glow.keep_lit);
    s.set_glow_mirror(l.glow.mirror);
    s.set_audio_style(l.glow.audio_style as i32);
    s.set_audio_sens(l.glow.audio_sens as i32);
    s.set_audio_idle(l.glow.audio_idle);
    s.set_thermal_mode(l.glow.thermal_mode as i32);
    s.set_thermal_lo(l.glow.thermal_lo as i32);
    s.set_thermal_hi(l.glow.thermal_hi as i32);
    s.set_thermal_breathe(l.glow.thermal_breathe);
    s.set_meter_src(l.glow.meter_src as i32);
    s.set_aurora_palette(l.glow.aurora_palette as i32);
    s.set_fire_load(l.glow.fire_load);
    s.set_typing_style(l.glow.typing_style as i32);
    s.set_presets(ModelRc::new(VecModel::from(st.presets.iter().map(|p| SharedString::from(p.name.as_str())).collect::<Vec<_>>())));
    s.set_fahrenheit(st.fahrenheit);
    s.set_win_keys(!st.block_win_keys);
    s.set_backlight_timeout(st.backlight_timeout);
    s.set_launch_block(st.launch_block);
    s.set_launch_key(launch_desc(st).into());
    s.set_replace_nitro(st.replace_nitrosense);
    let (cc, cg) = st.curves();
    s.set_curve_cpu(ModelRc::new(VecModel::from(cc.iter().map(|v| *v as f32).collect::<Vec<_>>())));
    s.set_curve_gpu(ModelRc::new(VecModel::from(cg.iter().map(|v| *v as f32).collect::<Vec<_>>())));
    s.set_learn_on(st.learn_on);
    s.set_learn_target(st.learn_target as i32);
    s.set_night_on(st.night_on);
    s.set_night_from(st.night_from as i32);
    s.set_night_to(st.night_to as i32);
    s.set_night_look(st.night_look.as_str().into());
    s.set_night_max(st.night_max as f32);
    s.set_game_keys(st.game_keys);
    s.set_game_color(rgb(st.game_color));
    s.set_rules(rules_model(st));
    s.set_alert_on(st.alert_on);
    s.set_alert_temp(st.alert_temp as i32);
    s.set_notify_flash(st.notify_flash);
    s.set_notify_color(rgb(st.notify_color));
    s.set_overlay_on(st.overlay_on);
    s.set_layer_mic(st.layer_mic);
    s.set_layer_caps(st.layer_caps);
    s.set_layer_battery(st.layer_battery);
    s.set_shortcuts_on(st.shortcuts);
    s.set_wheel_mode(st.wheel as i32);
    s.set_tray_quick(st.tray_quick);
    s.set_overlay_corner(st.overlay_corner as i32);
    s.set_overlay_size(st.overlay_size as i32);
    s.set_overlay_opacity(st.overlay_opacity as f32);
    s.set_overlay_mode_row(st.overlay_mode_row);
    s.set_overlay_fps(st.overlay_fps);
    s.set_overlay_chips(st.overlay_chips);
    s.set_overlay_fans(st.overlay_fans);
    s.set_bar_mode(st.bar.mode as i32);
    s.set_bar_color(rgb(st.bar.color));
    s.set_bar_brightness(st.bar.brightness as f32);
    s.set_bar_fx(st.bar.effect as i32);
    s.set_bar_speed(st.bar.speed as f32);
    s.set_logo_mode(st.logo.mode as i32);
    s.set_logo_color(rgb(st.logo.color));
    s.set_logo_brightness(st.logo.brightness as f32);
    s.set_logo_fx(st.logo.effect as i32);
    s.set_logo_speed(st.logo.speed as f32);
    s.set_oc_when(st.oc_when as i32);
    s.set_oc_core(st.oc_core as f32);
    s.set_oc_mem(st.oc_mem as f32);
    popups::fill(&s, st);
}

fn rules_model(st: &Settings) -> ModelRc<Rule> {
    ModelRc::new(VecModel::from(
        st.app_rules
            .iter()
            .map(|r| {
                appinfo::remember(&r.exe, &r.path);
                Rule {
                    exe: r.exe.clone().into(),
                    name: appinfo::name(&r.exe).into(),
                    icon: appinfo::slint_icon(&r.exe),
                    profile: r.profile as i32,
                    fan: r.fan as i32,
                    effect: r.effect as i32,
                    preset: r.preset.clone().into(),
                    keys: r.keys as i32,
                }
            })
            .collect::<Vec<_>>(),
    ))
}

/// Does Pulse start at sign-in? As last heard; asking the system takes a tenth of a second.
static AUTOSTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Counts the changes made in Pulse, so an answer from before one is dropped.
static AUTOSTART_SET: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn autostart_is(on: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    AUTOSTART.store(on, Relaxed);
    AUTOSTART_SET.fetch_add(1, Relaxed);
}

/// Asks the system in the background and shows the answer in the window.
fn ask_autostart() {
    use std::sync::atomic::Ordering::Relaxed;
    let before = AUTOSTART_SET.load(Relaxed);
    std::thread::spawn(move || {
        let on = sys::autostart_enabled();
        let _ = slint::invoke_from_event_loop(move || {
            if AUTOSTART_SET.load(Relaxed) != before {
                return;
            }
            AUTOSTART.store(on, Relaxed);
            with_app(|a| {
                if let Some(ui) = &a.ui {
                    ui.global::<S>().set_autostart(on);
                }
            });
        });
    });
}

fn push_recent(a: &App) {
    if let Some(ui) = &a.ui {
        let apps: Vec<AppItem> =
            a.recent.iter().map(|r| AppItem { exe: r.as_str().into(), name: appinfo::name(r).into(), icon: appinfo::slint_icon(r) }).collect();
        ui.global::<S>().set_recent_apps(ModelRc::new(VecModel::from(apps)));
    }
}

fn rules_edited(a: &mut App) {
    let st = a.settings();
    a.recent.retain(|r| !st.app_rules.iter().any(|x| &x.exe == r));
    if let Some(ui) = &a.ui {
        ui.global::<S>().set_rules(rules_model(&st));
    }
    push_recent(a);
    let _ = a.tx.send(Cmd::RulesChanged);
}

// ---------------------------------------------------------------------- in-game overlay
/// Set while the overlay's native window is being created, so the window-attributes hook
/// makes it a window that never takes focus and stays off the taskbar.
static OVERLAY_NEXT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn tell_core_visible(a: &App) {
    let _ = a.tx.send(Cmd::Visible(a.ui.is_some() || a.overlay.is_some() || a.wheel.is_some()));
}

fn push_overlay(a: &App) {
    let Some(o) = &a.overlay else { return };
    let t = &a.last;
    o.set_cpu_temp(t.sensors.cpu_temp);
    o.set_gpu_temp(t.sensors.gpu_temp);
    if let Some(st) = t.stats {
        o.set_cpu_load(st.cpu_load);
        o.set_gpu_load(st.gpu_load);
    }
    o.set_cpu_rpm(t.sensors.cpu_rpm as i32);
    o.set_gpu_rpm(t.sensors.gpu_rpm as i32);
    o.set_mode(t.effective_profile.index());
    o.set_fahrenheit(a.settings().fahrenheit);
    o.set_alert(a.alert_text.clone().into());
    o.set_fps(a.fps.map(|f| f.round() as i32).unwrap_or(-1));
    o.set_fps_low(fps_low(a).map(|f| f.round() as i32).unwrap_or(-1));
}

/// Overlay corner (0 top right, 1 top left, 2 bottom right, 3 bottom left) and opacity (0-255).
static OVERLAY_CORNER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static OVERLAY_ALPHA: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(230);

/// What the overlay shows and how big it is, from the settings.
fn overlay_layout(a: &App) {
    let st = a.settings();
    OVERLAY_CORNER.store(st.overlay_corner.min(3), std::sync::atomic::Ordering::Relaxed);
    OVERLAY_ALPHA.store((st.overlay_opacity.clamp(40, 100) as u32 * 255 / 100) as u8, std::sync::atomic::Ordering::Relaxed);
    let Some(o) = &a.overlay else { return };
    // nothing chosen at all would be an empty box: keep the temperatures
    let chips = st.overlay_chips || !(st.overlay_mode_row || st.overlay_fps || st.overlay_fans);
    o.set_show_mode(st.overlay_mode_row);
    o.set_show_fps(st.overlay_fps);
    o.set_show_chips(chips);
    o.set_show_fans(st.overlay_fans);
    o.set_k([0.85, 1.0, 1.25][st.overlay_size.min(2) as usize]);
    let w = o.as_weak();
    Timer::single_shot(Duration::from_millis(60), move || {
        if let Some(o) = w.upgrade() {
            place_overlay(&o);
        }
    });
}

/// The overlay and lighting options in the sheets were changed.
fn extras_changed(a: &mut App) {
    let Some(ui) = &a.ui else { return };
    let s = ui.global::<S>();
    a.edit(|st| {
        st.layer_mic = s.get_layer_mic();
        st.layer_caps = s.get_layer_caps();
        st.layer_battery = s.get_layer_battery();
        st.game_keys = s.get_game_keys();
        st.game_color = from_color(s.get_game_color());
        st.shortcuts = s.get_shortcuts_on();
        st.wheel = s.get_wheel_mode().clamp(0, 2) as u8;
        st.tray_quick = s.get_tray_quick();
        st.overlay_corner = s.get_overlay_corner().clamp(0, 3) as u8;
        st.overlay_size = s.get_overlay_size().clamp(0, 2) as u8;
        st.overlay_opacity = (s.get_overlay_opacity().round() as i32).clamp(40, 100) as u8;
        st.overlay_mode_row = s.get_overlay_mode_row();
        st.overlay_fps = s.get_overlay_fps();
        st.overlay_chips = s.get_overlay_chips();
        st.overlay_fans = s.get_overlay_fans();
    });
    keys::SHORTCUTS.store(a.settings().shortcuts && !is_demo(), std::sync::atomic::Ordering::Relaxed);
    overlay_layout(a);
    // layers show at once
    let _ = a.tx.send(Cmd::ApplyLighting);
}

/// 1 % low frame rate over the last ten seconds.
pub(crate) fn fps_low(a: &App) -> Option<f32> {
    let mut sum = vec![0u32; fps::BUCKETS];
    for h in &a.fps_hist {
        for (s, v) in sum.iter_mut().zip(h) {
            *s += v;
        }
    }
    fps::low_1pct(&sum)
}

/// Looks for heavy background apps (on a worker thread). `offer`: tell the person if there's
/// a lot to gain, as a game has just started.
pub(crate) fn boost_scan(a: &mut App, offer: bool) {
    if a.boost_scanning || settings::NO_SAVE.load(std::sync::atomic::Ordering::Relaxed) {
        return; // demo runs keep their sample list
    }
    a.boost_scanning = true;
    let st = a.settings();
    let mut skip: Vec<String> = st.app_rules.iter().map(|r| r.exe.clone()).collect();
    skip.extend(st.boost_keep.iter().cloned());
    skip.push(a.last.fg_exe.clone());
    std::thread::spawn(move || {
        let found = actions::heavy_apps(&skip);
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|a| {
                a.boost_scanning = false;
                let mb: u32 = found.iter().map(|h| h.mb).sum();
                if offer && mb >= 800 {
                    let gb = mb as f32 / 1024.0;
                    a.insights.event("boost", format!("Game boost: {gb:.1} GB to free"),
                        format!("{} apps are open in the background. Close them from Automate on your phone.", found.len()));
                    a.toast(&format!("Game boost: {} background apps use {gb:.1} GB", found.len()));
                }
                a.boost = found;
                if let Some(ui) = &a.ui {
                    push_boost(ui, &a.boost);
                }
                phone::push(a);
            });
        });
    });
}

pub(crate) fn boost_keep(a: &mut App, exe: &str) {
    let exe = exe.to_string();
    a.edit(|st| {
        if !st.boost_keep.contains(&exe) {
            st.boost_keep.push(exe.clone());
        }
    });
    a.boost.retain(|h| h.exe != exe);
    if let Some(ui) = &a.ui {
        push_boost(ui, &a.boost);
    }
    a.toast(&format!("Game boost will leave {} open", insights::pretty(&exe)));
}

/// Saves the lighting as it is now under `name` (replacing one with that name).
pub(crate) fn save_preset(a: &mut App, name: &str) {
    let mut name = name.chars().take(40).collect::<String>();
    let st = a.settings();
    if name.is_empty() {
        let base = match st.lighting.effect {
            Effect::Static => "Static colours".to_string(),
            e => effect_name(e).to_string(),
        };
        name = base.clone();
        let mut n = 2;
        while st.presets.iter().any(|p| p.name == name) {
            name = format!("{base} {n}");
            n += 1;
        }
    }
    let mut l = st.lighting.clone();
    l.recent.clear();
    a.edit(|st| {
        st.presets.retain(|p| p.name != name);
        st.presets.push(settings::Preset { name: name.clone(), lighting: l });
    });
    if let Some(ui) = &a.ui {
        fill_settings(ui, &a.settings());
    }
    a.toast(&format!("Saved preset {name}"));
}

pub(crate) fn apply_preset(a: &mut App, name: &str) {
    let Some(p) = a.settings().presets.into_iter().find(|p| p.name == name) else { return };
    a.edit(|st| {
        let recent = std::mem::take(&mut st.lighting.recent);
        st.lighting = p.lighting.clone();
        st.lighting.recent = recent;
    });
    let _ = a.tx.send(Cmd::ApplyGlowCfg);
    let _ = a.tx.send(Cmd::ApplyLighting);
    if let Some(ui) = &a.ui {
        fill_settings(ui, &a.settings());
    }
    a.refresh_tray();
    a.retarget_accent();
    a.toast(&format!("{name} lighting"));
}

fn push_boost(ui: &AppWindow, list: &[actions::Heavy]) {
    ui.global::<S>().set_boost_busy(false);
    let s = ui.global::<S>();
    s.set_boost(ModelRc::new(VecModel::from(
        list.iter().map(|h| BoostApp { exe: h.exe.clone().into(), name: insights::pretty(&h.exe).into(), mb: h.mb as i32 }).collect::<Vec<_>>(),
    )));
}

/// Closes heavy apps (asks them to close), then reports how much memory came back.
pub(crate) fn boost_close(a: &mut App, exes: Vec<String>) {
    if exes.is_empty() {
        return;
    }
    if settings::NO_SAVE.load(std::sync::atomic::Ordering::Relaxed) {
        // demo: never close real apps
        a.boost.retain(|h| !exes.contains(&h.exe));
        a.toast(&format!("Demo: would ask {} apps to close", exes.len()));
        return;
    }
    let before = actions::ram_used_mb();
    let mut asked = 0;
    for e in &exes {
        asked += actions::close_app(e);
    }
    a.boost.retain(|h| !exes.contains(&h.exe));
    if let Some(ui) = &a.ui {
        push_boost(ui, &a.boost);
    }
    a.toast(&format!("Asked {} apps to close", exes.len()));
    if asked > 0 {
        Timer::single_shot(Duration::from_secs(6), move || {
            with_app(|a| {
                let freed = before.saturating_sub(actions::ram_used_mb());
                let n = exes.len();
                a.insights.event("boost", format!("Freed {:.1} GB", freed as f32 / 1024.0),
                    format!("{n} apps closed. Any that asked to save are still waiting on the laptop."));
                a.toast(&format!("Game boost freed {:.1} GB", freed as f32 / 1024.0));
                phone::push(a);
            });
        });
    }
}

fn show_overlay(a: &mut App) {
    if a.overlay.is_some() {
        return;
    }
    // it needs a click-through window placed by Pulse, which Wayland only offers through X11
    #[cfg(target_os = "linux")]
    if !desktop::x11::there() {
        return;
    }
    // the attributes hook runs when the window object is made, so flag it around `new`
    OVERLAY_NEXT.store(true, std::sync::atomic::Ordering::Relaxed);
    let made = Overlay::new();
    OVERLAY_NEXT.store(false, std::sync::atomic::Ordering::Relaxed);
    let Ok(o) = made else { return };
    a.overlay = Some(o);
    push_overlay(a);
    overlay_layout(a);
    let o = a.overlay.as_ref().unwrap();
    let _ = o.show();
    for ms in [20u64, 200, 800] {
        let w = o.as_weak();
        Timer::single_shot(Duration::from_millis(ms), move || {
            if let Some(o) = w.upgrade() {
                place_overlay(&o);
            }
        });
    }
    tell_core_visible(a);
}

fn hide_overlay(a: &mut App) {
    if let Some(o) = a.overlay.take() {
        let _ = o.hide();
        drop(o);
        tell_core_visible(a);
        trim_memory();
    }
}

fn place_overlay(o: &Overlay) {
    use std::sync::atomic::Ordering::Relaxed;
    style_overlay(o.window(), OVERLAY_CORNER.load(Relaxed), OVERLAY_ALPHA.load(Relaxed));
}

/// The quick wheel's window. Windows: over the game without its focus. Linux: like the quick
/// panel, a window that takes the focus.
fn new_wheel() -> Option<QuickWheel> {
    let kind = if cfg!(windows) { &OVERLAY_NEXT } else { &QUICK_NEXT };
    kind.store(true, std::sync::atomic::Ordering::Relaxed);
    let made = QuickWheel::new();
    kind.store(false, std::sync::atomic::Ordering::Relaxed);
    made.ok()
}

/// Where the mouse pointer is, or None while it is hidden, as in most games.
#[cfg(windows)]
fn pointer() -> Option<(i32, i32)> {
    use windows::Win32::UI::WindowsAndMessaging::{CURSOR_SHOWING, CURSORINFO, GetCursorInfo};
    let mut c = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, ..Default::default() };
    let shows = unsafe { GetCursorInfo(&mut c) }.is_ok() && c.flags.0 & CURSOR_SHOWING.0 != 0;
    shows.then_some((c.ptScreenPos.x, c.ptScreenPos.y))
}

/// Where the quick wheel opens: at the mouse.
fn wheel_spot() -> Option<(i32, i32)> {
    // dev: PULSE_SPOT=x,y stands for the mouse in a test copy
    if settings::NO_SAVE.load(std::sync::atomic::Ordering::Relaxed)
        && let Ok(v) = std::env::var("PULSE_SPOT")
    {
        return v.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
    }
    #[cfg(windows)]
    return pointer();
    #[cfg(target_os = "linux")]
    return desktop::x11::pointer();
}

/// Top left of the wheel's window when its middle is to be at `spot`, moved just far enough
/// to be whole inside `area` (left, top, right, bottom).
fn around(spot: (i32, i32), size: (i32, i32), scale: f32, area: [i32; 4]) -> (i32, i32) {
    let mid = (wheel::MID * scale).round() as i32;
    ((spot.0 - mid).min(area[2] - size.0).max(area[0]), (spot.1 - mid).min(area[3] - size.1).max(area[1]))
}

/// Around `spot`, or in the middle of the screen. The mouse only counts where a pointer shows:
/// a game that hides it keeps it in the middle, and a shot would be a click on the wheel.
#[cfg(windows)]
fn place_wheel(w: &QuickWheel, spot: Option<(i32, i32)>) {
    let shows = pointer().is_some();
    w.set_mouse(shows);
    // twice: a screen with another scaling changes the window's size as it gets there
    for _ in 0..2 {
        style_overlay_at(w.window(), if shows { 5 } else { 6 }, 255, spot);
    }
}

#[cfg(target_os = "linux")]
fn place_wheel(w: &QuickWheel, spot: Option<(i32, i32)>) {
    let Some(id) = x11_id(w.window()) else { return };
    let sz = w.window().size();
    let scale = w.window().scale_factor();
    desktop::x11::place_wheel(id, (sz.width, sz.height), spot, |s, size, area| around(s, size, scale, area));
}

/// Windows can be put over the app in front.
fn overlay_possible() -> bool {
    #[cfg(target_os = "linux")]
    return desktop::x11::there();
    #[cfg(not(target_os = "linux"))]
    true
}

/// Another app fills the whole screen, without a title bar: most likely a game.
#[cfg(windows)]
fn full_screen() -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows::Win32::UI::WindowsAndMessaging::*;
    if nothing_in_front() {
        return false;
    }
    unsafe {
        let h = GetForegroundWindow();
        let (mut r, mut mi) = (RECT::default(), MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() });
        if GetWindowRect(h, &mut r).is_err() || !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
            return false;
        }
        let m = mi.rcMonitor;
        let title_bar = GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        !title_bar && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

#[cfg(target_os = "linux")]
fn full_screen() -> bool {
    desktop::x11::full_screen()
}

/// Click-through, no focus, in a corner (4: bottom centre, 6: middle; 5: middle, and takes
/// clicks) of the screen the app in front is on.
#[cfg(windows)]
fn style_overlay(window: &slint::Window, corner: u8, alpha: u8) {
    style_overlay_at(window, corner, alpha, None);
}

/// The same, or with the quick wheel around a point on whichever screen that is.
#[cfg(windows)]
fn style_overlay_at(window: &slint::Window, corner: u8, alpha: u8, spot: Option<(i32, i32)>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{COLORREF, HWND};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
    use windows::Win32::UI::WindowsAndMessaging::*;
    let Some(hwnd) = window.with_winit_window(|w| match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }).flatten() else {
        return;
    };
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let (through, no) = if corner == 5 { (0, WS_EX_TRANSPARENT.0) } else { (WS_EX_TRANSPARENT.0, 0) };
        let want = (ex | (through | WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize) & !((WS_EX_APPWINDOW.0 | no) as isize);
        if ex != want {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, want);
        }
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if let Some(at) = spot {
            let mon = MonitorFromPoint(windows::Win32::Foundation::POINT { x: at.0, y: at.1 }, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(mon, &mut mi).as_bool() {
                let (sz, a) = (window.size(), mi.rcWork);
                let (x, y) = around(at, (sz.width as i32, sz.height as i32), window.scale_factor(), [a.left, a.top, a.right, a.bottom]);
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            return;
        }
        let fg = GetForegroundWindow();
        let mon = MonitorFromWindow(if fg.is_invalid() { hwnd } else { fg }, MONITOR_DEFAULTTOPRIMARY);
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let sz = window.size();
            let m = (18.0 * window.scale_factor()) as i32;
            let x = if corner >= 4 { (mi.rcMonitor.left + mi.rcMonitor.right - sz.width as i32) / 2 } else if corner % 2 == 1 { mi.rcMonitor.left + m } else { mi.rcMonitor.right - sz.width as i32 - m };
            let y = if corner >= 5 { (mi.rcMonitor.top + mi.rcMonitor.bottom - sz.height as i32) / 2 } else if corner == 4 { mi.rcMonitor.bottom - sz.height as i32 - m * 6 } else if corner >= 2 { mi.rcMonitor.bottom - sz.height as i32 - m } else { mi.rcMonitor.top + m };
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

#[cfg(target_os = "linux")]
fn style_overlay(window: &slint::Window, corner: u8, alpha: u8) {
    let Some(id) = x11_id(window) else { return };
    let (sz, m) = (window.size(), (18.0 * window.scale_factor()) as i32);
    desktop::x11::style_overlay(id, (sz.width, sz.height), m, corner, alpha);
}

/// The X11 id of one of Pulse's windows (None on a desktop without an X server).
#[cfg(target_os = "linux")]
fn x11_id(w: &slint::Window) -> Option<u32> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    w.with_winit_window(|w| match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(h) => Some(h.window as u32),
        RawWindowHandle::Xcb(h) => Some(h.window.get()),
        _ => None,
    })?
}

fn toggle_overlay(a: &mut App) {
    let on = !a.settings().overlay_on;
    a.edit(|st| st.overlay_on = on);
    if let Some(ui) = &a.ui {
        ui.global::<S>().set_overlay_on(on);
    }
    if on {
        a.overlay_timer.stop();
        show_overlay(a);
    } else {
        hide_overlay(a);
    }
}

// ---------------------------------------------------------------------- window
#[cfg(windows)]
fn hwnd_of(ui: &AppWindow) -> Option<windows::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    ui.window().with_winit_window(|w| match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(windows::Win32::Foundation::HWND(h.hwnd.get() as *mut _)),
        _ => None,
    })?
}

#[cfg(windows)]
fn guard_frame(ui: &AppWindow) {
    if let Some(hwnd) = hwnd_of(ui) {
        unsafe {
            let _ = windows::Win32::UI::Shell::SetWindowSubclass(hwnd, Some(frame_proc), 1, 0);
        }
        FULL_REPAINT.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(windows)]
fn style_window(ui: &AppWindow) {
    use windows::Win32::Graphics::Dwm::*;
    // DWM won't round a frameless window here and a see-through window costs twice the GPU
    // work, so the window region itself is cut to the rounded panel's shape.
    if let Some(hwnd) = hwnd_of(ui) {
        unsafe {
            use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
            let sz = ui.window().size();
            if sz.width == 0 {
                return;
            }
            keep_on_screen(hwnd);
            let d = (28.0 * ui.window().scale_factor()).round() as i32;
            let rgn = CreateRoundRectRgn(0, 0, sz.width as i32 + 1, sz.height as i32 + 1, d, d);
            // the system owns the region from here on
            let _ = SetWindowRgn(hwnd, Some(rgn), true);
            let square = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &square as *const _ as *const _, 4);
            let no_border: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &no_border as *const _ as *const _, 4);
            let dark: i32 = 1;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const _, 4);
            // same id each time, so calling this again doesn't stack handlers
            let _ = windows::Win32::UI::Shell::SetWindowSubclass(hwnd, Some(frame_proc), 1, 0);
            FULL_REPAINT.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// Set when Windows may have painted over the window. The renderer only redraws what
/// changed, so the next animation tick redraws everything.
static FULL_REPAINT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The window keeps a caption style (for snapping and the minimise animation) with no caption
/// area. With a window region, Windows treats it as a classic window and would paint the old
/// grey title bar over Pulse's content when the window is activated or its title or icon is
/// set. These messages are handled without that painting.
#[cfg(windows)]
unsafe extern "system" fn frame_proc(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wp: windows::Win32::Foundation::WPARAM,
    lp: windows::Win32::Foundation::LPARAM,
    _id: usize,
    _data: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::{LPARAM, LRESULT};
    use windows::Win32::UI::Shell::DefSubclassProc;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        match msg {
            // -1: change the active state without repainting the frame
            WM_NCACTIVATE => {
                FULL_REPAINT.store(true, std::sync::atomic::Ordering::Relaxed);
                DefSubclassProc(hwnd, msg, wp, LPARAM(-1))
            }
            WM_NCPAINT => LRESULT(0),
            // the NitroSense key reaching Pulse's own window instead of the keyboard hook
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP if wp.0 == 0xFF || ((lp.0 as usize >> 16) & 0xFF) as u32 == crate::keys::LAUNCH_SCAN.load(std::sync::atomic::Ordering::Relaxed) => {
                let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let scan = ((lp.0 as usize >> 16) & 0xFF) as u32;
                if down && crate::keys::window_key(wp.0 as u32, scan, lp.0 as usize & (1 << 24) != 0) {
                    let _ = slint::invoke_from_event_loop({
                        let at = hold::heard();
                        move || launch_pressed(at)
                    });
                }
                LRESULT(0)
            }
            // undocumented "draw caption / frame" messages that classic windows get on
            // activation and restore (from the taskbar): never draw the old title bar
            0x00AE | 0x00AF => LRESULT(0),
            WM_ACTIVATE | WM_SHOWWINDOW | WM_SIZE | WM_SYSCOMMAND => {
                FULL_REPAINT.store(true, std::sync::atomic::Ordering::Relaxed);
                DefSubclassProc(hwnd, msg, wp, lp)
            }
            WM_SETTEXT | WM_SETICON => {
                // the default handler paints the caption while the window is visible
                let style = GetWindowLongW(hwnd, GWL_STYLE);
                SetWindowLongW(hwnd, GWL_STYLE, style & !(WS_VISIBLE.0 as i32));
                let r = DefSubclassProc(hwnd, msg, wp, lp);
                SetWindowLongW(hwnd, GWL_STYLE, style);
                r
            }
            _ => DefSubclassProc(hwnd, msg, wp, lp),
        }
    }
}

/// Moves the window back inside the work area of its monitor if any part of it hangs out.
#[cfg(windows)]
fn keep_on_screen(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER};
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_err() {
            return;
        }
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
            return;
        }
        let wa = mi.rcWork;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let x = r.left.min(wa.right - w).max(wa.left);
        let y = r.top.min(wa.bottom - h).max(wa.top);
        if x != r.left || y != r.top {
            let _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

/// Linux: the window manager draws and places the window; nothing to style.
#[cfg(not(windows))]
fn style_window(_ui: &AppWindow) {}

#[cfg(not(windows))]
fn guard_frame(_ui: &AppWindow) {}

#[cfg(not(windows))]
fn bring_to_front(ui: &AppWindow) {
    if let Some(id) = x11_id(ui.window()) {
        desktop::x11::activate(id);
    }
}

#[cfg(windows)]
fn bring_to_front(ui: &AppWindow) {
    if let Some(h) = hwnd_of(ui) {
        force_foreground(h);
    }
}

/// Another app's window lies over Pulse's. On Wayland X11 only knows about some windows, so
/// there Pulse counts as covered unless it has the focus.
#[cfg(not(windows))]
fn covered(ui: &AppWindow) -> bool {
    if desktop::desktop() != desktop::Desktop::X11 {
        return !is_foreground(ui);
    }
    x11_id(ui.window()).and_then(desktop::x11::covered).unwrap_or(!is_foreground(ui))
}

#[cfg(windows)]
fn covered(ui: &AppWindow) -> bool {
    hwnd_of(ui).map(covered_by_other_app).unwrap_or(false)
}

#[cfg(not(windows))]
fn nothing_in_front() -> bool {
    desktop::desktop() == desktop::Desktop::X11 && desktop::x11::nothing_in_front()
}

#[cfg(not(windows))]
fn is_foreground(ui: &AppWindow) -> bool {
    ui.window().with_winit_window(|w| w.has_focus()).unwrap_or(false)
}

#[cfg(windows)]
fn is_foreground(ui: &AppWindow) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    hwnd_of(ui).map(|h| unsafe { GetForegroundWindow() } == h).unwrap_or(false)
}

fn open_window(a: &mut App) {
    if let Some(ui) = &a.ui {
        let _ = ui.show();
        ui.window().with_winit_window(|w| {
            w.set_minimized(false);
            w.focus_window();
        });
        bring_to_front(ui);
        FULL_REPAINT.store(true, std::sync::atomic::Ordering::Relaxed);
        return;
    }
    let ui = AppWindow::new().expect("create window");
    // Linux: the window's app id matches pulse-acer.desktop, so the dock and task switcher
    // show Pulse's name and icon (set before the window is first shown)
    #[cfg(target_os = "linux")]
    let _ = slint::set_xdg_app_id("pulse-acer");
    let s = ui.global::<S>();
    let st = a.settings();
    fill_settings(&ui, &st);
    s.set_keys(ModelRc::from(a.keys.clone()));
    s.set_live_keys(ModelRc::from(a.live_keys.clone()));
    s.set_live_bar(ModelRc::from(a.live_bar.clone()));
    s.set_sticky_keys(sys::sticky_keys_enabled());
    s.set_autostart(AUTOSTART.load(std::sync::atomic::Ordering::Relaxed));
    ask_autostart();
    s.set_accent(fcolor(a.accent_cur));
    s.set_reduce_motion(!sys::animations_enabled());
    if let Some(e) = &a.sh.hw_error {
        s.set_hw_error(e.into());
    }
    let m = model::get();
    s.set_model_name(m.name.clone().into());
    s.set_kb_kind(m.keyboard.ui());
    // one-colour keyboards: red on the 2018-19 Nitro 5, white on the rest
    if matches!(m.keyboard, model::Keyboard::SingleColour | model::Keyboard::OwnKey) {
        let red = m.family == model::Family::Nitro;
        s.set_kb_tint(if red { slint::Color::from_rgb_u8(255, 48, 48) } else { slint::Color::from_rgb_u8(238, 243, 255) });
    }
    s.set_has_profiles(m.profiles);
    s.set_acer_app(m.acer_app.into());
    set_platform(&s);
    // the laptop's own switch, where Pulse can't dim the keyboard itself
    if !m.keyboard.settable() {
        s.set_has_idle(m.keyboard == model::Keyboard::OwnKey && m.features.light_timeout);
    }
    #[cfg(target_os = "linux")]
    if let Some(h) = linux_check::current() {
        s.set_help_title(h.title.as_str().into());
        s.set_help_body(h.body.as_str().into());
        s.set_help_command(h.command.as_str().into());
        s.set_help_open(true);
    }
    s.set_version(env!("CARGO_PKG_VERSION").into());
    s.set_nitro_state(a.nitro_state.clone().into());
    extras::push(a);
    extras::show_painted(a);
    push_telemetry(&ui, &a.last, &a.hist);
    a.shown = targets(&a.last);
    set_shown(&ui, a.shown);
    wire(&ui);
    ui.window().on_close_requested(|| {
        Timer::single_shot(Duration::ZERO, || {
            shut_window();
        });
        slint::CloseRequestResponse::KeepWindowShown
    });
    let _ = ui.show();
    // guard the frame at once if the native window exists already, so Windows never gets
    // to paint its title bar; the window is styled fully a moment later (and again in case
    // the first frame came late)
    guard_frame(&ui);
    for ms in [0u64, 30, 250, 900] {
        let w = ui.as_weak();
        Timer::single_shot(Duration::from_millis(ms), move || {
            if let Some(ui) = w.upgrade() {
                style_window(&ui);
            }
        });
    }
    ui.window().with_winit_window(|w| w.focus_window());
    // take focus once the native window exists (a key press doesn't give it to us)
    for ms in [0u64, 60] {
        let w = ui.as_weak();
        Timer::single_shot(Duration::from_millis(ms), move || {
            if let Some(ui) = w.upgrade() {
                bring_to_front(&ui);
            }
        });
    }
    a.anim_last = Instant::now();
    a.anim.start(TimerMode::Repeated, Duration::from_millis(33), || {
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            if FULL_REPAINT.swap(false, std::sync::atomic::Ordering::Relaxed) {
                let s = ui.global::<S>();
                s.set_repaint(!s.get_repaint());
            }
            // nothing to draw while minimised; 2 fps while another window is in front
            if ui.window().with_winit_window(|w| w.is_minimized().unwrap_or(false)).unwrap_or(false) {
                return;
            }
            let since = a.anim_last.elapsed().as_secs_f32();
            if since < 0.5 && !is_foreground(ui) {
                return;
            }
            let dt = since.min(1.0);
            a.anim_last = Instant::now();
            let s = ui.global::<S>();
            a.clock += dt;
            s.set_t(a.clock);
            s.set_beat(!s.get_beat());
            // visual spin: ~2 turns per second at 3000 RPM
            let vis = |rpm: u32| (rpm as f32 * 0.045).min(150.0);
            // at 2 fps they would jump
            if since < 0.5 && !s.get_reduce_motion() {
                a.angles.0 = (a.angles.0 + vis(a.last.sensors.cpu_rpm) * dt) % 360.0;
                a.angles.1 = (a.angles.1 + vis(a.last.sensors.gpu_rpm) * dt) % 360.0;
            }
            // ease the readings here, at our own frame rate: a Slint `animate` on values that
            // change every second would redraw at the display's full refresh rate
            let goal = targets(&a.last);
            let k = 1.0 - (-dt * 5.0).exp();
            let mut moved = false;
            for i in 0..4 {
                let d = goal[i] - a.shown[i];
                if d != 0.0 {
                    // the last bit at once: nobody sees a third of a degree creep in
                    a.shown[i] = if d.abs() < 0.3 { goal[i] } else { a.shown[i] + d * k };
                    moved = true;
                }
            }
            if moved {
                set_shown(ui, a.shown);
            }
            show_machine(a);
            extras::show_live(a);
        });
    });
    a.ui = Some(ui);
    show_machine(a);
    // the apps' names and icons are read from their files: once the window is there
    Timer::single_shot(Duration::from_millis(150), || {
        with_app(|a| push_recent(a));
    });
    phone::fill(a);
    phone::push(a);
    tell_core_visible(a);
}

/// Closing destroys the whole window (renderer, GPU context, textures): the tray keeps ~nothing in memory.
/// "--demo": the second Pulse window with made-up readings.
fn is_demo() -> bool {
    static DEMO: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::args().any(|a| a == "--demo"));
    *DEMO
}

/// The window's close button. Pulse stays in the tray; the demo has no tray icon to come back
/// from, so it ends.
fn shut_window() {
    with_app(close_window);
    if is_demo() {
        let _ = slint::quit_event_loop();
    }
}

fn close_window(a: &mut App) {
    if let Some(ui) = a.ui.take() {
        a.art = None;
        let _ = ui.hide();
        a.anim.stop();
        a.accent_timer.stop();
        a.toast_timer.stop();
        drop(ui);
        tell_core_visible(a);
        trim_memory();
    }
}

#[cfg(not(windows))]
fn trim_memory() {
    // hand freed heap pages back to the system, as EmptyWorkingSet does on Windows
    unsafe {
        libc::malloc_trim(0);
    }
}

#[cfg(windows)]
fn trim_memory() {
    use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

/// The NitroSense key: closes Pulse when it's open with no other app in front of it
/// (it may not have focus: Windows doesn't always give it to a window opened by the key),
/// otherwise opens it or brings it to the front.
/// Open and on screen, whichever app has the keyboard focus.
fn showing(a: &App) -> bool {
    let state = a.ui.as_ref().map(|ui| {
        let minimized = ui.window().with_winit_window(|w| w.is_minimized().unwrap_or(false)).unwrap_or(false);
        let covered = covered(ui);
        (minimized, is_foreground(ui), nothing_in_front(), covered)
    });
    matches!(state, Some((false, fg, empty, covered)) if fg || empty || !covered)
}

/// The NitroSense key reports only that it was pressed, never released (as on Linux, where
/// Acer laptops need the kernel's "force release" for it). Windows then takes it as held
/// down and doesn't report the next press while Pulse is in front, so Pulse sends the
/// release itself right after the press.
#[cfg(windows)]
fn release_key(vk: u32, scan: u32, extended: bool) {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let mut flags = KEYEVENTF_KEYUP | KEYEVENTF_SCANCODE;
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let up = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk as u16), wScan: scan as u16, dwFlags: flags, ..Default::default() } },
    };
    let sent = unsafe { SendInput(&[up], std::mem::size_of::<INPUT>() as i32) };
    let _ = sent;
}

/// True when a window of another app lies over part of Pulse's window.
#[cfg(windows)]
fn covered_by_other_app(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let mut mine = RECT::default();
        if GetWindowRect(hwnd, &mut mine).is_err() {
            return false;
        }
        let mut h = GetWindow(hwnd, GW_HWNDPREV).unwrap_or_default();
        while !h.is_invalid() {
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
            let mut r = RECT::default();
            let solid = IsWindowVisible(h).as_bool()
                && !IsIconic(h).as_bool()
                && cloaked == 0
                && ex & WS_EX_TRANSPARENT.0 == 0
                && pid != std::process::id()
                && GetWindowRect(h, &mut r).is_ok();
            if solid && r.left < mine.right && mine.left < r.right && r.top < mine.bottom && mine.top < r.bottom {
                // a screen-sized see-through layer (game overlays, the taskbar's) isn't covering
                let layered = ex & WS_EX_LAYERED.0 != 0 && ex & WS_EX_NOACTIVATE.0 != 0;
                let shell = nothing_in_front_class(h);
                if !layered && !shell {
                    return true;
                }
            }
            h = GetWindow(h, GW_HWNDPREV).unwrap_or_default();
        }
        false
    }
}

#[cfg(windows)]
fn nothing_in_front_class(h: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
    matches!(String::from_utf16_lossy(&buf[..n]).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW")
}

/// True when the active window is Pulse's own (window, overlay), the desktop or the taskbar.
#[cfg(windows)]
fn nothing_in_front() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() {
            return true;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        pid == std::process::id() || nothing_in_front_class(h)
    }
}

/// Makes the window the active one even when the request came from a key Windows didn't
/// deliver to Pulse (a background process may not take focus on its own).
#[cfg(windows)]
fn force_foreground(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow, ShowWindow, SW_SHOW};
    unsafe {
        let fg = GetForegroundWindow();
        if fg == hwnd {
            return;
        }
        let me = GetCurrentThreadId();
        let other = if fg.is_invalid() { 0 } else { GetWindowThreadProcessId(fg, None) };
        let attached = other != 0 && other != me && AttachThreadInput(other, me, true).as_bool();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        if attached {
            let _ = AttachThreadInput(other, me, false);
        }
        if GetForegroundWindow() != hwnd {
            // Windows lets the process that got the last input take the front: send an
            // unassigned key code (0x0E, no app acts on it) and try again
            use windows::Win32::UI::Input::KeyboardAndMouse::*;
            let key = |up: bool| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0x0E),
                        dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                        ..Default::default()
                    },
                },
            };
            SendInput(&[key(false), key(true)], std::mem::size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

fn apply_lighting_from_ui(a: &mut App) {
    let Some(ui) = &a.ui else { return };
    let s = ui.global::<S>();
    let on: Vec<bool> = s.get_zone_on().iter().collect();
    a.edit(|st| {
        let l = &mut st.lighting;
        for z in 0..4 {
            l.zone_on[z] = on.get(z).copied().unwrap_or(true);
        }
        l.speed = s.get_speed().round().clamp(1.0, 9.0) as u8;
        l.direction = s.get_direction().clamp(1, 2) as u8;
        l.brightness = s.get_brightness().round().clamp(0.0, 100.0) as u8;
    });
    let _ = a.tx.send(Cmd::ApplyLighting);
    a.refresh_tray();
    a.retarget_accent();
}

pub(crate) fn set_effect(a: &mut App, i: i32) {
    let e = Effect::from_index(i);
    a.edit(|st| st.lighting.effect = e);
    if let Some(ui) = &a.ui {
        ui.global::<S>().set_effect(i);
    }
    let _ = a.tx.send(Cmd::ApplyLighting);
    a.refresh_tray();
    a.retarget_accent();
}

/// Brightness before Ctrl+Alt+K switched the lights off.
static LIGHTS_BEFORE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Ctrl+Alt+P / E / K, from anywhere (in a game too).
fn shortcut(a: &mut App, k: keys::Shortcut) {
    let st = a.settings();
    match k {
        keys::Shortcut::PowerMode => {
            let next = model::next_mode(st.profile, 1);
            set_profile(a, next.index());
            // the keyboard answers in the mode's colour, as the window isn't always open
            let _ = a.tx.send(Cmd::Flash(next.colour(), 1));
        }
        keys::Shortcut::Effect => {
            if let Some(next) = step_effect(a, 1) {
                a.toast(&format!("Lighting: {}", effect_name(next)));
            }
        }
        keys::Shortcut::Lights => {
            let b = st.lighting.brightness;
            let to = if b > 0 {
                LIGHTS_BEFORE.store(b, std::sync::atomic::Ordering::Relaxed);
                0
            } else {
                match LIGHTS_BEFORE.load(std::sync::atomic::Ordering::Relaxed) {
                    0 => 100,
                    v => v,
                }
            };
            set_brightness(a, to);
            a.toast(if to == 0 { "Keyboard lights off" } else { "Keyboard lights on" });
        }
    }
}

/// The next (dir 1) or previous (-1) effect this keyboard has.
fn step_effect(a: &mut App, dir: i32) -> Option<Effect> {
    let all: Vec<Effect> = match model::get().keyboard {
        model::Keyboard::None | model::Keyboard::OwnKey => return None,
        model::Keyboard::SingleColour => vec![Effect::Static, Effect::Breathing],
        _ => Effect::ALL.into_iter().filter(|e| !e.per_key_only() || extras::key_lights()).collect(),
    };
    let at = all.iter().position(|e| *e == a.settings().lighting.effect).unwrap_or(0) as i32;
    let next = all[(at + dir).rem_euclid(all.len() as i32) as usize];
    set_effect(a, next.index());
    Some(next)
}

/// The next of the five steps up or down from a brightness.
fn brightness_step(now: u8, up: bool) -> u8 {
    if up { (now / 20 + 1).min(5) * 20 } else { now.div_ceil(20).saturating_sub(1) * 20 }
}

/// Fn + keyboard light. The keyboard changes its light by itself but still reports the old
/// level, so Pulse steps its own brightness and sets that: app and keyboard agree again. Set once
/// and at once: a second write a moment later was visible as a flicker (AN515-58).
fn step_brightness(a: &mut App, up: bool) {
    if !model::get().keyboard.settable() {
        return;
    }
    let to = brightness_step(a.settings().lighting.brightness, up);
    set_brightness(a, to);
    if let Some(q) = &a.quick {
        q.set_brightness(to as f32);
    }
}

#[cfg(test)]
mod tests {
    /// The quick wheel around the mouse: whole on the screen in every corner, also on a second
    /// screen to the left and at another scaling.
    #[test]
    fn wheel_stays_on_the_screen() {
        use super::around;
        let one = [0, 0, 1920, 1032];
        assert_eq!(around((900, 500), (520, 568), 1.0, one), (640, 240));
        assert_eq!(around((900, 500), (650, 710), 1.25, one), (575, 175));
        assert_eq!(around((0, 0), (520, 568), 1.0, one), (0, 0));
        assert_eq!(around((1919, 1079), (520, 568), 1.0, one), (1400, 464));
        assert_eq!(around((-1920, 1300), (520, 568), 1.0, [-1920, 200, 0, 1280]), (-1920, 712));
        // a screen too small for it: from its top left
        assert_eq!(around((300, 300), (780, 852), 1.5, [0, 0, 1366, 768]), (0, 0));
    }

    #[test]
    fn brightness_steps() {
        let walk = |from, up| std::iter::successors(Some(from), |b| Some(super::brightness_step(*b, up))).take(4).collect::<Vec<u8>>();
        assert_eq!(walk(47, true), [47, 60, 80, 100]);
        assert_eq!(walk(47, false), [47, 40, 20, 0]);
        assert_eq!(super::brightness_step(100, true), 100);
        assert_eq!(super::brightness_step(0, false), 0);
    }
}

/// Brightness from the quick panel or Ctrl+Alt+K.
fn set_brightness(a: &mut App, to: u8) {
    a.edit(|s| s.lighting.brightness = to);
    if let Some(ui) = &a.ui {
        ui.global::<S>().set_brightness(to as f32);
    }
    let _ = a.tx.send(Cmd::ApplyGlowCfg);
    let _ = a.tx.send(Cmd::ApplyLighting);
    a.refresh_tray();
}

// ---------------------------------------------------------------------- tray quick panel
static QUICK_NEXT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tray icon clicked: the quick panel (or the window, if the panel is switched off).
/// A second click soon after is a double-click: open the window.
fn tray_clicked(a: &mut App) {
    if !a.settings().tray_quick {
        open_window(a);
        return;
    }
    let double = a.tray_click.elapsed() < Duration::from_millis(450);
    a.tray_click = Instant::now();
    if double {
        hide_quick(a);
        open_window(a);
    } else if a.quick.is_some() {
        hide_quick(a);
    } else if a.quick_closed.elapsed() > Duration::from_millis(350) {
        // (a click on the icon while the panel is open first takes the focus away and closes it)
        show_quick(a);
    }
}

fn show_quick(a: &mut App) {
    QUICK_NEXT.store(true, std::sync::atomic::Ordering::Relaxed);
    let made = QuickPanel::new();
    QUICK_NEXT.store(false, std::sync::atomic::Ordering::Relaxed);
    let Ok(q) = made else { return };
    q.set_model_name(model::get().name.clone().into());
    q.set_modes(extras::modes());
    q.on_set_profile(|i| {
        with_app(|a| set_profile(a, i));
    });
    q.on_set_fan(|i| {
        with_app(|a| set_fan(a, i));
    });
    q.on_step_effect(|d| {
        with_app(|a| {
            step_effect(a, d);
        });
    });
    q.on_brightness_done(|| {
        with_app(|a| {
            let Some(q) = &a.quick else { return };
            let to = q.get_brightness().round().clamp(0.0, 100.0) as u8;
            set_brightness(a, to);
        });
    });
    q.on_open_pulse(|| {
        with_app(|a| {
            hide_quick(a);
            open_window(a);
        });
    });
    a.quick = Some(q);
    push_quick(a);
    let q = a.quick.as_ref().unwrap();
    let _ = q.show();
    a.quick_shown = Instant::now();
    let w = q.as_weak();
    Timer::single_shot(Duration::from_millis(30), move || {
        if let Some(q) = w.upgrade() {
            place_quick(&q);
        }
    });
    // closes once another window takes the focus, like Windows' own panels
    a.quick_timer.start(TimerMode::Repeated, Duration::from_millis(150), || {
        with_app(|a| {
            let Some(q) = &a.quick else { return };
            if a.quick_shown.elapsed() < Duration::from_millis(400) {
                return;
            }
            if !quick_in_front(q) {
                hide_quick(a);
            }
        });
    });
}

fn hide_quick(a: &mut App) {
    a.quick_timer.stop();
    if let Some(q) = a.quick.take() {
        let _ = q.hide();
        drop(q);
        a.quick_closed = Instant::now();
        trim_memory();
    }
}

#[cfg(windows)]
fn quick_in_front(q: &QuickPanel) -> bool {
    quick_hwnd(q) == Some(unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() })
}

#[cfg(target_os = "linux")]
fn quick_in_front(q: &QuickPanel) -> bool {
    q.window().with_winit_window(|w| w.has_focus()).unwrap_or(false)
}

/// By the panel with the tray icon, on the screen the mouse is on, and in front.
#[cfg(target_os = "linux")]
fn place_quick(q: &QuickPanel) {
    let Some(id) = x11_id(q.window()) else { return };
    let (sz, m) = (q.window().size(), (12.0 * q.window().scale_factor()) as i32);
    desktop::x11::place_quick(id, (sz.width, sz.height), m);
}

#[cfg(windows)]
fn quick_hwnd(q: &QuickPanel) -> Option<windows::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    q.window().with_winit_window(|w| match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(windows::Win32::Foundation::HWND(h.hwnd.get() as *mut _)),
        _ => None,
    })?
}

/// Bottom right of the screen the mouse is on, just above the taskbar, and in front.
#[cfg(windows)]
fn place_quick(q: &QuickPanel) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
    use windows::Win32::UI::WindowsAndMessaging::*;
    let Some(hwnd) = quick_hwnd(q) else { return };
    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY), &mut mi).as_bool() {
            let sz = q.window().size();
            let m = (12.0 * q.window().scale_factor()) as i32;
            let wa = mi.rcWork;
            let x = wa.right - sz.width as i32 - m;
            let y = wa.bottom - sz.height as i32 - m;
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE | SWP_SHOWWINDOW);
        }
    }
    force_foreground(hwnd);
}

fn push_quick(a: &App) {
    let Some(q) = &a.quick else { return };
    let st = a.settings();
    let t = &a.last;
    q.set_profile(st.profile.index());
    q.set_running(t.effective_profile.index());
    q.set_fan(fan_ui(&st));
    q.set_effect_name(effect_name(st.lighting.effect).into());
    q.set_lights(model::get().keyboard.settable());
    q.set_brightness(st.lighting.brightness as f32);
    q.set_cpu_temp(t.sensors.cpu_temp);
    q.set_gpu_temp(t.sensors.gpu_temp);
    if let Some(s) = t.stats {
        q.set_cpu_load(s.cpu_load);
        q.set_gpu_load(s.gpu_load);
    }
    q.set_cpu_rpm(t.sensors.cpu_rpm as i32);
    q.set_gpu_rpm(t.sensors.gpu_rpm as i32);
    q.set_battery(t.power.battery_pct);
    q.set_charging(t.power.charging);
    q.set_on_ac(t.power.on_ac);
    q.set_fahrenheit(st.fahrenheit);
}

fn effect_name(e: Effect) -> &'static str {
    [
        "Static", "Breathing", "Neon", "Wave", "Shifting", "Zoom", "Screen glow", "Thermal", "Audio", "Album art",
        "App colours", "Load meter", "Battery", "Aurora", "Fire", "Airflow", "Power mode", "Daylight", "Typing", "Code rain",
        "Fireworks", "Lava lamp", "Starlight", "Snake", "Vortex", "My effect", "Mix",
    ][e.index() as usize]
}

fn set_profile(a: &mut App, i: i32) {
    let p = Profile::from_index(i);
    // the phone or a saved profile may name a mode this laptop doesn't have
    if !model::modes().is_empty() && !model::modes().contains(&p) {
        return;
    }
    a.edit(|st| st.profile = p);
    if let Some(ui) = &a.ui {
        ui.global::<S>().set_profile(i);
    }
    let _ = a.tx.send(Cmd::ApplyProfile);
    a.refresh_tray();
    let msg = if p.needs_charger() && !a.last.power.on_ac {
        format!("{} unlocks when you plug in the charger", p.name())
    } else {
        format!("{} mode", p.name())
    };
    a.toast(&msg);
}

fn set_fan(a: &mut App, i: i32) {
    a.edit(|st| {
        st.fan_mode = fan_from(i.min(2));
        st.fan_curve = i == 3;
    });
    if let Some(ui) = &a.ui {
        ui.global::<S>().set_fan_mode(i);
    }
    let _ = a.tx.send(Cmd::ApplyFan);
    a.refresh_tray();
    a.toast(["Fans on Auto", "Fans on Max", "Custom fan speeds", "Fans follow your curves"][i.clamp(0, 3) as usize]);
}

fn wire(ui: &AppWindow) {
    let s = ui.global::<S>();
    // Windows' own window dragging runs a modal loop that freezes the UI; move it ourselves.
    s.on_drag_begin(|| {
        with_app(|a| {
            if let Some(ui) = &a.ui {
                if system_drag(ui) {
                    return;
                }
                let p = ui.window().position();
                a.drag = Some((cursor_pos(), (p.x, p.y)));
            }
        });
    });
    s.on_drag_move(|| {
        with_app(|a| {
            if let (Some(ui), Some(((cx, cy), (wx, wy)))) = (&a.ui, a.drag) {
                let (x, y) = cursor_pos();
                ui.window().set_position(slint::PhysicalPosition::new(wx + x - cx, wy + y - cy));
            }
        });
    });
    s.on_drag_end(|| {
        with_app(|a| a.drag = None);
    });
    s.on_replace_nitro_changed(|| {
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            let on = ui.global::<S>().get_replace_nitro();
            a.edit(|st| st.replace_nitrosense = on);
            a.toast(if on { "Switching NitroSense off" } else { "NitroSense restored" });
            apply_nitrosense(on);
        });
    });
    s.on_minimize(|| {
        with_app(|a| {
            if let Some(ui) = &a.ui {
                ui.window().with_winit_window(|w| w.set_minimized(true));
            }
        });
    });
    s.on_close(|| {
        Timer::single_shot(Duration::ZERO, shut_window);
    });
    s.on_set_fan_mode(|i| {
        with_app(|a| set_fan(a, i));
    });
    s.on_fan_speeds_done(|| {
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            let s = ui.global::<S>();
            let (c, g) = (s.get_fan_cpu().round() as u8, s.get_fan_gpu().round() as u8);
            a.edit(|st| {
                st.fan_cpu = c;
                st.fan_gpu = g;
            });
            let _ = a.tx.send(Cmd::ApplyFan);
        });
    });
    s.on_fan_guard_changed(|| {
        with_app(|a| {
            let v = a.ui.as_ref().map(|u| u.global::<S>().get_fan_guard()).unwrap_or(true);
            a.edit(|st| st.fan_guard = v);
        });
    });
    s.on_set_profile(|i| {
        with_app(|a| set_profile(a, i));
    });
    s.on_sync_power_changed(|| {
        with_app(|a| {
            let v = a.ui.as_ref().map(|u| u.global::<S>().get_sync_power()).unwrap_or(true);
            a.edit(|st| st.sync_windows_power = v);
            let _ = a.tx.send(Cmd::ApplyProfile);
        });
    });
    s.on_set_effect(|i| {
        with_app(|a| {
            set_effect(a, i);
            if Effect::from_index(i) == Effect::ScreenGlow {
                a.toast("Screen Glow on: your keyboard now follows the screen");
            }
        });
    });
    s.on_lighting_changed(|| {
        with_app(apply_lighting_from_ui);
    });
    s.on_glow_changed(|| {
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            let s = ui.global::<S>();
            a.edit(|st| {
                let g = &mut st.lighting.glow;
                g.single = s.get_glow_single();
                g.reaction = s.get_glow_reaction().clamp(0, 2) as u8;
                g.punch = s.get_glow_punch().clamp(0, 2) as u8;
                g.keep_lit = s.get_glow_keep_lit();
                g.mirror = s.get_glow_mirror();
                g.audio_style = s.get_audio_style().clamp(0, 2) as u8;
                g.audio_sens = s.get_audio_sens().clamp(0, 2) as u8;
                g.audio_idle = s.get_audio_idle();
                g.thermal_mode = s.get_thermal_mode().clamp(0, 1) as u8;
                g.thermal_lo = s.get_thermal_lo().clamp(20, 90) as u8;
                g.thermal_hi = s.get_thermal_hi().clamp(g.thermal_lo as i32 + 10, 105) as u8;
                g.thermal_breathe = s.get_thermal_breathe();
                g.meter_src = s.get_meter_src().clamp(0, 2) as u8;
                g.aurora_palette = s.get_aurora_palette().clamp(0, 3) as u8;
                g.fire_load = s.get_fire_load();
                g.typing_style = s.get_typing_style().clamp(0, 1) as u8;
            });
            let _ = a.tx.send(Cmd::ApplyGlowCfg);
        });
    });
    s.on_pick_color(|target, c| {
        with_app(|a| {
            let col = from_color(c);
            if target >= 10 {
                return maker::color(a, target as usize - 10, col);
            }
            a.edit(|st| {
                let l = &mut st.lighting;
                match target {
                    -1 => l.color = col,
                    5 => {}
                    6 => (st.bar.color, st.bar.mode) = (col, if st.bar.mode == 4 { 4 } else { 2 }),
                    7 => (st.logo.color, st.logo.mode) = (col, if st.logo.mode == 4 { 4 } else { 2 }),
                    4 => l.zone_colors = [col; 4],
                    z => l.zone_colors[z.clamp(0, 3) as usize] = col,
                }
                l.push_recent(col);
            });
            if let Some(ui) = &a.ui {
                fill_settings(ui, &a.settings());
                if target == 5 {
                    ui.global::<S>().set_paint_color(c);
                }
            }
            match target {
                5 => {}
                6 | 7 => {
                    let _ = a.tx.send(Cmd::ApplyExtras);
                }
                _ => apply_lighting_from_ui(a),
            }
        });
    });
    s.on_popups_changed(|hear| {
        with_app(|a| popups::changed(a, hear));
    });
    s.on_lock_try(|| {
        with_app(|a| popups::lock(a, 0, true));
    });
    s.on_wheel_try(|| {
        with_app(wheel::open);
    });
    s.on_mix_set(|z, e| {
        with_app(|a| popups::mix(a, z, e));
    });
    s.on_bat_show(|| {
        with_app(|a| popups::push_battery(a));
    });
    s.on_bat_forget(|| {
        battery::forget();
        with_app(|a| popups::push_battery(a));
    });
    s.on_extras_changed(|| {
        with_app(extras_changed);
    });
    s.on_paint(|x, y, begin| {
        with_app(|a| extras::paint(a, x, y, begin));
    });
    s.on_fx_use(|i| {
        with_app(|a| maker::use_effect(a, i.max(0) as usize));
    });
    s.on_fx_delete(|i| {
        with_app(|a| maker::delete(a, i.max(0) as usize));
    });
    s.on_fx_share(|i| {
        with_app(|a| maker::share(a, i.max(0) as usize));
    });
    s.on_fx_open_file(maker::open_file);
    s.on_maker_begin(|i| {
        with_app(|a| maker::open(a, i));
    });
    s.on_maker_save(|| {
        with_app(maker::save);
    });
    s.on_maker_drop_color(|i| {
        with_app(|a| maker::drop_color(a, i.max(0) as usize));
    });
    s.on_night_changed(|| {
        with_app(maker::night_changed);
    });
    s.on_learn_changed(|on, target| {
        with_app(|a| maker::learn_changed(a, on, target));
    });
    s.on_learn_again(|| {
        with_app(maker::learn_again);
    });
    s.on_learn_keep(|| {
        with_app(maker::learn_keep);
    });
    s.on_paint_clear(|| {
        with_app(extras::paint_clear);
    });
    s.on_lights_changed(|| {
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            let s = ui.global::<S>();
            let cfg = |mode: i32, c, b: f32, fx: i32, speed: f32| lights::LightCfg {
                mode: mode.clamp(0, 4) as u8,
                color: from_color(c),
                brightness: b.round().clamp(0.0, 100.0) as u8,
                effect: fx.clamp(0, barart::Fx::ALL.len() as i32 - 1) as u8,
                speed: speed.round().clamp(1.0, 9.0) as u8,
            };
            let bar = cfg(s.get_bar_mode(), s.get_bar_color(), s.get_bar_brightness(), s.get_bar_fx(), s.get_bar_speed());
            let logo = cfg(s.get_logo_mode(), s.get_logo_color(), s.get_logo_brightness(), s.get_logo_fx(), s.get_logo_speed());
            extras::set_lights(a, bar, logo);
        });
    });
    s.on_set_gpu_mode(|i| {
        with_app(|a| extras::set_gpu_mode(a, i == 1));
    });
    s.on_clocks_changed(|| {
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            let s = ui.global::<S>();
            let (when, core, mem) = (s.get_oc_when(), s.get_oc_core().round() as i32, s.get_oc_mem().round() as i32);
            extras::set_clocks(a, when, core, mem);
        });
    });
    s.on_set_usb_charging(|v| {
        with_app(|a| extras::set_usb_charging(a, v));
    });
    s.on_set_boot_sound(|v| {
        with_app(|a| extras::set_boot_sound(a, v));
    });
    s.on_teach_light_key(|i| {
        with_app(|a| extras::teach(a, (i - 1).clamp(0, 1) as u8));
    });
    s.on_settings_changed(|| {
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            let s = ui.global::<S>();
            a.edit(|st| {
                st.fahrenheit = s.get_fahrenheit();
                st.block_win_keys = !s.get_win_keys();
                st.backlight_timeout = s.get_backlight_timeout();
                st.launch_block = s.get_launch_block();
            });
            let st = a.settings();
            keys::BLOCK_WIN.store(st.block_win_keys, std::sync::atomic::Ordering::Relaxed);
            keys::LAUNCH_BLOCK.store(st.launch_block, std::sync::atomic::Ordering::Relaxed);
        });
    });
    s.on_sticky_changed(|| {
        with_app(|a| {
            if let Some(ui) = &a.ui {
                sys::set_sticky_keys(ui.global::<S>().get_sticky_keys());
            }
        });
    });
    s.on_autostart_changed(|| {
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            let want = ui.global::<S>().get_autostart();
            match sys::set_autostart(want) {
                Ok(()) => {
                    a.edit(|st| st.autostart_set = true);
                    autostart_is(want);
                    a.toast(match (want, cfg!(windows)) {
                        (true, true) => "Pulse will start with Windows",
                        (false, true) => "Pulse won't start with Windows",
                        (true, false) => "Pulse will start when you sign in",
                        (false, false) => "Pulse won't start by itself",
                    })
                }
                Err(e) => {
                    log(&format!("autostart: {e}"));
                    ui.global::<S>().set_autostart(!want);
                    a.toast("Couldn't change start-up setting");
                }
            }
        });
    });
    s.on_learn_key(|| {
        with_app(|a| {
            keys::LEARN_LIGHT.store(0, std::sync::atomic::Ordering::Relaxed);
            keys::LEARNING.store(true, std::sync::atomic::Ordering::Relaxed);
            a.learn_until = Some(Instant::now() + Duration::from_secs(20));
            if let Some(ui) = &a.ui {
                ui.global::<S>().set_learning(true);
            }
            a.toast(&format!("Press the {} key now", model::get().acer_app));
        });
    });
    #[cfg(target_os = "linux")]
    s.on_auto_update_changed(|| {
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            let s = ui.global::<S>();
            let on = !s.get_auto_update();
            match sys::set_auto_update(on) {
                Ok(()) => {
                    s.set_auto_update(on);
                    a.toast(if on { "Pulse updates itself. Checking now" } else { "Pulse won't update itself" });
                }
                Err(e) => {
                    log(&format!("auto-update switch: {e}"));
                    a.toast("Couldn't change the update setting");
                }
            }
        });
    });
    s.on_open_audio(|_| sys::launch_app(sys::AUDIO_APPS[0].1));
    s.on_curve_set(|fan, i, v| {
        with_app(|a| {
            let (i, v) = (i.clamp(0, 4) as usize, v.round().clamp(0.0, 100.0) as u8);
            let mut st = a.sh.settings.lock().unwrap();
            if st.learn_on {
                return; // a learned curve isn't moved by hand
            }
            let c = if fan == 0 { &mut st.curve_cpu } else { &mut st.curve_gpu };
            c[i] = v;
            // keep the curve rising: points to the right never sit lower, to the left never higher
            for j in i + 1..5 {
                c[j] = c[j].max(v);
            }
            for j in 0..i {
                c[j] = c[j].min(v);
            }
            let (cc, gc) = (st.curve_cpu, st.curve_gpu);
            drop(st);
            if let Some(ui) = &a.ui {
                let s = ui.global::<S>();
                s.set_curve_cpu(ModelRc::new(VecModel::from(cc.iter().map(|v| *v as f32).collect::<Vec<_>>())));
                s.set_curve_gpu(ModelRc::new(VecModel::from(gc.iter().map(|v| *v as f32).collect::<Vec<_>>())));
            }
        });
    });
    s.on_curve_done(|| {
        with_app(|a| {
            a.edit(|_| {}); // save
            let _ = a.tx.send(Cmd::ApplyFan);
        });
    });
    s.on_rule_cycle(|i, field| {
        with_app(|a| {
            a.edit(|st| {
                let Some(r) = st.app_rules.get_mut(i as usize) else { return };
                match field {
                    // keep -> each mode this laptop has -> keep
                    0 => {
                        let all = model::modes();
                        let next = if r.profile < 0 { 0 } else { all.iter().position(|p| p.index() == r.profile as i32).map_or(all.len(), |i| i + 1) };
                        r.profile = all.get(next).map_or(-1, |p| p.index() as i8);
                    }
                    1 => r.fan = if r.fan >= 3 { -1 } else { r.fan + 1 },
                    // by the game's name -> each kind -> off
                    3 => r.keys = if r.keys >= gamekeys::KINDS.len() as i8 { -1 } else { r.keys + 1 },
                    _ => {}
                }
            });
            if field == 2 {
                // keep -> screen glow -> thermal -> audio -> album art -> wave -> static -> each preset -> keep
                a.edit(|st| {
                    let mut order: Vec<(i8, String)> = [-1i8, 6, 7, 8, 9, 3, 0].iter().map(|e| (*e, String::new())).collect();
                    order.extend(st.presets.iter().map(|p| (-1, p.name.clone())));
                    let Some(r) = st.app_rules.get_mut(i as usize) else { return };
                    let at = order.iter().position(|(e, p)| *p == r.preset && (!p.is_empty() || *e == r.effect)).unwrap_or(0);
                    let (e, p) = order[(at + 1) % order.len()].clone();
                    r.effect = e;
                    r.preset = p;
                });
            }
            rules_edited(a);
        });
    });
    s.on_rule_remove(|i| {
        with_app(|a| {
            a.edit(|st| {
                if (i as usize) < st.app_rules.len() {
                    st.app_rules.remove(i as usize);
                }
            });
            rules_edited(a);
        });
    });
    s.on_rule_add(|exe| {
        with_app(|a| {
            let exe = exe.to_string();
            a.edit(|st| {
                if !st.app_rules.iter().any(|r| r.exe == exe) {
                    st.app_rules.push(AppRule { exe: exe.clone(), path: appinfo::path_of(&exe).unwrap_or_default(), ..Default::default() });
                }
            });
            rules_edited(a);
            a.toast(&format!("{exe} gets Performance while it's in front"));
        });
    });
    s.on_automate_changed(|| {
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            let s = ui.global::<S>();
            let was = a.settings().overlay_on;
            let on = s.get_overlay_on();
            a.edit(|st| {
                st.alert_on = s.get_alert_on();
                st.alert_temp = s.get_alert_temp().clamp(70, 100) as u8;
                st.notify_flash = s.get_notify_flash();
                st.notify_color = from_color(s.get_notify_color());
                st.overlay_on = on;
            });
            if on && !was {
                a.overlay_timer.stop();
                show_overlay(a);
                a.toast("Overlay on. Ctrl+Alt+O hides it");
            } else if !on && was {
                hide_overlay(a);
            }
        });
    });
    s.on_remote_toggled(|| {
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            let on = ui.global::<S>().get_remote_on();
            a.edit(|st| st.remote_on = on);
            phone::sync(a, settings::NO_SAVE.load(std::sync::atomic::Ordering::Relaxed));
        });
    });
    s.on_remote_new_key(|| {
        with_app(|a| phone::new_key(a, settings::NO_SAVE.load(std::sync::atomic::Ordering::Relaxed)));
    });
    s.on_preset_apply(|i| {
        with_app(|a| {
            let name = a.settings().presets.get(i as usize).map(|p| p.name.clone());
            if let Some(n) = name {
                apply_preset(a, &n);
            }
        });
    });
    s.on_preset_save(|name| {
        with_app(|a| save_preset(a, name.trim()));
    });
    s.on_preset_delete(|i| {
        with_app(|a| {
            a.edit(|st| {
                if (i as usize) < st.presets.len() {
                    st.presets.remove(i as usize);
                }
            });
            if let Some(ui) = &a.ui {
                fill_settings(ui, &a.settings());
            }
        });
    });
    s.on_boost_scan(|| {
        with_app(|a| {
            if let Some(ui) = &a.ui {
                ui.global::<S>().set_boost_busy(true);
            }
            boost_scan(a, false);
        });
    });
    s.on_boost_close(|exe| {
        with_app(|a| boost_close(a, vec![exe.to_string()]));
    });
    s.on_boost_close_all(|| {
        with_app(|a| {
            let all = a.boost.iter().map(|h| h.exe.clone()).collect();
            boost_close(a, all);
        });
    });
    s.on_boost_keep(|exe| {
        with_app(|a| boost_keep(a, exe.as_str()));
    });
    s.on_hex(|c| format!("#{:02X}{:02X}{:02X}", c.red(), c.green(), c.blue()).into());
}

fn learned(a: &mut App) {
    let st = a.settings();
    if let Some(ui) = &a.ui {
        let s = ui.global::<S>();
        s.set_learning(false);
        s.set_launch_key(launch_desc(&st).into());
    }
    a.toast("Got it: that key now opens Pulse");
}

/// Switches NitroSense off (or back on) in the background, then reports the result in Settings.
fn apply_nitrosense(replace: bool) {
    #[cfg(target_os = "linux")]
    acpi::KEY_OPENS_PULSE.store(replace, std::sync::atomic::Ordering::Relaxed);
    #[cfg(windows)]
    keys::APP_KEY_OPENS.store(replace && model::get().family != model::Family::Other, std::sync::atomic::Ordering::Relaxed);
    std::thread::spawn(move || {
        let installed = sys::nitrosense_installed();
        if installed {
            if replace {
                if !sys::nitrosense_disabled() {
                    sys::disable_nitrosense();
                    log("NitroSense switched off");
                }
            } else if sys::nitrosense_disabled() {
                sys::restore_nitrosense();
                log("NitroSense restored");
            }
        }
        let text = nitro_state_text(replace, installed, sys::nitrosense_disabled());
        let _ = slint::invoke_from_event_loop(move || {
            with_app(|a| {
                a.nitro_state = text.clone();
                if let Some(ui) = &a.ui {
                    ui.global::<S>().set_nitro_state(text.into());
                }
            });
        });
    });
}

// ---------------------------------------------------------------------- single instance
/// A Pulse started from a different file (an older build, or the build folder while the
/// installed copy runs) closes the running one and takes over, so a new version always
/// replaces the old one instead of just showing the old window.
fn take_over_other_copies() {
    close_other_pulses(false);
}

/// Ends every other Pulse process; `same_path_too` also ends ones started from this very file.
#[cfg(target_os = "linux")]
pub(crate) use linux_app::{close_other_pulses, single_instance};

#[cfg(windows)]
pub(crate) fn close_other_pulses(same_path_too: bool) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::EnumProcesses;
    use windows::Win32::System::Threading::*;
    let me = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok());
    let my_pid = std::process::id();
    let mut pids = vec![0u32; 4096];
    let mut used = 0u32;
    unsafe {
        if EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut used).is_err() {
            return;
        }
    }
    for &pid in &pids[..(used as usize / 4)] {
        if pid == 0 || pid == my_pid {
            continue;
        }
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) else { continue };
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok() {
                let path = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
                let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                let same = me.as_ref().is_some_and(|m| path.canonicalize().ok().as_ref() == Some(m));
                if name.starts_with("pulse") && name.ends_with(".exe") && (same_path_too || !same) {
                    log(&format!("closing the older Pulse running from {}", path.display()));
                    let _ = TerminateProcess(h, 0);
                    WaitForSingleObject(h, 3000);
                }
            }
            let _ = CloseHandle(h);
        }
    }
}

#[cfg(windows)]
const INSTANCE: windows::core::PCWSTR = windows::core::w!("Local\\PulseControlCenter.Instance");
#[cfg(windows)]
const SHOW: windows::core::PCWSTR = windows::core::w!("Local\\PulseControlCenter.Show");

/// Lets a Pulse started without admin rights (from the Start menu) find the running Pulse
/// and ask it to open its window: SYSTEM and admins get full access, the signed-in person
/// may wait on and signal the objects, and the medium integrity label lets a
/// non-elevated process reach them.
#[cfg(windows)]
fn shared_attributes() -> Option<windows::Win32::Security::SECURITY_ATTRIBUTES> {
    use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    let mut sd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            windows::core::w!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x00100003;;;IU)S:(ML;;NW;;;ME)"),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
        .ok()?;
    }
    // kept for the life of the process, like the objects it protects
    Some(SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() })
}

/// Another Pulse is running in this session.
#[cfg(windows)]
fn instance_running() -> bool {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError};
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, INSTANCE) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => GetLastError() == ERROR_ACCESS_DENIED,
        }
    }
}

/// Asks the running Pulse to open its window. False if it isn't listening (yet).
#[cfg(windows)]
fn signal_show() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    unsafe {
        match OpenEventW(EVENT_MODIFY_STATE, false, SHOW) {
            Ok(ev) => {
                let ok = SetEvent(ev).is_ok();
                let _ = CloseHandle(ev);
                ok
            }
            Err(_) => false,
        }
    }
}

#[cfg(windows)]
pub(crate) fn signal_show_pub() -> bool {
    signal_show()
}

/// Opening the installed Pulse without admin rights (Start menu, taskbar, desktop): the
/// running Pulse opens its window, or the start-up task starts Pulse as administrator
/// (no UAC prompt) and then opens it. Only without the task does Windows ask.
#[cfg(windows)]
fn hand_over() {
    if instance_running() {
        for _ in 0..40 {
            if signal_show() {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        return;
    }
    if sys::task_exists() && sys::run_task() {
        for _ in 0..120 {
            std::thread::sleep(Duration::from_millis(250));
            if signal_show() {
                return;
            }
        }
        return;
    }
    sys::relaunch_elevated("");
}

#[cfg(windows)]
fn single_instance() -> bool {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::*;
    let sa = shared_attributes();
    unsafe {
        let m = CreateMutexW(sa.as_ref().map(|a| a as *const _), true, INSTANCE);
        if m.is_err() || GetLastError() == ERROR_ALREADY_EXISTS {
            signal_show();
            return false;
        }
        std::mem::forget(m);
        let ev = CreateEventW(sa.as_ref().map(|a| a as *const _), false, false, SHOW).unwrap();
        let raw = ev.0 as usize;
        std::thread::spawn(move || {
            let ev = windows::Win32::Foundation::HANDLE(raw as *mut _);
            loop {
                WaitForSingleObject(ev, INFINITE);
                let _ = slint::invoke_from_event_loop(|| {
                    with_app(open_window);
                });
            }
        });
    }
    true
}

/// "pulse.exe --uninstall" (Settings > Apps): removes Pulse and brings Acer's app back as it was.
#[cfg(windows)]
fn uninstall() {
    if !sys::is_elevated() {
        sys::relaunch_elevated("--uninstall");
        return;
    }
    uninstall::run(false);
}

/// Linux: Pulse is removed with its uninstall script (or the package manager).
#[cfg(not(windows))]
fn uninstall() {
    eprintln!("Remove Pulse with: sudo /usr/local/lib/pulse-acer/uninstall.sh (or with your package manager if it came from a package).");
}

// ---------------------------------------------------------------------- main
fn main() {
    // Linux: the system service that watches the keyboard for Pulse (keys/linux.rs)
    #[cfg(target_os = "linux")]
    if std::env::args().nth(1).as_deref() == Some("--key-helper") {
        std::process::exit(keys::helper());
    }
    // Linux: the system service that sets the NVIDIA clocks for Pulse (gpu/linux.rs)
    #[cfg(target_os = "linux")]
    if std::env::args().nth(1).as_deref() == Some("--gpu-clock") {
        std::process::exit(gpu::helper());
    }
    // dev: what each Linux part sees right now, one line each (docs/linux.md, "Reporting")
    #[cfg(target_os = "linux")]
    if std::env::args().any(|a| a == "--check") {
        linux_check::report();
        return;
    }
    // dev: "--icons DIR" writes the icon as raw RGBA at several sizes and colourings
    if let Some(dir) = std::env::args().skip_while(|a| a != "--icons").nth(1) {
        let sets: [(&str, [[u8; 3]; 4]); 4] = [
            ("app", [[63, 208, 255], [95, 240, 184], [255, 194, 75], [255, 45, 111]]),
            ("wave", [[255, 40, 60], [255, 200, 30], [40, 220, 120], [60, 110, 255]]),
            ("red", [[255, 0, 51]; 4]),
            ("glow", [[40, 120, 60], [60, 200, 90], [30, 90, 200], [10, 10, 10]]),
        ];
        for (name, cols) in sets {
            for n in [16u32, 20, 24, 32, 48, 64, 256] {
                let px: Vec<u8> = pulse_icon(n, cols).into_iter().flatten().collect();
                let _ = std::fs::write(std::path::Path::new(&dir).join(format!("{name}_{n}.rgba")), px);
            }
        }
        return;
    }
    // dev check: "--probe FILE" tests audio capture and the notification watcher, then exits
    if let Some(out) = std::env::args().skip_while(|a| a != "--probe").nth(1) {
        let (ntx, nrx) = std::sync::mpsc::channel::<()>();
        notify::start(ntx);
        let audio = audio::probe(4);
        let t0 = Instant::now();
        let mut events = Vec::new();
        while t0.elapsed() < Duration::from_secs(14) {
            if nrx.recv_timeout(Duration::from_millis(200)).is_ok() {
                events.push(format!("{:.1}s", t0.elapsed().as_secs_f32() + 4.0));
            }
        }
        let _ = std::fs::write(out, format!("{audio}
notification events at: {}
", events.join(", ")));
        return;
    }
    // dev check: "--mem FILE" starts each background part in turn and records the memory it adds
    #[cfg(windows)]
    if let Some(out) = std::env::args().skip_while(|a| a != "--mem").nth(1) {
        let private = || {
            use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
            use windows::Win32::System::Threading::GetCurrentProcess;
            let mut c = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..Default::default() };
            unsafe {
                let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, c.cb);
            }
            (c.PrivateUsage / 1048576, c.WorkingSetSize / 1048576)
        };
        let mut rep = vec![format!("start: private, working set MB {:?}", private())];
        let zones = Arc::new(Mutex::new([[0u8; 3]; 4]));
        let cfg = Arc::new(Mutex::new(settings::GlowCfg::default()));
        let none: Arc<Mutex<Option<hw::Acer>>> = Arc::new(Mutex::new(None));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let paused = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let used = || {
            use windows::Win32::Foundation::FILETIME;
            let mut t = [FILETIME::default(); 4];
            let [a, b, c, d] = &mut t;
            unsafe {
                let _ = windows::Win32::System::Threading::GetProcessTimes(windows::Win32::System::Threading::GetCurrentProcess(), a, b, c, d);
            }
            (t[2].dwLowDateTime as f32 + t[3].dwLowDateTime as f32) / 1e4
        };
        let mut m = stats::Monitor::new();
        rep.push(format!("+ loads: {:?}", private()));
        let t = used();
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(100));
            m.sample();
        }
        rep.push(format!("after 20 looks: {:?}, {:.1} ms of processor time each", private(), (used() - t) / 20.0));
        gpu::present();
        rep.push(format!("+ graphics clocks: {:?}", private()));
        media::start();
        std::thread::sleep(Duration::from_secs(4));
        rep.push(format!("+ media: {:?}", private()));
        {
            let (a, c, s, z, p) = (none.clone(), cfg.clone(), stop.clone(), zones.clone(), paused.clone());
            std::thread::spawn(move || audio::run(a, c, s, z, p));
        }
        std::thread::sleep(Duration::from_secs(4));
        rep.push(format!("+ audio: {:?}", private()));
        {
            let (a, c, s, z, p) = (none.clone(), cfg.clone(), stop.clone(), zones.clone(), paused.clone());
            std::thread::spawn(move || glow::run(a, c, s, z, p));
        }
        std::thread::sleep(Duration::from_secs(6));
        rep.push(format!("+ screen glow: {:?}", private()));
        paused.store(true, std::sync::atomic::Ordering::Relaxed);
        std::thread::sleep(Duration::from_secs(4));
        rep.push(format!("glow and audio paused: {:?}", private()));
        trim_memory();
        rep.push(format!("after trim: {:?}", private()));
        let _ = std::fs::write(out, rep.join("
"));
        std::process::exit(0);
    }
    // dev: "--setup-preview" shows the setup window and walks through its steps without changing anything
    let setup_preview = std::env::args().any(|a| a == "--setup-preview");
    // "--demo": Pulse as it looks on a Predator with every light and mode, with made-up
    // readings. It touches no hardware and saves nothing.
    let show_demo = is_demo();
    if show_demo {
        // Safety: nothing else runs yet
        unsafe {
            std::env::set_var("PULSE_FEATURES", "all");
            std::env::set_var("PULSE_KEYBOARD", "perkey");
            std::env::set_var("PULSE_DEMO_STEPS", "4000000000");
        }
    }
    let dev_snapshot = std::env::args().any(|a| a == "--snapshot") || setup_preview || show_demo;
    // dev: "--uninstall-preview" shows the uninstall window and walks through it without changing anything
    #[cfg(windows)]
    if std::env::args().any(|a| a == "--uninstall-preview") {
        uninstall::run(true);
        return;
    }
    if std::env::args().any(|a| a == "--uninstall") {
        uninstall();
        return;
    }
    // PULSE_NO_SETUP=1: run this build where it is (development), taking over from other copies
    #[cfg(windows)]
    let dev_run = std::env::var_os("PULSE_NO_SETUP").is_some();
    // not the installed copy: this is the setup (Pulse-Setup.exe)
    #[cfg(windows)]
    let setup = !dev_snapshot && !dev_run && !sys::running_installed_copy();
    #[cfg(windows)]
    {
        if setup && !sys::is_elevated() {
            sys::relaunch_elevated("");
            return;
        }
        if !setup && !dev_snapshot && !sys::is_elevated() {
            if dev_run {
                sys::relaunch_elevated("");
            } else {
                hand_over();
            }
            return;
        }
        if dev_run {
            take_over_other_copies();
        }
        if !setup && !dev_snapshot && !single_instance() {
            return;
        }
        if !setup && !dev_snapshot {
            // a crash of the main thread starts Pulse again through its task, so the
            // NitroSense key keeps working (other threads' panics don't end Pulse)
            std::panic::set_hook(Box::new(|info| {
                log(&format!("crashed: {info}"));
                if std::thread::current().name() == Some("main") {
                    use std::os::windows::process::CommandExt;
                    let _ = std::process::Command::new("cmd")
                        .args(["/c", "ping -n 6 127.0.0.1 >nul & schtasks /Run /TN \"Pulse Control Center\""])
                        .creation_flags(0x0800_0000 | 0x0000_0008)
                        .spawn();
                }
            }));
        }
    }
    // Linux: no installer and no elevation. Pulse runs as the signed-in person, with the udev
    // rule giving it the hardware files (docs/linux.md); a second start opens the first one's window.
    #[cfg(not(windows))]
    let setup = false;
    #[cfg(not(windows))]
    {
        if std::env::var_os("PULSE_NO_SETUP").is_some() {
            take_over_other_copies();
        }
        if !dev_snapshot {
            linux_app::join_group();
        }
        if !dev_snapshot && !single_instance() {
            return;
        }
        if !dev_snapshot {
            let since = Instant::now();
            std::panic::set_hook(Box::new(move |info| {
                log(&format!("crashed: {info}"));
                if std::thread::current().name() == Some("main") {
                    linux_app::start_again(since);
                }
            }));
        }
    }
    log("Pulse starting");
    // the overlay's window must never take focus from a game, nor show in the taskbar
    // the software renderer keeps the GPU driver (~150 MB) out of Pulse; PULSE_RENDERER=femtovg uses the GPU
    let renderer = std::env::var("PULSE_RENDERER").unwrap_or_else(|_| "software".into());
    let selector = slint::BackendSelector::new().renderer_name(renderer);
    // Linux: X11 windows wherever there is an X server (XWayland on Wayland desktops). Wayland
    // itself lets no program place a window, so the overlay and the quick panel need this.
    // PULSE_WAYLAND=1 uses Wayland directly, without those two.
    #[cfg(target_os = "linux")]
    let selector = if std::env::var_os("PULSE_WAYLAND").is_none() && desktop::x11::there() {
        use slint::winit_030::winit::{event_loop::EventLoop, platform::x11::EventLoopBuilderExtX11};
        let mut b = EventLoop::with_user_event();
        b.with_x11();
        selector.with_winit_event_loop_builder(b)
    } else {
        selector
    };
    if let Ok(sel) = selector
        .with_winit_window_attributes_hook(|attrs| {
            if OVERLAY_NEXT.load(std::sync::atomic::Ordering::Relaxed) {
                #[cfg(windows)]
                use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
                let attrs = attrs.with_active(false);
                #[cfg(windows)]
                let attrs = attrs.with_skip_taskbar(true);
                // X11: not the window manager's business, so it stays above everything where
                // Pulse puts it, and never takes the focus
                #[cfg(target_os = "linux")]
                use slint::winit_030::winit::platform::x11::WindowAttributesExtX11;
                #[cfg(target_os = "linux")]
                let attrs = attrs.with_override_redirect(true);
                attrs
            } else if QUICK_NEXT.load(std::sync::atomic::Ordering::Relaxed) {
                #[cfg(windows)]
                use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
                #[cfg(windows)]
                let attrs = attrs.with_skip_taskbar(true);
                attrs
            } else {
                attrs
            }
        })
        .select()
    {
        let _ = sel;
    } else {
        log("backend selector failed");
    }
    #[cfg(windows)]
    if setup || setup_preview {
        setup::run(setup_preview);
        return;
    }
    #[cfg(not(windows))]
    let _ = (setup, setup_preview);
    // the NitroSense / PredatorSense key arrives as a firmware event (see hw::enable_hotkeys), a
    // key press or a report of Acer's own key device (keys.rs), depending on the model
    let (mut settings, existed) = Settings::load();
    // a snapshot without admin rights shows sample data only: no "access denied" line
    let (acer, hw_error) = match hw::Acer::open() {
        Ok(a) => {
            // Linux: parts Pulse can read but not change (no udev rule yet)
            let notice = a.notice();
            if let Some(n) = &notice {
                log(n);
            }
            (Some(a), notice)
        }
        Err(_) if dev_snapshot && !sys::is_elevated() => (None, None),
        Err(e) => {
            log(&format!("hardware: {e}"));
            (None, Some(e))
        }
    };
    // Linux: what to do when the acer-wmi interface is missing or Pulse may not change it
    #[cfg(target_os = "linux")]
    if !dev_snapshot {
        linux_check::init(acer.is_some(), &acer.as_ref().map(|a| a.locked()).unwrap_or_default());
    }
    let hw_ok = hw_error.is_none();
    let machine = model::init(acer.as_ref());
    // a one-colour keyboard has only Static and Breathing
    if machine.keyboard == model::Keyboard::SingleColour && !matches!(settings.lighting.effect, Effect::Static | Effect::Breathing) {
        settings.lighting.effect = Effect::Static;
    }
    // a keyboard only its own key sets: its "off when idle" stays as the laptop has it, until changed
    if machine.keyboard == model::Keyboard::OwnKey && !settings.own_timeout_read {
        if let Some(on) = acer.as_ref().and_then(|a| a.light_timeout()) {
            settings.backlight_timeout = on;
            settings.own_timeout_read = true;
        }
    }
    // a mode saved while Pulse still took it for one this laptop has
    if acer.is_some() {
        settings.profile = settings.profile.nearest(&machine.features.modes);
    }
    keys::LAUNCH_VK.store(settings.launch_vk, std::sync::atomic::Ordering::Relaxed);
    keys::LAUNCH_SCAN.store(settings.launch_scan, std::sync::atomic::Ordering::Relaxed);
    let repeats = (settings.launch_repeat != 0).then(|| Duration::from_millis(settings.launch_repeat as u64));
    keys::LAUNCH_BLOCK.store(settings.launch_block, std::sync::atomic::Ordering::Relaxed);
    keys::BLOCK_WIN.store(settings.block_win_keys && !show_demo, std::sync::atomic::Ordering::Relaxed);
    keys::SHORTCUTS.store(settings.shortcuts && !show_demo, std::sync::atomic::Ordering::Relaxed);
    keys::LOCK_POPUP.store(settings.lock_popup && !dev_snapshot, std::sync::atomic::Ordering::Relaxed);
    keys::set_light_keys(settings.light_keys);
    keys::expect_light_keys(settings.light_keys_seen || machine.family != model::Family::Other);
    let sh = Arc::new(Shared { settings: Mutex::new(settings), acer: Arc::new(Mutex::new(acer)), hw_error });

    // keyboard hook -> UI thread
    #[cfg(target_os = "linux")]
    if !dev_snapshot {
        acpi::KEY_OPENS_PULSE.store(sh.settings.lock().unwrap().replace_nitrosense, std::sync::atomic::Ordering::Relaxed);
        desktop::start();
    }
    let (ktx, krx) = std::sync::mpsc::channel();
    let ktx_hw = ktx.clone();
    keys::start(ktx);
    std::thread::spawn(move || {
        while let Ok(ev) = krx.recv() {
            let _ = slint::invoke_from_event_loop(move || match ev {
                keys::KeyEvent::Launch(at) => launch_pressed(at),
                #[cfg(windows)]
                keys::KeyEvent::Release(vk, scan, extended) => release_key(vk, scan, extended),
                #[cfg(not(windows))]
                keys::KeyEvent::Release(..) => {}
                keys::KeyEvent::Overlay => {
                    with_app(toggle_overlay);
                }
                keys::KeyEvent::Shortcut(k) => {
                    with_app(|a| shortcut(a, k));
                }
                keys::KeyEvent::Learned(vk, scan) => {
                    with_app(|a| {
                        a.edit(|st| {
                            st.launch_vk = vk;
                            st.launch_scan = scan;
                        });
                        keys::LAUNCH_VK.store(vk, std::sync::atomic::Ordering::Relaxed);
                        keys::LAUNCH_SCAN.store(scan, std::sync::atomic::Ordering::Relaxed);
                        // a firmware event from the same key may follow within a moment
                        a.learn_until = Some(Instant::now() + Duration::from_millis(800));
                        a.nitro.skip(Instant::now());
                        learned(a);
                    });
                }
                keys::KeyEvent::Backlight(up) => {
                    with_app(|a| {
                        if extras::stop_teaching(a) {
                            a.toast("Pulse already knows that key");
                            return;
                        }
                        if !up && !a.settings().light_keys_seen {
                            a.edit(|st| st.light_keys_seen = true);
                        }
                        step_brightness(a, up)
                    });
                }
                keys::KeyEvent::LearnedLight(brighter, code) => {
                    with_app(|a| extras::taught(a, brighter, code));
                }
                keys::KeyEvent::Wheel => {
                    with_app(wheel::toggle);
                }
                keys::KeyEvent::WheelKey(k) => {
                    with_app(|a| wheel::key(a, k));
                }
                keys::KeyEvent::Lock(which, on) => {
                    with_app(|a| popups::lock(a, which, on));
                }
                keys::KeyEvent::Hardware(bytes) => {
                    let hex = bytes.iter().take(8).map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ");
                    log(&format!("hardware key event: {hex}"));
                    if !acpi::is_key_like(&bytes) {
                        // the charger: the laptop can say so before the system does
                        sounds::hush();
                        return;
                    }
                    let sig = acpi::signature(&bytes);
                    let learning = with_app(|a| a.learn_until.is_some_and(|t| Instant::now() < t)).unwrap_or(false);
                    if learning {
                        with_app(|a| {
                            let key_part = !keys::LEARNING.load(std::sync::atomic::Ordering::Relaxed);
                            a.edit(|st| {
                                st.launch_hw = sig.clone();
                                if !key_part {
                                    // only a firmware event so far: drop any old key code
                                    st.launch_vk = 0;
                                    st.launch_scan = 0;
                                }
                            });
                            if !key_part {
                                keys::LAUNCH_VK.store(0, std::sync::atomic::Ordering::Relaxed);
                                // give a key press from the same key a moment to arrive, then stop listening
                                Timer::single_shot(Duration::from_millis(800), || {
                                    keys::LEARNING.store(false, std::sync::atomic::Ordering::Relaxed);
                                    with_app(|a| {
                                        a.learn_until = None;
                                        learned(a);
                                    });
                                });
                            } else {
                                a.learn_until = None;
                                learned(a);
                            }
                            a.nitro.skip(Instant::now());
                        });
                    } else if with_app(|a| a.settings().launch_hw == sig || a.settings().launch_hw == [0x07, 0x05] && sig == [0x07, 0x04] && !model::has_turbo_button()).unwrap_or(false) {
                        // the same press may have come from the keyboard already
                        if !keys::app_key_heard() {
                            launch_pressed(hold::heard());
                        }
                    } else {
                        #[cfg(windows)]
                        if sig == [0x07, 0x04] {
                            with_app(extras::turbo_button);
                        }
                    }
                }
            });
        }
    });

    let snapshot = std::env::args().skip_while(|a| a != "--snapshot").nth(1).or(show_demo.then(|| "demo".into()));
    if snapshot.is_none() {
        acpi::start(ktx_hw);
        // notification flash: chat apps flashing in the taskbar, Windows notification pop-ups
        let (ntx, nrx) = std::sync::mpsc::channel::<()>();
        notify::start(ntx);
        std::thread::spawn(move || {
            while nrx.recv().is_ok() {
                let _ = slint::invoke_from_event_loop(|| {
                    with_app(|a| {
                        let st = a.settings();
                        if st.notify_flash {
                            let _ = a.tx.send(Cmd::Flash(st.notify_color, 2));
                        }
                    });
                });
            }
        });
    }
    // per-key keyboard, light bar, logo: found before the first lighting is set
    let light_thread = if snapshot.is_none() { lights::start(sh.acer.clone(), machine.features.bar, machine.features.logo) } else { None };
    let (tx, core_thread) = if snapshot.is_some() {
        let (tx, _rx) = std::sync::mpsc::channel();
        std::mem::forget(_rx);
        (tx, std::thread::spawn(|| {}))
    } else {
        core::spawn(sh.clone(), !existed, |t| {
            let _ = slint::invoke_from_event_loop(move || on_telemetry(t));
        })
    };

    let tray = Tray::new().expect("tray");
    tray.set_fan_control(model::get().fan_control);
    let has = |p| model::modes().contains(&p);
    #[cfg(target_os = "linux")]
    if !dev_snapshot {
        // an icon offered before the desktop's tray is up would never be shown
        tray.set_shown(false);
        std::thread::spawn(|| {
            let since = Instant::now();
            while !sys::tray_ready() {
                std::thread::sleep(Duration::from_secs(if since.elapsed().as_secs() < 90 { 1 } else { 15 }));
            }
            let _ = slint::invoke_from_event_loop(|| {
                with_app(|a| a.tray.set_shown(true));
            });
        });
    }
    tray.set_has_eco(has(Profile::Eco));
    tray.set_has_quiet(has(Profile::Quiet));
    tray.set_has_performance(has(Profile::Performance));
    tray.set_has_turbo(has(Profile::Turbo));
    tray.on_open(|| {
        with_app(tray_clicked);
    });
    tray.on_set_profile(|i| {
        with_app(|a| set_profile(a, i));
    });
    tray.on_set_fan(|i| {
        with_app(|a| set_fan(a, i));
    });
    tray.on_set_effect(|i| {
        with_app(|a| set_effect(a, i));
    });
    tray.on_quit(|| {
        with_app(close_window);
        let _ = slint::quit_event_loop();
    });

    let app = App {
        ui: None,
        tray,
        sh,
        tx: tx.clone(),
        last: Telemetry::default(),
        hist: History::default(),
        keys: Rc::new(VecModel::from(key_layout(&[]))),
        live_keys: Rc::new(VecModel::from(vec![slint::Color::from_rgb_u8(0, 0, 0); keyart::KEYS])),
        live_bar: Rc::new(VecModel::from(vec![slint::Color::from_rgb_u8(0, 0, 0); lights::BAR])),
        extras: Default::default(),
        teach_until: None,
        last_turbo: Instant::now() - Duration::from_secs(5),
        before_turbo: None,
        anim: Timer::default(),
        accent_timer: Timer::default(),
        toast_timer: Timer::default(),
        accent_cur: [1.0, 0.2, 0.345],
        accent_from: [1.0, 0.2, 0.345],
        accent_to: [1.0, 0.2, 0.345],
        accent_t0: Instant::now(),
        angles: (0.0, 0.0),
        art: None,
        anim_last: Instant::now(),
        clock: 0.0,
        drag: None,
        nitro: hold::Key::new(sys::repeat_delay(), repeats),
        launch_wait: Timer::default(),
        launch_opened: false,
        learn_until: None,
        nitro_state: String::new(),
        tray_cols: [[0; 3]; 4],
        shown: [0.0; 4],
        overlay: None,
        overlay_timer: Timer::default(),
        alert_text: String::new(),
        recent: Vec::new(),
        remote: None,
        insights: if show_demo { Default::default() } else { insights::Insights::load() },
        last_tick: Instant::now(),
        fps: None,
        fps_hist: VecDeque::new(),
        boost: Vec::new(),
        boost_scanning: false,
        quick: None,
        quick_timer: Timer::default(),
        quick_shown: Instant::now(),
        quick_closed: Instant::now() - Duration::from_secs(5),
        tray_click: Instant::now() - Duration::from_secs(5),
        lock: None,
        lock_timer: Timer::default(),
        wheel: None,
    };
    APP.with(|a| *a.borrow_mut() = Some(app));
    with_app(|a| {
        let replace = a.settings().replace_nitrosense;
        a.nitro_state = nitro_state_text(replace, false, false);
    });
    with_app(|a| {
        a.accent_cur = accent_for(&a.settings(), &a.last.zones);
        a.accent_to = a.accent_cur;
        a.tray_cols = [[1; 3]; 4];
        a.refresh_tray();
    });

    if snapshot.is_none() && hw_ok {
        let replace = with_app(|a| a.settings().replace_nitrosense).unwrap_or(false);
        std::thread::spawn(sys::cleanup_leftovers);
        apply_nitrosense(replace);
    }
    #[cfg(target_os = "linux")]
    if snapshot.is_none() && sys::installed_copy() {
        let chosen = with_app(|a| {
            let was = a.settings().autostart_set;
            if !was {
                a.edit(|st| st.autostart_set = true);
            }
            was
        });
        std::thread::spawn(move || {
            sys::first_autostart(chosen.unwrap_or(true));
            autostart_is(sys::autostart_enabled());
        });
    }
    if snapshot.is_some() {
        settings::NO_SAVE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    media::start();
    with_app(|a| sounds::start(sounds::choice(&a.settings()), snapshot.is_none()));
    wheel::prepare();
    if snapshot.is_none() {
        battery::start();
        with_app(|a| phone::sync(a, false));
        with_app(|a| extras::refresh(a));
        fps::start();
    }
    if snapshot.is_none() && with_app(|a| a.settings().overlay_on).unwrap_or(false) {
        with_app(show_overlay);
    }
    let snapshot_none = snapshot.is_none();
    if let Some(dir) = snapshot {
        snapshot_mode(std::path::PathBuf::from(dir));
    } else if !std::env::args().any(|a| a == "--tray") {
        with_app(open_window);
    }
    let _ = slint::run_event_loop_until_quit();
    let _ = tx.send(Cmd::Quit);
    fps::stop();
    sounds::stop();
    if snapshot_none {
        battery::stop();
    }
    let _ = core_thread.join();
    lights::stop(light_thread);
    log("Pulse stopped");
    #[cfg(target_os = "linux")]
    if linux_app::updated() {
        linux_app::restart();
    }
}

// ---------------------------------------------------------------------- dev: render pages to images
pub(crate) fn save_bmp(path: &std::path::Path, buf: &SharedPixelBuffer<Rgba8Pixel>) {
    let (w, h) = (buf.width(), buf.height());
    let mut out = Vec::with_capacity(54 + (w * h * 4) as usize);
    let size = 54 + w * h * 4;
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for p in buf.as_slice() {
        out.extend_from_slice(&[p.b, p.g, p.r, 255]);
    }
    let _ = std::fs::write(path, out);
}

fn snapshot_mode(dir: std::path::PathBuf) {
    if dir.as_os_str() != "demo" {
        let _ = std::fs::create_dir_all(&dir);
    }
    with_app(|a| {
        for i in 0..HIST {
            let f = i as f32 / HIST as f32;
            let mut t = Telemetry::default();
            t.sensors.cpu_temp = 55.0 + 14.0 * (f * 9.0).sin() + 6.0 * (f * 23.0).sin();
            t.sensors.gpu_temp = 48.0 + 9.0 * (f * 5.0).cos();
            t.stats = Some(stats::Stats { cpu_load: 25.0 + 20.0 * (f * 13.0).sin().abs(), gpu_load: 35.0 + 30.0 * (f * 7.0).sin().abs(), ..Default::default() });
            a.hist.push(&t);
        }
        let mut t = Telemetry::default();
        t.sensors = hw::Sensors { cpu_temp: 68.0, gpu_temp: 54.0, sys_temp: 47.0, cpu_rpm: 3120, gpu_rpm: 3410 };
        t.stats = Some(stats::Stats { cpu_load: 23.0, cpu_mhz: 3420.0, gpu_load: 41.0, gpu_mhz: Some(1485.0), ram_used_gb: 9.6, ram_total_gb: 15.7 });
        t.power = stats::Power { on_ac: true, battery_pct: 87, charging: true };
        t.zones = [[255, 40, 90], [255, 120, 30], [40, 200, 255], [130, 60, 255]];
        t.effective_profile = Profile::Balanced;
        a.last = t;
        a.angles = (20.0, 60.0);
        // apps every Windows has, so the demo shows real names and icons
        #[cfg(windows)]
        {
            let sys = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
            appinfo::remember("notepad.exe", &format!(r"{sys}\System32\notepad.exe"));
            appinfo::remember("mspaint.exe", &format!(r"{sys}\System32\mspaint.exe"));
            appinfo::remember("msedge.exe", r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe");
            a.recent = vec!["msedge.exe".into(), "notepad.exe".into()];
        }
        // Linux: names and icons come from the .desktop entries of whatever is installed
        #[cfg(not(windows))]
        {
            a.recent = vec!["firefox".into(), "steam".into()];
        }
        battery::pretend();
        // "PULSE_LOCK_ONLY=path.bmp": the lock-key pop-up, rendered to an image
        if let Some(v) = std::env::var_os("PULSE_LOCK_ONLY") {
            popups::lock(a, std::env::var("PULSE_LOCK").ok().and_then(|n| n.parse().ok()).unwrap_or(0), std::env::var_os("PULSE_LOCK_OFF").is_none());
            Timer::single_shot(Duration::from_millis(900), move || {
                with_app(|a| {
                    if let Some(buf) = a.lock.as_ref().and_then(|w| w.window().take_snapshot().ok()) {
                        save_bmp(std::path::Path::new(&v), &buf);
                    }
                });
            });
            Timer::single_shot(Duration::from_secs(4), || {
                let _ = slint::quit_event_loop();
            });
            return;
        }
        // "PULSE_EFFECT=n": with another lighting effect
        if let Some(e) = std::env::var("PULSE_EFFECT").ok().and_then(|n| n.parse().ok()) {
            a.edit(|st| st.lighting.effect = Effect::from_index(e));
        }
        // "PULSE_PRESSES=0,500,533": the NitroSense key at these moments; PULSE_SEEN gets what opened
        if let Ok(v) = std::env::var("PULSE_PRESSES") {
            a.edit(|st| st.launch_vk = 0xFF);
            for ms in v.split(',').filter_map(|n| n.parse().ok()) {
                Timer::single_shot(Duration::from_millis(ms), || launch_pressed(hold::heard()));
            }
            let (t, looks) = (Instant::now(), Box::leak(Box::new(Timer::default())));
            let mut was = (true, true);
            looks.start(TimerMode::Repeated, Duration::from_millis(10), move || {
                let now = with_app(|a| (a.ui.is_some(), a.wheel.is_some())).unwrap_or_default();
                if now != was {
                    was = now;
                    use std::io::Write;
                    let to = std::env::var("PULSE_SEEN").ok().and_then(|p| std::fs::OpenOptions::new().append(true).create(true).open(p).ok());
                    if let Some(mut f) = to {
                        let _ = writeln!(f, "{} ms: Pulse {}, wheel {}", t.elapsed().as_millis(), now.0, now.1);
                    }
                }
            });
            let last = v.split(',').filter_map(|n| n.parse::<u64>().ok()).max().unwrap_or(0);
            Timer::single_shot(Duration::from_millis(4500.max(last + 3000)), || {
                let _ = slint::quit_event_loop();
            });
            return;
        }
        // "PULSE_WHEEL_ONLY=path.bmp": the quick wheel, with part PULSE_WHEEL chosen
        if let Some(v) = std::env::var_os("PULSE_WHEEL_ONLY") {
            wheel::open(a);
            if let Some(w) = &a.wheel {
                w.ui.set_at(std::env::var("PULSE_WHEEL").ok().and_then(|n| n.parse().ok()).unwrap_or(0));
            }
            // no picture asked for: it stays, for trying its keys
            let stay = !v.to_string_lossy().ends_with(".bmp");
            Timer::single_shot(Duration::from_millis(if stay { 9000 } else { 1100 }), move || {
                with_app(|a| {
                    if let Some(buf) = a.wheel.as_ref().and_then(|w| w.ui.window().take_snapshot().ok()) {
                        save_bmp(std::path::Path::new(&v), &buf);
                    }
                });
                let _ = slint::quit_event_loop();
            });
            return;
        }
        if let Some(v) = std::env::var_os("PULSE_OVERLAY_ONLY") {
            show_overlay(a);
            // "PULSE_OVERLAY_ONLY=path.bmp": also render the overlay to an image
            let path = std::path::PathBuf::from(v);
            if path.extension().is_some_and(|e| e == "bmp") {
                Timer::single_shot(Duration::from_millis(1500), move || {
                    with_app(|a| {
                        if let Some(o) = &a.overlay {
                            if let Ok(buf) = o.window().take_snapshot() {
                                save_bmp(&path, &buf);
                            }
                        }
                    });
                });
            }
            return;
        }
        open_window(a);
        extras::pretend(a);
        // sample game profiles for the renders (shown only, never saved)
        if let Some(ui) = &a.ui {
            let sample = Settings {
                app_rules: vec![
                    AppRule { exe: "valorant.exe".into(), profile: 2, fan: 1, effect: 6, preset: String::new(), path: String::new(), ..Default::default() },
                    AppRule { exe: "cyberpunk2077.exe".into(), profile: 2, fan: 3, effect: -1, preset: "Night".into(), path: String::new(), ..Default::default() },
                    AppRule { exe: "vlc.exe".into(), profile: 0, fan: -1, effect: 8, preset: String::new(), path: String::new(), ..Default::default() },
                ],
                ..Default::default()
            };
            let s = ui.global::<S>();
            s.set_rules(rules_model(&sample));
            s.set_active_rule("valorant.exe".into());
            // every setting, also those this machine lacks a part for
            #[cfg(target_os = "linux")]
            {
                s.set_has_overlay(true);
                s.set_has_sticky(true);
                s.set_has_key_lock(true);
                s.set_has_idle(true);
                s.set_has_updates(true);
                s.set_auto_update(true);
            }
        }
    });
    let step = Rc::new(std::cell::Cell::new(0));
    let timer = Box::leak(Box::new(Timer::default()));
    // "--snapshot demo": keep the window up with sample data (for measuring), no captures
    let demo = dir.as_os_str() == "demo";
    if demo && std::env::var_os("PULSE_REMOTE").is_some() {
        with_app(|a| {
            a.edit(|st| {
                st.remote_on = true;
                if let Ok(k) = std::env::var("PULSE_REMOTE_KEY") {
                    st.remote_key = k;
                }
            });
            // sample reports, alerts, presets, boost list and track for the demo (never saved)
            a.edit(|st| {
                let mut night = st.lighting.clone();
                night.effect = Effect::Static;
                night.zone_colors = [[90, 40, 255], [40, 80, 255], [0, 150, 255], [0, 200, 220]];
                night.brightness = 35;
                let mut fire = st.lighting.clone();
                fire.effect = Effect::Thermal;
                st.presets = vec![settings::Preset { name: "Night".into(), lighting: night }, settings::Preset { name: "Heat map".into(), lighting: fire }];
            });
            a.boost = vec![
                actions::Heavy { exe: "chrome.exe".into(), mb: 2380, windows: 2 },
                actions::Heavy { exe: "discord.exe".into(), mb: 610, windows: 1 },
                actions::Heavy { exe: "code.exe".into(), mb: 540, windows: 1 },
            ];
            a.fps = Some(144.0);
            if let Some(ui) = &a.ui {
                fill_settings(ui, &a.settings());
            }
            *media::DEMO.lock().unwrap() = Some(media::Now {
                has: true, playing: true, title: "Midnight City".into(), artist: "M83".into(),
                palette: Some([[255, 40, 140], [120, 60, 255], [0, 170, 255], [255, 150, 40]]), volume: 46, muted: false,
            });
            let t0 = remote::now();
            a.insights.sessions.push_front(insights::Session { exe: "cyberpunk2077.exe".into(), start: t0 - 26 * 3600, secs: 5520, cpu_avg: 78.0, cpu_peak: 91.0, gpu_avg: 74.0, gpu_peak: 83.0, gpu_load: 94.0, hot_secs: 640, rpm_avg: 4870.0, rpm_peak: 5600, fps_avg: 71.0, fps_low: 48.0, cpu_throttle_secs: 250, cpu_clock_drop: 17.0, ..Default::default() });
            a.insights.sessions.push_front(insights::Session { exe: "valorant.exe".into(), start: t0 - 3 * 3600, secs: 2580, cpu_avg: 71.0, cpu_peak: 84.0, gpu_avg: 63.0, gpu_peak: 72.0, gpu_load: 58.0, hot_secs: 0, rpm_avg: 3920.0, rpm_peak: 4700, fps_avg: 212.0, fps_low: 141.0, ..Default::default() });
            a.insights.event("session", "Valorant session report".into(), "43 min. Peak CPU 84°, GPU 72°. Never above 85°.".into());
            a.insights.event("battery", "Battery at 15%".into(), "Plug in the charger soon.".into());
            if std::env::var_os("PULSE_DEMO_ALERT").is_some() {
                Timer::single_shot(Duration::from_secs(8), || {
                    with_app(|a| a.insights.event("hot", "CPU at 91°C".into(), "Pulse flashed the keyboard red. Check the fans or switch to Max.".into()));
                });
            }
            phone::sync(a, true);
            if let Some(ui) = &a.ui {
                ui.global::<S>().set_phone_open(std::env::var_os("PULSE_PHONE_SHEET").is_some());
            }
        });
    }
    // "PULSE_DEMO_TRAY=1": close the window to the tray after a few seconds (memory checks)
    if demo && std::env::var_os("PULSE_DEMO_TRAY").is_some() {
        Timer::single_shot(Duration::from_secs(4), || { with_app(close_window); });
    }
    // "PULSE_WINDOW_BMP=path.bmp": render the window to an image once it has settled
    if let Some(path) = std::env::var_os("PULSE_WINDOW_BMP").filter(|_| demo) {
        // "PULSE_DEMO_VIEW=page:effect:sheet", e.g. 2:8 or 4:-1:boost
        if let Ok(v) = std::env::var("PULSE_DEMO_VIEW") {
            with_app(|a| {
                let Some(ui) = &a.ui else { return };
                let s = ui.global::<S>();
                let p: Vec<&str> = v.split(':').collect();
                if let Some(n) = p.first().and_then(|x| x.parse().ok()) { s.set_page(n); }
                if let Some(e) = p.get(1).and_then(|x| x.parse::<i32>().ok()).filter(|e| *e >= 0) { s.set_effect(e); }
                match p.get(2).copied() {
                    Some("boost") => { push_boost(ui, &a.boost); s.set_boost_open(true); }
                    Some("presets") => s.set_presets_open(true),
                    // the Linux first-run help, with sample text
                    Some("help") => {
                        s.set_help_title("One step left: let Pulse change the settings".into());
                        s.set_help_body("Pulse can read the sensors, but it isn't allowed to change the power modes and fans yet. Pulse never runs as root. Its installer adds a udev rule that lets the pulse-acer group change just those files, and adds you to the group. Run it once, then sign out and back in:".into());
                        s.set_help_command("sudo \"/home/you/pulse-linux-x86_64/install.sh\"".into());
                        s.set_help_open(true);
                    }
                    Some("layers") => s.set_layers_open(true),
                    Some("maker") => maker::open(a, 2),
                    Some("night") => {
                        s.set_night_on(true);
                        s.set_night_now(1);
                        s.set_night_open(true);
                    }
                    Some("learn") => {
                        a.edit(|st| (st.learn_on, st.learn_cpu, st.learn_gpu) = (true, [15, 22, 38, 74, 100], [15, 20, 31, 62, 100]));
                        s.set_fan_mode(3);
                        maker::show_curves(a);
                    }
                    Some("sounds") => s.set_sounds_open(true),
                    Some("battery") => {
                        s.set_bat_open(true);
                        popups::push_battery(a);
                    }
                    Some("gamekeys") => s.set_game_keys(true),
                    Some("overlay") => s.set_overlay_open(true),
                    Some("shortcuts") => s.set_shortcuts_open(true),
                    Some("lights") => s.set_lights_open(true),
                    // "bar=3", "logo=1": that light with one of its effects
                    Some(l) if l.starts_with("bar=") || l.starts_with("logo=") => {
                        let n = l.split('=').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0);
                        a.edit(|st| {
                            let c = if l.starts_with("bar") { &mut st.bar } else { &mut st.logo };
                            (c.mode, c.effect) = (4, n);
                        });
                        fill_settings(ui, &a.settings());
                        let st = a.settings();
                        lights::set_extras(st.bar, st.logo);
                        s.set_lights_tab(l.starts_with("logo") as i32);
                        s.set_lights_open(true);
                    }
                    Some("graphics") => s.set_graphics_open(true),
                    Some("laptop") => s.set_laptop_open(true),
                    Some("paint") => {
                        s.set_painting(true);
                        // W A S D and the arrows
                        let c = [255, 200, 30];
                        a.edit(|st| st.lighting.keys = [0x11, 0x1E, 0x1F, 0x20, 0x148, 0x14B, 0x150, 0x14D].map(|k| (k, c)).to_vec());
                        s.set_paint_color(rgb(c));
                        extras::show_painted(a);
                    }
                    _ => {}
                }
            });
        }
        let quick = std::env::var("PULSE_DEMO_VIEW").is_ok_and(|v| v == "quick");
        if quick {
            with_app(|a| {
                a.edit(|st| st.tray_quick = true);
                show_quick(a);
                a.quick_timer.stop();
            });
        }
        Timer::single_shot(Duration::from_millis(3000), move || {
            with_app(|a| {
                let shot = if quick { a.quick.as_ref().map(|q| q.window().take_snapshot()) } else { a.ui.as_ref().map(|ui| ui.window().take_snapshot()) };
                if let Some(Ok(buf)) = shot {
                    save_bmp(std::path::Path::new(&path), &buf);
                }
            });
        });
    }
    if demo {
        let live = Box::leak(Box::new(Timer::default()));
        let n = Rc::new(std::cell::Cell::new(0u32));
        live.start(TimerMode::Repeated, Duration::from_millis(1000), move || {
            let i = n.get() as f32;
            n.set(n.get() + 1);
            let mut t = with_app(|a| a.last.clone()).unwrap_or_default();
            t.sensors.cpu_temp = 66.0 + 5.0 * (i * 0.7).sin();
            t.sensors.gpu_temp = 54.0 + 3.0 * (i * 0.4).cos();
            t.sensors.cpu_rpm = 3100 + (200.0 * (i * 0.3).sin()) as u32;
            if let Some(st) = t.stats.as_mut() {
                st.cpu_load = 25.0 + 15.0 * (i * 0.9).sin().abs();
                st.gpu_load = 40.0 + 20.0 * (i * 0.5).sin().abs();
                st.ram_used_gb = 9.6 + 0.3 * (i * 0.2).sin();
            }
            on_telemetry(t);
        });
    }
    timer.start(TimerMode::Repeated, Duration::from_millis(2300), move || {
        let n = step.get();
        if demo {
            step.set(n + 1);
            let limit: u32 = std::env::var("PULSE_DEMO_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(12);
            if n > limit { let _ = slint::quit_event_loop(); }
            return;
        }
        step.set(n + 1);
        with_app(|a| {
            let Some(ui) = &a.ui else { return };
            let s = ui.global::<S>();
            if n > 0 {
                if let Ok(buf) = ui.window().take_snapshot() {
                    save_bmp(&dir.join(format!("page{}.bmp", n - 1)), &buf);
                }
            }
            // 0..5 pages, 6 = lighting static, 7 = lighting glow, 8 = colour picker, 9 = fan curve
            match n {
                0..=5 => s.set_page(n as i32),
                6 => { s.set_page(2); s.set_effect(0); }
                7 => { s.set_effect(6); }
                8 => { s.set_effect(0); s.set_picker_open(true); }
                9 => { s.set_picker_open(false); s.set_page(0); s.set_fan_mode(3); }
                _ => { let _ = slint::quit_event_loop(); }
            }
        });
    });
}
