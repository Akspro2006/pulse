//! The hardware worker thread: applies fan / mode / lighting settings, polls sensors,
//! runs the software lighting effects, the fan safety guard and the keyboard idle timeout.
//! It sleeps between polls (1 s with the window open, 2 s in the tray), so it costs ~0 CPU.

use crate::glow::{self, Zones};
use crate::hw::{Acer, FanMode, Profile, Sensors};
use crate::settings::{AppRule, Effect, GlowCfg, Settings, curve_at};
use crate::stats::{self, Monitor, Power, Stats};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};
#[cfg(windows)]
use windows::Win32::System::SystemInformation::GetTickCount;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

pub enum Cmd {
    ApplyFan,
    ApplyProfile,
    ApplyLighting,
    ApplyGlowCfg,
    Visible(bool),
    /// Pulse the keyboard in a colour this many times, then restore the lighting.
    Flash([u8; 3], u8),
    /// The light bar's or logo's settings changed.
    ApplyExtras,
    /// The graphics clock settings changed.
    ApplyClocks,
    /// The night lighting's times or look changed.
    NightChanged,
    /// The per-app profiles were edited.
    RulesChanged,
    Quit,
}

#[derive(Clone, Debug, Default)]
pub struct Telemetry {
    pub sensors: Sensors,
    pub stats: Option<Stats>,
    pub power: Power,
    pub zones: Zones,
    pub guard_active: bool,
    pub effective_profile: Profile,
    pub hw_error: Option<String>,
    pub kb_idle_off: bool,
    /// The app in front (lower-case file name).
    pub fg_exe: String,
    /// The per-app profile in force, if any.
    pub rule: Option<String>,
    /// A temperature alert fired on this poll: which chip and its temperature (°C).
    pub alert: Option<(String, f32)>,
    /// Something to tell the person once.
    pub news: Option<String>,
    /// Night lighting: 0 not now, 1 on, 2 set aside for tonight as the lighting was changed by hand
    pub night: u8,
    /// NVIDIA clock offsets in force (MHz), and why there are none if that isn't as asked
    pub clocks: (i32, i32),
    pub clocks_error: String,
}

pub struct Shared {
    pub settings: Mutex<Settings>,
    pub acer: Arc<Mutex<Option<Acer>>>,
    pub hw_error: Option<String>,
}

struct Core {
    sh: Arc<Shared>,
    glow: Option<(Arc<AtomicBool>, JoinHandle<()>)>,
    glow_cfg: Arc<Mutex<GlowCfg>>,
    glow_paused: Arc<AtomicBool>,
    zones: Arc<Mutex<Zones>>,
    monitor: Option<Monitor>,
    visible: bool,
    kb_off: bool,
    guard_active: bool,
    power: Power,
    effective_profile: Profile,
    /// Thermal or Album art animation thread
    fx: Option<(Arc<AtomicBool>, JoinHandle<()>, Effect)>,
    readings: crate::fx::Readings,
    last_sensors: Sensors,
    audio: Option<(Arc<AtomicBool>, JoinHandle<()>)>,
    rule: Option<AppRule>,
    rule_miss: u8,
    fg_exe: String,
    curve_now: Option<(u8, u8)>,
    /// The curve that learns: CPU, GPU; when it last looked and was last saved
    learners: [crate::learn::Learner; 2],
    learn_at: Instant,
    learn_saved: Instant,
    learn_new: bool,
    /// Night lighting: it is night, and the lighting to go back to; None once it was changed by hand
    night: bool,
    night_over: Option<crate::settings::Lighting>,
    alert_since: Option<Instant>,
    alert_armed: bool,
    /// What the shared effects show (fx::run)
    live: crate::fx::LiveRef,
    /// App colours: the app whose icon colours are in `live`
    pal_exe: String,
    /// Battery-low layer: the last level warned about (20, 10), reset on the charger
    batt_warned: u8,
    /// Layers (Caps Lock, mic) as last drawn on Static
    layers_drawn: (bool, bool),
    /// The keyboard's own "off when idle", as last set (only for a keyboard its own key sets)
    own_timeout: Option<bool>,
    /// NVIDIA clock offsets Pulse set last
    clocks: (i32, i32),
    clocks_error: String,
    trial: crate::gpu::Trial,
    news: Option<String>,
    /// Linux: when Pulse last set the power mode, and whether the desktop's own power
    /// service changed it back (then Pulse leaves its slider alone until it restarts)
    #[cfg(target_os = "linux")]
    profile_set: Instant,
    #[cfg(target_os = "linux")]
    slider_fights: bool,
}

pub fn spawn(sh: Arc<Shared>, first_run: bool, on_tel: impl Fn(Telemetry) + Send + 'static) -> (Sender<Cmd>, JoinHandle<()>) {
    let (tx, rx) = channel();
    let h = std::thread::Builder::new()
        .name("core".into())
        .spawn(move || {
            let (trial, went_down) = crate::gpu::Trial::new();
            let mut c = Core {
                sh,
                glow: None,
                glow_cfg: Arc::new(Mutex::new(GlowCfg::default())),
                glow_paused: Arc::new(AtomicBool::new(false)),
                zones: Arc::new(Mutex::new([[0; 3]; 4])),
                monitor: None,
                visible: false,
                kb_off: false,
                own_timeout: None,
                guard_active: false,
                power: stats::power(),
                effective_profile: Profile::Balanced,
                fx: None,
                readings: Arc::new(Mutex::new([0.0; 4])),
                last_sensors: Sensors::default(),
                audio: None,
                rule: None,
                rule_miss: 0,
                fg_exe: String::new(),
                curve_now: None,
                learners: Default::default(),
                learn_at: Instant::now(),
                learn_saved: Instant::now(),
                learn_new: false,
                night: false,
                night_over: None,
                alert_since: None,
                alert_armed: true,
                live: Default::default(),
                pal_exe: String::new(),
                batt_warned: 0,
                layers_drawn: (false, false),
                clocks: (0, 0),
                clocks_error: String::new(),
                trial,
                news: None,
                #[cfg(target_os = "linux")]
                profile_set: Instant::now(),
                #[cfg(target_os = "linux")]
                slider_fights: false,
            };
            if went_down {
                crate::log("the laptop went down soon after the graphics overclock came on: switched off");
                let mut s = c.sh.settings.lock().unwrap();
                s.oc_when = 0;
                s.save();
                drop(s);
                c.news = Some("The laptop restarted just after the graphics overclock came on, so Pulse switched it off".into());
            }
            c.startup(first_run);
            c.run(rx, on_tel);
        })
        .unwrap();
    (tx, h)
}

impl Core {
    fn hw<R>(&self, f: impl FnOnce(&Acer) -> R) -> Option<R> {
        self.sh.acer.lock().unwrap().as_ref().map(f)
    }

    /// The settings in force: the saved ones, with the per-app profile of the app in front on top.
    fn settings(&self) -> Settings {
        let mut s = self.sh.settings.lock().unwrap().clone();
        if self.night_over.is_some() {
            s.apply_night();
        }
        if let Some(r) = &self.rule {
            r.apply(&mut s);
        }
        // old Predators: the fans at full are part of Turbo
        if self.old_turbo() {
            s.fan_mode = FanMode::Max;
        }
        s
    }

    /// Turbo is on, on a laptop where it is a switch rather than a power mode.
    fn old_turbo(&self) -> bool {
        self.effective_profile == Profile::Turbo && crate::model::get().features.old_turbo
    }

    /// Night lighting on and off by the clock. True if that changed the lights.
    fn check_night(&mut self) -> bool {
        let s = self.sh.settings.lock().unwrap();
        let night = s.is_night((crate::fx::local_hour() * 60.0) as u16);
        if night == self.night {
            return false;
        }
        let was = self.night_over.is_some();
        self.night = night;
        self.night_over = night.then(|| s.lighting.clone());
        crate::log(if night { "night lighting on" } else { "night lighting off" });
        was || night
    }

    /// The person chose another lighting at night: theirs counts until the next evening.
    fn night_by_hand(&mut self) {
        let l = self.sh.settings.lock().unwrap().lighting.clone();
        if self.night_over.as_ref().is_some_and(|o| crate::settings::Lighting { recent: Vec::new(), ..o.clone() } != crate::settings::Lighting { recent: Vec::new(), ..l }) {
            self.night_over = None;
            crate::log("night lighting set aside: changed by hand");
            self.apply_extras();
        }
    }

    /// The keys of the game in front, if they are to stand out. True if that changed.
    fn sync_game_keys(&self) -> bool {
        let s = self.settings();
        let look = self.rule.as_ref().filter(|_| s.game_keys && !self.kb_off).and_then(|r| crate::gamekeys::Look::new(&r.exe, &r.path, r.keys, s.game_color, s.lighting.brightness));
        crate::gamekeys::set(look)
    }

    fn startup(&mut self, first_run: bool) {
        self.check_night();
        if first_run {
            // Adopt whatever the laptop is set to right now instead of changing it.
            let (fm, sp, pr) = (self.hw(|a| a.fan_mode()).flatten(), self.hw(|a| a.fan_speeds()).flatten(), self.hw(|a| a.profile()).flatten());
            let mut s = self.sh.settings.lock().unwrap();
            if let Some(m) = fm {
                s.fan_mode = m;
            }
            if let Some((c, g)) = sp {
                s.fan_cpu = c;
                s.fan_gpu = g;
            }
            if let Some(p) = pr {
                s.profile = p.nearest(crate::model::modes());
            }
            s.save();
            drop(s);
            self.apply_lighting();
            self.apply_extras();
        } else {
            self.apply_all();
        }
        self.self_check();
    }

    /// Reads back what the hardware reports after start-up, for the log: confirms the
    /// settings really took effect on this laptop.
    fn self_check(&self) {
        let s = self.settings();
        let Some(sens) = self.hw(|a| a.sensors()) else {
            crate::log("self-check: no hardware access");
            return;
        };
        let fm = self.hw(|a| a.fan_mode()).flatten();
        let sp = self.hw(|a| a.fan_speeds()).flatten();
        let pr = self.hw(|a| a.profile()).flatten();
        crate::log(&format!(
            "self-check: sensors {sens:?}; fan mode wanted {:?} reads {fm:?}; fan speeds wanted ({}, {}) reads {sp:?}; power mode wanted {:?} reads {pr:?}; lighting {:?}",
            s.fan_mode, s.fan_cpu, s.fan_gpu, s.profile, s.lighting.effect
        ));
    }

    fn apply_all(&mut self) {
        self.own_timeout = None;
        // the NitroSense key only reports once the firmware is told an Acer key app runs
        let r = self.sh.acer.lock().unwrap().as_mut().map(|a| a.enable_hotkeys());
        match r {
            Some(Ok(0)) => crate::log("hotkey reports on"),
            Some(Ok(e)) => crate::log(&format!("hotkey reports: firmware answered {e:#x}")),
            Some(Err(e)) => crate::log(&format!("hotkey reports: {e}")),
            None => {}
        }
        self.apply_fan();
        self.clocks = (0, 0); // NVIDIA's driver forgets them when the laptop sleeps
        self.apply_profile();
        self.apply_extras();
        self.apply_lighting();
    }

    fn apply_extras(&self) {
        let s = self.settings();
        crate::lights::set_extras(s.bar, s.logo);
    }

    /// The NVIDIA clock offsets that belong to the mode running, if they aren't set already.
    fn apply_clocks(&mut self) {
        let s = self.settings();
        let on = self.power.on_ac && match s.oc_when {
            0 => false,
            1 => self.effective_profile.needs_charger(),
            _ => true,
        };
        let want = if on { (s.oc_core, s.oc_mem) } else { (0, 0) };
        if want == self.clocks || crate::settings::NO_SAVE.load(Ordering::Relaxed) {
            return;
        }
        if want != (0, 0) {
            self.trial.begin();
        }
        match crate::gpu::set_offsets(want.0, want.1) {
            Ok(set) => {
                crate::log(&format!("graphics clocks: +{} / +{} MHz", set.0, set.1));
                self.clocks_error.clear();
            }
            Err(e) => {
                crate::log(&format!("graphics clocks: {e}"));
                self.clocks_error = e;
                self.trial.end();
            }
        }
        // what was asked, so a refusal isn't tried again on every poll
        self.clocks = want;
        if want == (0, 0) {
            self.trial.end();
        }
    }

    fn apply_fan(&mut self) {
        let s = self.settings();
        self.guard_active = false;
        self.curve_now = None;
        self.hw(|a| {
            let _ = a.set_fan_mode(s.fan_mode);
            if s.fan_mode == FanMode::Custom && !s.fan_curve {
                let _ = a.set_fan_speeds(s.fan_cpu, s.fan_gpu);
            }
        });
        self.update_curve(&s);
    }

    /// Curve mode with a curve that learns: watch both chips and change it a little.
    fn learn(&mut self, s: &mut Settings) {
        let dt = self.learn_at.elapsed().as_secs_f32();
        self.learn_at = Instant::now();
        if s.fan_mode != FanMode::Custom || !s.fan_curve || !s.learn_on || self.guard_active || dt > 10.0 {
            return;
        }
        let (t, target) = (self.last_sensors, s.learn_target as f32);
        let a = self.learners[0].watch(&mut s.learn_cpu, t.cpu_temp, target, dt);
        let b = self.learners[1].watch(&mut s.learn_gpu, t.gpu_temp, target, dt);
        if a || b {
            let mut own = self.sh.settings.lock().unwrap();
            // switched off or started afresh a moment ago: that wins
            if own.learn_on {
                (own.learn_cpu, own.learn_gpu) = (s.learn_cpu, s.learn_gpu);
                self.learn_new = true;
            }
        }
        if self.learn_new && self.learn_saved.elapsed() > Duration::from_secs(60) {
            self.save_learned();
        }
    }

    fn save_learned(&mut self) {
        if self.learn_new {
            self.sh.settings.lock().unwrap().save();
        }
        self.learn_new = false;
        self.learn_saved = Instant::now();
    }

    /// Custom curve mode: set each fan from its chip's temperature. Speeds go up at once
    /// and come down a few percent per poll, so the fans don't hunt up and down.
    fn update_curve(&mut self, s: &Settings) {
        if s.fan_mode != FanMode::Custom || !s.fan_curve || self.guard_active {
            self.curve_now = None;
            return;
        }
        let (c, g) = s.curves();
        let at = |curve: &[u8; 5], t: f32| if s.learn_on { crate::learn::speed(curve, t, s.learn_target as f32) } else { curve_at(curve, t) };
        let want = (at(&c, self.last_sensors.cpu_temp), at(&g, self.last_sensors.gpu_temp));
        let step = |want: u8, now: Option<u8>| match now {
            Some(n) if want < n => n.saturating_sub(3).max(want),
            _ => want,
        };
        let next = (step(want.0, self.curve_now.map(|c| c.0)), step(want.1, self.curve_now.map(|c| c.1)));
        if self.curve_now != Some(next) {
            self.hw(|a| a.set_fan_speeds(next.0, next.1));
            self.curve_now = Some(next);
        }
    }

    /// Per-app profiles: follow the app in front. Leaving it switches back after a second
    /// poll, so a quick look at another window doesn't flip everything.
    fn check_rules(&mut self) {
        let exe = crate::sys::foreground_exe().unwrap_or_default();
        self.fg_exe = exe.clone();
        if exe.starts_with("pulse") && self.rule.is_some() {
            return; // looking at Pulse itself keeps the game's profile
        }
        let hit = self.sh.settings.lock().unwrap().app_rules.iter().find(|r| r.exe == exe).cloned();
        match (self.rule.clone(), hit) {
            (Some(cur), Some(h)) if cur == h => self.rule_miss = 0,
            (None, None) => {}
            (Some(_), None) => {
                self.rule_miss += 1;
                if self.rule_miss >= 2 {
                    let old = self.rule.take();
                    self.rule_miss = 0;
                    crate::log("game profile off");
                    self.reapply(old.as_ref(), None);
                }
            }
            (old, Some(h)) => {
                self.rule = Some(h.clone());
                self.rule_miss = 0;
                crate::log(&format!("game profile on for {}", h.exe));
                self.reapply(old.as_ref(), Some(&h));
            }
        }
    }

    fn reapply(&mut self, a: Option<&AppRule>, b: Option<&AppRule>) {
        let touched = |f: fn(&AppRule) -> i8| a.is_some_and(|r| f(r) >= 0) || b.is_some_and(|r| f(r) >= 0);
        if touched(|r| r.fan) {
            self.apply_fan();
        }
        if touched(|r| r.profile) {
            self.apply_profile();
        }
        // a preset counts too, and a game's own keys
        let keys = self.sync_game_keys();
        if touched(|r| if r.preset.is_empty() { r.effect } else { 0 }) || keys {
            self.apply_lighting();
        }
    }

    /// Temperature alert: CPU or GPU at or above the limit for 8 s in a row. Fires once,
    /// then waits until things are 5° cooler before it can fire again.
    fn check_alert(&mut self, s: &Settings) -> Option<(String, f32)> {
        let (c, g) = (self.last_sensors.cpu_temp, self.last_sensors.gpu_temp);
        let hot = c.max(g);
        let limit = s.alert_temp as f32;
        if !s.alert_on || hot < limit {
            self.alert_since = None;
            if hot < limit - 5.0 {
                self.alert_armed = true;
            }
            return None;
        }
        let since = *self.alert_since.get_or_insert_with(Instant::now);
        if !self.alert_armed || since.elapsed() < Duration::from_secs(8) {
            return None;
        }
        self.alert_armed = false;
        let who = if c >= g { "CPU" } else { "GPU" };
        crate::log(&format!("temperature alert: {who} at {hot:.0} °C (limit {limit:.0})"));
        self.flash([255, 30, 20], 3);
        Some((who.into(), hot))
    }

    /// Pulses the keyboard in one colour, then puts the lighting back as it was.
    fn flash(&mut self, col: [u8; 3], pulses: u8) {
        if self.kb_off || !crate::model::get().keyboard.settable() || self.sh.acer.lock().unwrap().is_none() {
            return;
        }
        self.glow_paused.store(true, Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(60)); // let glow / audio park
        self.hw(|a| a.set_kb_effect(0, 0, 100, 0, [0; 3]));
        for _ in 0..pulses.max(1) {
            for k in [0.25f32, 0.6, 1.0, 1.0, 0.6, 0.25, 0.0] {
                let c = col.map(|v| (v as f32 * k) as u8);
                self.hw(|a| {
                    for z in 0..4 {
                        let _ = a.set_zone(z, c);
                    }
                });
                std::thread::sleep(Duration::from_millis(40));
            }
        }
        self.glow_paused.store(false, Ordering::Relaxed);
        self.apply_lighting();
    }

    fn apply_profile(&mut self) {
        let s = self.settings();
        // Like NitroSense: Performance and Turbo need the charger; on battery fall back to Balanced.
        let p = if !self.power.on_ac && s.profile.needs_charger() { Profile::Balanced } else { s.profile };
        // Linux: the desktop's slider first, as its service sets the laptop's mode too
        #[cfg(target_os = "linux")]
        if s.sync_windows_power && !self.slider_fights {
            crate::sys::set_windows_power_mode(p);
        }
        let old = crate::model::get().features.old_turbo;
        let fans = self.old_turbo();
        if let Some(Err(e)) = self.hw(|a| if old { a.set_old_turbo(p == Profile::Turbo) } else { a.set_profile(p) }) {
            crate::log(&format!("set profile {p:?}: {e}"));
        }
        self.effective_profile = p;
        if self.old_turbo() != fans {
            self.apply_fan();
        }
        self.apply_clocks();
        #[cfg(target_os = "linux")]
        {
            self.profile_set = Instant::now();
        }
        #[cfg(windows)]
        if s.sync_windows_power {
            crate::sys::set_windows_power_mode(p);
        }
    }

    fn stop_glow(&mut self) {
        if let Some((stop, h)) = self.glow.take() {
            stop.store(true, Ordering::Relaxed);
            let _ = h.join();
        }
    }

    fn stop_fx(&mut self) {
        if let Some((stop, h, _)) = self.fx.take() {
            stop.store(true, Ordering::Relaxed);
            let _ = h.join();
        }
        crate::fx::TYPING_ON.store(false, Ordering::Relaxed);
    }

    fn start_fx(&mut self, e: Effect) {
        if self.fx.as_ref().is_some_and(|f| f.2 == e) {
            return;
        }
        self.stop_fx();
        let stop = Arc::new(AtomicBool::new(false));
        let (acer, cfg, st, shown, paused, rd, live) = (
            self.sh.acer.clone(),
            self.glow_cfg.clone(),
            stop.clone(),
            self.zones.clone(),
            self.glow_paused.clone(),
            self.readings.clone(),
            self.live.clone(),
        );
        self.update_live();
        let h = std::thread::Builder::new()
            .name("fx".into())
            .spawn(move || {
                if e == Effect::Thermal {
                    crate::fx::thermal(acer, cfg, st, shown, paused, rd)
                } else if e == Effect::AlbumArt {
                    crate::fx::album(acer, cfg, st, shown, paused)
                } else if e == Effect::Mix {
                    crate::mixer::run(acer, cfg, st, shown, paused, rd, live)
                } else {
                    crate::fx::run(e, acer, cfg, st, shown, paused, live)
                }
            })
            .unwrap();
        self.fx = Some((stop, h, e));
    }

    fn stop_audio(&mut self) {
        if let Some((stop, h)) = self.audio.take() {
            stop.store(true, Ordering::Relaxed);
            let _ = h.join();
        }
    }

    fn sync_glow_cfg(&self) {
        *self.glow_cfg.lock().unwrap() = self.settings().lighting.for_effects();
    }

    fn apply_lighting(&mut self) {
        self.sync_game_keys();
        let l = self.settings().lighting;
        if l.effect != Effect::ScreenGlow {
            self.stop_glow();
        }
        if l.effect != Effect::Audio {
            self.stop_audio();
        }
        if !matches!(l.effect, Effect::Thermal | Effect::AlbumArt) && !l.effect.engine() {
            self.stop_fx();
        }
        if self.kb_off {
            return; // idle timeout keeps the backlight off until the next input
        }
        match crate::model::get().keyboard {
            crate::model::Keyboard::None | crate::model::Keyboard::OwnKey => return,
            crate::model::Keyboard::SingleColour => {
                // one colour: only the firmware's own effects and brightness mean anything
                self.stop_glow();
                self.stop_audio();
                self.stop_fx();
                let mode = match l.effect.hw_mode() {
                    Some(m @ (0 | 1)) => m,
                    _ => 0,
                };
                self.hw(|a| a.set_kb_effect(mode, l.speed.clamp(1, 9), l.brightness, l.direction, [255; 3]));
                let v = (255 * l.brightness as u32 / 100) as u8;
                *self.zones.lock().unwrap() = [[v; 3]; 4];
                return;
            }
            _ => {}
        }
        match l.effect {
            Effect::Static => {
                let zones: Zones = std::array::from_fn(|z| if l.zone_on[z] { l.zone_colors[z] } else { [0; 3] });
                self.layers_drawn = (crate::fx::CAPS_ON.load(Ordering::Relaxed), crate::fx::MIC_MUTED.load(Ordering::Relaxed));
                // a per-key keyboard shows the layers on their own keys, below
                if crate::fx::layers_active() && !crate::lights::has_keyboard() {
                    // layers need the zones at full brightness, already dimmed
                    let lit = crate::fx::layers(zones.map(|c| c.map(|v| v as f32 * l.brightness as f32 / 100.0)));
                    let lit: Zones = lit.map(|c| c.map(|v| v.round().clamp(0.0, 255.0) as u8));
                    self.hw(|a| {
                        let _ = a.set_kb_effect(0, 0, 100, 0, [0; 3]);
                        for (z, c) in lit.iter().enumerate() {
                            let _ = a.set_zone(z, *c);
                        }
                    });
                    *self.zones.lock().unwrap() = lit;
                } else {
                    self.hw(|a| {
                        let _ = a.set_kb_effect(0, 0, l.brightness, 0, [0; 3]);
                        for (z, c) in zones.iter().enumerate() {
                            let _ = a.set_zone(z, *c);
                        }
                    });
                    *self.zones.lock().unwrap() = zones.map(|c| c.map(|v| (v as u32 * l.brightness as u32 / 100) as u8));
                }
                let dim = |c: [u8; 3]| c.map(|v| (v as u32 * l.brightness as u32 / 100) as u8);
                let mut keys: Vec<_> = l.keys.iter().map(|(k, c)| (*k, dim(*c))).collect();
                if let Some(game) = crate::gamekeys::now() {
                    // every key gets a colour of its own then: the game's, or its usual one dimmed
                    let spots = crate::keyart::spots();
                    let mut f = std::array::from_fn(|i| keys.iter().find(|k| k.0 == spots[i].scan).map_or(dim(zones[spots[i].zone]), |k| k.1).map(f32::from));
                    game.on_keys(&mut f);
                    keys = spots.iter().zip(&f).filter(|(s, _)| s.scan != 0).map(|(s, c)| (s.scan, c.map(|v| v as u8))).collect();
                }
                keys.extend(crate::fx::key_layers().iter().map(|(i, c)| (crate::keyart::spots()[*i].scan, c.map(|v| v as u8))).filter(|k| k.0 != 0));
                crate::lights::keyboard_static(keys);
            }
            Effect::ScreenGlow => {
                self.sync_glow_cfg();
                self.hw(|a| a.set_kb_effect(0, 0, 100, 0, [0; 3]));
                self.glow_paused.store(false, Ordering::Relaxed);
                if self.glow.is_none() {
                    let stop = Arc::new(AtomicBool::new(false));
                    let (acer, cfg, st, shown, paused) =
                        (self.sh.acer.clone(), self.glow_cfg.clone(), stop.clone(), self.zones.clone(), self.glow_paused.clone());
                    let h = std::thread::Builder::new()
                        .name("glow".into())
                        .spawn(move || glow::run(acer, cfg, st, shown, paused))
                        .unwrap();
                    self.glow = Some((stop, h));
                }
            }
            Effect::Audio => {
                self.sync_glow_cfg();
                self.hw(|a| a.set_kb_effect(0, 0, 100, 0, [0; 3]));
                self.glow_paused.store(false, Ordering::Relaxed);
                if self.audio.is_none() {
                    let stop = Arc::new(AtomicBool::new(false));
                    let (acer, cfg, st, shown, paused) =
                        (self.sh.acer.clone(), self.glow_cfg.clone(), stop.clone(), self.zones.clone(), self.glow_paused.clone());
                    let h = std::thread::Builder::new()
                        .name("audio".into())
                        .spawn(move || crate::audio::run(acer, cfg, st, shown, paused))
                        .unwrap();
                    self.audio = Some((stop, h));
                }
            }
            e if e.engine() || matches!(e, Effect::Thermal | Effect::AlbumArt) => {
                self.sync_glow_cfg();
                self.hw(|a| a.set_kb_effect(0, 0, 100, 0, [0; 3]));
                self.glow_paused.store(false, Ordering::Relaxed);
                self.start_fx(e);
            }
            e => {
                let mode = e.hw_mode().unwrap();
                let col = if e.uses_color() { l.color } else { [0; 3] };
                self.hw(|a| a.set_kb_effect(mode, l.speed.clamp(1, 9), l.brightness, l.direction, col));
            }
        }
    }

    fn fan_guard(&mut self, s: &Settings) {
        let hot = self.last_sensors.cpu_temp.max(self.last_sensors.gpu_temp);
        if s.fan_mode != FanMode::Custom || !s.fan_guard {
            if self.guard_active {
                self.apply_fan();
            }
            return;
        }
        if !self.guard_active && hot >= 90.0 {
            self.guard_active = true;
            crate::log(&format!("fan guard: {hot} °C in Custom mode -> Max"));
            self.hw(|a| a.set_fan_mode(FanMode::Max));
        } else if self.guard_active && hot < 75.0 {
            crate::log("fan guard: cooled down -> back to Custom");
            self.apply_fan();
        }
    }

    /// Milliseconds since the last key press or mouse movement.
    #[cfg(target_os = "linux")]
    fn idle_ms() -> u32 {
        crate::sys::idle_ms().unwrap_or(0)
    }

    #[cfg(windows)]
    fn idle_ms() -> u32 {
        let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        unsafe {
            if !GetLastInputInfo(&mut li).as_bool() {
                return 0;
            }
            GetTickCount().wrapping_sub(li.dwTime)
        }
    }

    /// Where Pulse can't dim the keyboard, the laptop does "off when idle" itself.
    fn set_own_timeout(&mut self, on: bool) {
        if self.own_timeout == Some(on) {
            return;
        }
        self.own_timeout = Some(on);
        if let Some(Err(e)) = self.hw(|a| a.set_light_timeout(on)) {
            crate::log(&format!("keyboard light off when idle: {e}"));
        }
    }

    fn check_idle(&mut self, s: &Settings) {
        if !s.backlight_timeout {
            if self.kb_off {
                self.kb_off = false;
                self.glow_paused.store(false, Ordering::Relaxed);
                self.apply_lighting();
            }
            return;
        }
        let idle = Self::idle_ms();
        if !self.kb_off && idle >= 30_000 {
            self.kb_off = true;
            self.glow_paused.store(true, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(60)); // let the glow thread park
            self.hw(|a| {
                let _ = a.set_kb_effect(0, 0, 0, 0, [0; 3]);
            });
        } else if self.kb_off && idle < 30_000 {
            self.kb_off = false;
            self.apply_lighting();
        }
    }

    /// Linux: the power mode can change outside Pulse, through the desktop's own slider, or
    /// the Acer key when it isn't set to open Pulse. Follow it, so Pulse shows and keeps what
    /// the person chose.
    #[cfg(target_os = "linux")]
    fn follow_profile(&mut self) {
        // the Acer key: being put back at this moment (acpi/linux.rs)
        if crate::acpi::KEY_OPENS_PULSE.load(Ordering::Relaxed) && crate::acpi::just_pressed() {
            return;
        }
        let Some(now) = self.hw(|a| a.profile()).flatten().map(|p| p.nearest(crate::model::modes())) else { return };
        if now == self.effective_profile {
            return;
        }
        // right after Pulse set it nobody chose this: the desktop's service set its own idea
        if self.profile_set.elapsed() < Duration::from_secs(4) {
            crate::log(&format!("the desktop's power service changed the mode back to {now:?}; leaving its slider alone from now on"));
            self.slider_fights = true;
            self.apply_profile();
            return;
        }
        crate::log(&format!("power mode changed outside Pulse: {now:?}"));
        self.hw(|a| a.accept_profile());
        self.effective_profile = now;
        if self.rule.as_ref().is_none_or(|r| r.profile < 0) {
            let mut s = self.sh.settings.lock().unwrap();
            s.profile = now;
            s.save();
        }
    }

    /// Fills in what the shared effects show. The app-colour palette is worked out once per app.
    fn update_live(&mut self) {
        let r = *self.readings.lock().unwrap();
        let l = self.settings().lighting;
        let app_colours = l.effect == Effect::AppColors || l.effect == Effect::Mix && l.glow.mix.contains(&Effect::AppColors);
        if app_colours && self.pal_exe != self.fg_exe {
            self.pal_exe = self.fg_exe.clone();
            let pal = if crate::sys::is_shell_exe(&self.fg_exe) {
                None
            } else {
                crate::appinfo::get(&self.fg_exe).icon.map(|px| crate::media::palette_of(&px))
            };
            // Pulse itself and the desktop keep the last app's colours
            if pal.is_some() || self.live.lock().unwrap().app_palette.is_none() {
                self.live.lock().unwrap().app_palette = pal;
            }
        }
        let mut l = self.live.lock().unwrap();
        l.cpu_t = r[0];
        l.gpu_t = r[1];
        l.cpu_l = r[2];
        l.gpu_l = r[3];
        l.cpu_rpm = self.last_sensors.cpu_rpm as f32;
        l.gpu_rpm = self.last_sensors.gpu_rpm as f32;
        l.battery = self.power.battery_pct;
        l.on_ac = self.power.on_ac;
        l.charging = self.power.charging;
        l.profile = self.effective_profile;
        crate::lights::readings(&l);
    }

    /// Lighting layers: a muted microphone, Caps Lock, and a warning pulse when the battery runs low.
    fn update_layers(&mut self, s: &Settings) {
        let mic = s.layer_mic && crate::audio::mic_muted().unwrap_or(false);
        crate::fx::MIC_MUTED.store(mic, Ordering::Relaxed);
        crate::fx::CAPS_ON.store(s.layer_caps && crate::keys::caps_on(), Ordering::Relaxed);
        let now = (crate::fx::CAPS_ON.load(Ordering::Relaxed), mic);
        if s.lighting.effect == Effect::Static && now != self.layers_drawn && !self.kb_off {
            self.apply_lighting();
        }
        // battery low: two amber pulses at 20 %, three at 10 %, once each until the charger goes in
        let p = self.power;
        if p.on_ac || p.battery_pct < 0 {
            self.batt_warned = 0;
        } else if s.layer_battery {
            let level = if p.battery_pct <= 10 { 10 } else if p.battery_pct <= 20 { 20 } else { 0 };
            if level != 0 && (self.batt_warned == 0 || level < self.batt_warned) {
                self.batt_warned = level;
                crate::log(&format!("battery low: {} %", p.battery_pct));
                self.flash([255, 140, 0], if level == 10 { 3 } else { 2 });
            }
        }
    }

    fn poll(&mut self, on_tel: &dyn Fn(Telemetry)) {
        if let Some(sn) = self.hw(|a| a.sensors()) {
            self.last_sensors = sn;
        }
        #[cfg(target_os = "linux")]
        self.follow_profile();
        let p = stats::power();
        if p.on_ac != self.power.on_ac {
            self.power = p;
            self.apply_profile();
        }
        self.power = p;
        self.check_rules();
        if self.check_night() {
            self.apply_extras();
            self.apply_lighting();
        }
        let mut s = self.settings();
        self.fan_guard(&s);
        self.learn(&mut s);
        self.update_curve(&s);
        let alert = self.check_alert(&s);
        // loads are always measured now: game sessions, the phone and Thermal lighting need them
        let st = Some(self.monitor.get_or_insert_with(Monitor::new).sample());
        if let Some(x) = st {
            *self.readings.lock().unwrap() = [self.last_sensors.cpu_temp, self.last_sensors.gpu_temp, x.cpu_load, x.gpu_load];
        }
        self.update_live();
        self.update_layers(&s);
        self.trial.check();
        on_tel(Telemetry {
            sensors: self.last_sensors,
            stats: st,
            power: self.power,
            zones: *self.zones.lock().unwrap(),
            guard_active: self.guard_active,
            effective_profile: self.effective_profile,
            hw_error: self.sh.hw_error.clone(),
            kb_idle_off: self.kb_off,
            fg_exe: self.fg_exe.clone(),
            rule: self.rule.as_ref().map(|r| r.exe.clone()),
            alert,
            news: self.news.take(),
            night: if !self.night { 0 } else if self.night_over.is_some() { 1 } else { 2 },
            clocks: if self.clocks_error.is_empty() { self.clocks } else { (0, 0) },
            clocks_error: self.clocks_error.clone(),
        });
    }

    fn run(&mut self, rx: Receiver<Cmd>, on_tel: impl Fn(Telemetry)) {
        let mut next_poll = Instant::now();
        let mut next_idle = Instant::now();
        let mut last_wall = SystemTime::now();
        let m = crate::model::get();
        let (dims, own) = (m.keyboard.settable(), m.keyboard == crate::model::Keyboard::OwnKey && m.features.light_timeout);
        loop {
            let s_timeout = dims && self.sh.settings.lock().unwrap().backlight_timeout;
            let now = Instant::now();
            let mut wake = next_poll;
            if s_timeout {
                wake = wake.min(next_idle);
            }
            match rx.recv_timeout(wake.saturating_duration_since(now)) {
                Ok(Cmd::ApplyFan) => self.apply_fan(),
                Ok(Cmd::ApplyProfile) => self.apply_profile(),
                Ok(Cmd::ApplyLighting) => {
                    self.night_by_hand();
                    if self.kb_off {
                        self.kb_off = false;
                    }
                    self.apply_lighting()
                }
                Ok(Cmd::ApplyGlowCfg) => {
                    self.night_by_hand();
                    self.sync_game_keys();
                    self.sync_glow_cfg()
                }
                Ok(Cmd::NightChanged) => {
                    self.night = false;
                    self.night_over = None;
                    self.check_night();
                    self.apply_extras();
                    self.apply_lighting();
                }
                Ok(Cmd::Flash(c, n)) => self.flash(c, n),
                Ok(Cmd::ApplyExtras) => self.apply_extras(),
                Ok(Cmd::ApplyClocks) => self.apply_clocks(),
                Ok(Cmd::RulesChanged) => {
                    let old = self.rule.take();
                    self.reapply(old.as_ref(), None);
                    self.check_rules();
                }
                Ok(Cmd::Visible(v)) => {
                    self.visible = v;
                    next_poll = Instant::now();
                }
                Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = Instant::now();
            let s = self.settings();
            if own {
                self.set_own_timeout(s.backlight_timeout);
            }
            if s_timeout && s.backlight_timeout && now >= next_idle {
                self.check_idle(&s);
                next_idle = now + Duration::from_millis(if self.kb_off { 150 } else { 1000 });
            } else if !s.backlight_timeout && self.kb_off {
                self.check_idle(&s);
            }
            if now >= next_poll {
                // Woke from sleep? The BIOS may have reset fans / lighting: re-apply everything.
                let wall = SystemTime::now();
                if wall.duration_since(last_wall).unwrap_or_default() > Duration::from_secs(20) {
                    crate::log("resume detected, re-applying settings");
                    self.apply_all();
                }
                last_wall = wall;
                self.poll(&on_tel);
                next_poll = now + Duration::from_millis(if self.visible { 1000 } else { 2000 });
            }
        }
        self.save_learned();
        // Leaving: software effects can't run without us, so hand the keyboard a hardware wave.
        let l = self.settings().lighting;
        if self.clocks != (0, 0) {
            let _ = crate::gpu::set_offsets(0, 0);
        }
        self.trial.end();
        self.stop_glow();
        self.stop_audio();
        self.stop_fx();
        if l.effect.software() && crate::model::get().keyboard.zones() {
            self.hw(|a| a.set_kb_effect(3, 5, l.brightness, 2, [0; 3]));
        }
    }
}
