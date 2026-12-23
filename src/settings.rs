//! Persistent settings in %APPDATA%\Pulse\settings.json (Linux: ~/.config/pulse-acer/settings.json;
//! not ~/.config/pulse, which is PulseAudio's)

use crate::custom::CustomFx;
use crate::hw::{FanMode, Profile};
use crate::lights::LightCfg;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Effect {
    Static,
    Breathing,
    Neon,
    #[default]
    Wave,
    Shifting,
    Zoom,
    ScreenGlow,
    Thermal,
    /// The keyboard follows the sound playing: bass on the left, treble on the right.
    Audio,
    /// Colours from the cover art of whatever is playing.
    AlbumArt,
    /// Colours from the icon of the app in front.
    AppColors,
    /// CPU / GPU load as a bar across the zones.
    LoadMeter,
    /// Battery level as a bar; charging fills in a loop.
    Battery,
    /// Slow drifting gradients from a palette.
    Aurora,
    /// Warm flicker, optionally growing with load.
    Fire,
    /// A light chasing across the keys at the fans' speed.
    Airflow,
    /// The power mode's colour, with a sweep when it changes.
    PowerMode,
    /// Colour temperature by time of day.
    Daylight,
    /// Key presses send colour ripples across the zones.
    Typing,
    // only offered on per-key keyboards (keyshow.rs)
    /// Drops of light falling down the columns.
    CodeRain,
    /// Rockets that climb and burst.
    Fireworks,
    /// Slow blobs that drift, meet and part.
    LavaLamp,
    /// Single keys flaring up and fading.
    Starlight,
    /// A snake that hunts for its food by itself.
    Snake,
    /// Colour winding into the middle.
    Vortex,
    /// One the person made (custom.rs), on any colour keyboard.
    Custom,
    /// A different effect on each quarter (mixer.rs).
    Mix,
}

impl Effect {
    pub const ALL: [Effect; 27] = [
        Effect::Static,
        Effect::Breathing,
        Effect::Neon,
        Effect::Wave,
        Effect::Shifting,
        Effect::Zoom,
        Effect::ScreenGlow,
        Effect::Thermal,
        Effect::Audio,
        Effect::AlbumArt,
        Effect::AppColors,
        Effect::LoadMeter,
        Effect::Battery,
        Effect::Aurora,
        Effect::Fire,
        Effect::Airflow,
        Effect::PowerMode,
        Effect::Daylight,
        Effect::Typing,
        Effect::CodeRain,
        Effect::Fireworks,
        Effect::LavaLamp,
        Effect::Starlight,
        Effect::Snake,
        Effect::Vortex,
        Effect::Custom,
        Effect::Mix,
    ];
    pub fn index(self) -> i32 {
        Self::ALL.iter().position(|e| *e == self).unwrap() as i32
    }
    pub fn from_index(i: i32) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or_default()
    }
    /// Hardware mode byte for effects the keyboard runs itself.
    pub fn hw_mode(self) -> Option<u8> {
        Some(match self {
            Effect::Breathing => 1,
            Effect::Neon => 2,
            Effect::Wave => 3,
            Effect::Shifting => 4,
            Effect::Zoom => 5,
            _ => return None,
        })
    }
    /// Effects Pulse draws itself, zone by zone.
    pub fn software(self) -> bool {
        !matches!(self, Effect::Static) && self.hw_mode().is_none()
    }
    /// Effects drawn by Pulse's shared effect engine (fx::run).
    pub fn engine(self) -> bool {
        self.index() >= Effect::AppColors.index()
    }
    /// Needs a light under every key.
    pub fn per_key_only(self) -> bool {
        (Effect::CodeRain.index()..=Effect::Vortex.index()).contains(&self.index())
    }
    pub fn uses_color(self) -> bool {
        matches!(self, Effect::Breathing | Effect::Shifting | Effect::Zoom)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlowCfg {
    pub single: bool,
    pub reaction: u8, // 0 fast, 1 normal, 2 smooth
    pub punch: u8,    // 0 natural, 1 vivid, 2 extra
    pub keep_lit: bool,
    pub mirror: bool,
    pub brightness: u8,
    /// Audio: 0 spectrum (bass left, treble right), 1 pulse (whole keyboard to the beat), 2 album colours
    pub audio_style: u8,
    /// Audio: 0 low, 1 normal, 2 high
    pub audio_sens: u8,
    /// Audio: glow softly when nothing is playing instead of going dark
    pub audio_idle: bool,
    /// Thermal: 0 each chip (a gradient from CPU to GPU), 1 the hotter chip on every zone
    pub thermal_mode: u8,
    /// Thermal: temperatures (°C) shown as coolest and hottest colour
    pub thermal_lo: u8,
    pub thermal_hi: u8,
    /// Thermal: keys breathe, faster as the load rises
    pub thermal_breathe: bool,
    /// Load meter: 0 CPU, 1 GPU, 2 whichever is busier
    pub meter_src: u8,
    /// Aurora: 0 northern lights, 1 sunset, 2 ocean, 3 synthwave
    pub aurora_palette: u8,
    /// Fire: burns brighter and faster with the CPU load
    pub fire_load: bool,
    /// Typing: 0 rainbow (each press a new colour), 1 your colour
    pub typing_style: u8,
    /// Mix: the effect on each quarter; Static is one colour, the zone's
    pub mix: crate::mixer::Mix,
    /// Filled in from Lighting when the effect starts (not saved here)
    #[serde(skip)]
    pub color: [u8; 3],
    #[serde(skip)]
    pub speed: u8,
    #[serde(skip)]
    pub custom: CustomFx,
    /// The zones' colours, black where they are off
    #[serde(skip)]
    pub zones: [[u8; 3]; 4],
}

impl Default for GlowCfg {
    fn default() -> Self {
        GlowCfg {
            single: false, reaction: 1, punch: 1, keep_lit: false, mirror: false, brightness: 100,
            audio_style: 0, audio_sens: 1, audio_idle: true,
            thermal_mode: 0, thermal_lo: 45, thermal_hi: 90, thermal_breathe: true,
            meter_src: 2, aurora_palette: 0, fire_load: true, typing_style: 0, mix: crate::mixer::START, color: [255, 0, 40], speed: 5,
            custom: CustomFx::default(), zones: [[255, 0, 40]; 4],
        }
    }
}

/// A saved lighting look.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Preset {
    pub name: String,
    pub lighting: Lighting,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lighting {
    pub effect: Effect,
    pub zone_colors: [[u8; 3]; 4],
    pub zone_on: [bool; 4],
    pub color: [u8; 3],
    pub speed: u8,     // 1..=9
    pub direction: u8, // 1 = right-to-left, 2 = left-to-right
    pub brightness: u8,
    pub recent: Vec<[u8; 3]>,
    pub glow: GlowCfg,
    /// Static on a per-key keyboard: keys with a colour of their own (scan code, colour).
    /// 0x100 is added to the scan code of the E0 keys.
    pub keys: Vec<(u16, [u8; 3])>,
    /// The effect shown by Effect::Custom; a copy, so presets keep theirs
    pub custom: CustomFx,
}

impl Default for Lighting {
    fn default() -> Self {
        Lighting {
            effect: Effect::Wave,
            zone_colors: [[255, 0, 40]; 4],
            zone_on: [true; 4],
            color: [255, 0, 40],
            speed: 5,
            direction: 2,
            brightness: 100,
            recent: Vec::new(),
            glow: GlowCfg::default(),
            keys: Vec::new(),
            custom: CustomFx::default(),
        }
    }
}

impl Lighting {
    /// Everything the effects Pulse draws need to know.
    pub fn for_effects(&self) -> GlowCfg {
        GlowCfg {
            brightness: self.brightness,
            color: self.color,
            speed: self.speed,
            custom: self.custom.clone(),
            zones: std::array::from_fn(|z| if self.zone_on[z] { self.zone_colors[z] } else { [0; 3] }),
            ..self.glow.clone()
        }
    }

    pub fn push_recent(&mut self, c: [u8; 3]) {
        self.recent.retain(|x| *x != c);
        self.recent.insert(0, c);
        self.recent.truncate(9);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub fan_mode: FanMode,
    pub fan_cpu: u8,
    pub fan_gpu: u8,
    pub profile: Profile,
    pub lighting: Lighting,
    pub fahrenheit: bool,
    pub block_win_keys: bool,
    pub backlight_timeout: bool,
    pub launch_vk: u32,
    pub launch_scan: u32,
    /// how long it takes to repeat while held, in ms (0: not known yet)
    pub launch_repeat: u32,
    pub launch_block: bool,
    pub sync_windows_power: bool,
    pub fan_guard: bool,
    /// NitroSense key opens Pulse; NitroSense's service and sign-in task are switched off.
    pub replace_nitrosense: bool,
    /// Event type and key number of the hardware event the NitroSense key sends.
    pub launch_hw: Vec<u8>,
    /// Custom fan mode follows the temperature curves below instead of fixed speeds.
    pub fan_curve: bool,
    /// Fan % at the temperatures in CURVE_T.
    pub curve_cpu: [u8; 5],
    pub curve_gpu: [u8; 5],
    /// The curve is one Pulse learns: the quietest that stays under `learn_target` °C (learn.rs).
    /// Kept apart from the curve drawn by hand.
    pub learn_on: bool,
    pub learn_target: u8,
    pub learn_cpu: [u8; 5],
    pub learn_gpu: [u8; 5],
    /// Per-app profiles: applied while that app is in front.
    pub app_rules: Vec<AppRule>,
    pub alert_on: bool,
    pub alert_temp: u8,
    pub notify_flash: bool,
    pub notify_color: [u8; 3],
    pub overlay_on: bool,
    /// Phone remote: serve the phone app on the home network.
    pub remote_on: bool,
    /// Pairing key the phone must send (hex, 128 bits). Made when the remote is first switched on.
    pub remote_key: String,
    /// Effects the person made or got from someone
    pub my_effects: Vec<CustomFx>,
    /// Calmer lights at night (minutes after midnight), over the normal lighting and under
    /// a game's profile
    pub night_on: bool,
    pub night_from: u16,
    pub night_to: u16,
    /// "" the same lighting, only dimmer; NIGHT_WARM; else a preset's name
    pub night_look: String,
    /// brightest the lights get at night
    pub night_max: u8,
    /// Layer: a game's keys stand out while its profile is on (gamekeys.rs)
    pub game_keys: bool,
    pub game_color: [u8; 3],
    /// Saved lighting looks.
    pub presets: Vec<Preset>,
    /// Apps game boost should never suggest closing.
    pub boost_keep: Vec<String>,
    /// Lighting layers shown over Pulse-driven effects and Static
    pub layer_mic: bool,
    pub layer_caps: bool,
    /// Amber pulses at 20 % and 10 % on battery (any effect)
    pub layer_battery: bool,
    /// Ctrl+Alt+P power mode, Ctrl+Alt+E next effect, Ctrl+Alt+K lights on / off
    pub shortcuts: bool,
    /// Overlay: 0 top right, 1 top left, 2 bottom right, 3 bottom left
    pub overlay_corner: u8,
    /// Overlay: 0 small, 1 normal, 2 large
    pub overlay_size: u8,
    /// Overlay: 40..=100 %
    pub overlay_opacity: u8,
    pub overlay_mode_row: bool,
    pub overlay_fps: bool,
    pub overlay_chips: bool,
    pub overlay_fans: bool,
    /// Tray icon click opens the quick panel (else the window)
    pub tray_quick: bool,
    /// The light bar and the lid logo, on laptops that have them
    pub bar: LightCfg,
    pub logo: LightCfg,
    /// NVIDIA clock offsets in MHz: 0 never, 1 in Performance and Turbo, 2 in every mode
    pub oc_when: u8,
    pub oc_core: i32,
    pub oc_mem: i32,
    /// The GPU modes' numbers (NVIDIA only, hybrid) worked out before a switch, and when the
    /// laptop had started then: they hold until it restarts
    pub gpu_codes: [u8; 2],
    pub gpu_codes_boot: u64,
    /// Keyboard light keys taught by hand: brighter, dimmer (0: none)
    pub light_keys: [u32; 2],
    /// This laptop's keyboard light keys were seen working
    pub light_keys_seen: bool,
    /// The NitroSense key and the quick wheel: 0 always opens Pulse, 1 the wheel when
    /// held and in games, 2 always the wheel
    pub wheel: u8,
    /// A small pop-up when Caps, Num or Scroll Lock changes
    pub lock_popup: bool,
    /// Pulse's sounds for the charger, instead of the system's (sounds::NAMES)
    pub charge_sounds: bool,
    pub charge_in: u8,
    pub charge_out: u8,
    pub charge_volume: u8,
    /// Linux: "Start at sign-in" was switched on once, or decided by the person
    pub autostart_set: bool,
    /// a keyboard only its own key sets: `backlight_timeout` was taken over from the laptop once
    pub own_timeout_read: bool,
}

/// Set in demo/snapshot runs so sample changes never reach the real settings file.
pub static NO_SAVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Temperatures (°C) of the fan-curve points.
pub const CURVE_T: [f32; 5] = [40.0, 55.0, 70.0, 80.0, 90.0];

/// Where a learned curve starts.
pub const LEARN_START: [u8; 5] = [25, 35, 55, 75, 100];
/// Settings::night_look: a warm, still glow
pub const NIGHT_WARM: &str = "*warm";

/// Fan % for temperature `t` on a curve: straight lines between the points, flat outside them.
pub fn curve_at(c: &[u8; 5], t: f32) -> u8 {
    if t <= CURVE_T[0] {
        return c[0];
    }
    for i in 1..5 {
        if t <= CURVE_T[i] {
            let f = (t - CURVE_T[i - 1]) / (CURVE_T[i] - CURVE_T[i - 1]);
            return (c[i - 1] as f32 + (c[i] as f32 - c[i - 1] as f32) * f).round().clamp(0.0, 100.0) as u8;
        }
    }
    c[4]
}

/// An app and what changes while it is in front. -1 keeps the normal setting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppRule {
    /// File name, lower case, e.g. "valorant.exe"
    pub exe: String,
    /// -1 keep, else a Profile index: 0 quiet, 1 balanced, 2 performance, 3 turbo, 4 eco
    pub profile: i8,
    /// -1 keep, 0 auto, 1 max, 2 custom speeds, 3 custom curve
    pub fan: i8,
    /// -1 keep, else an Effect index
    pub effect: i8,
    /// A saved lighting preset by name; overrides `effect` when set.
    pub preset: String,
    /// Game lighting: -1 off, 0 by the game's name, else 1.. of gamekeys::KINDS
    pub keys: i8,
    /// Where the exe was when the profile was made, for its name and icon
    pub path: String,
}

impl Default for AppRule {
    fn default() -> Self {
        AppRule { exe: String::new(), profile: 2, fan: -1, effect: -1, preset: String::new(), keys: 0, path: String::new() }
    }
}

impl AppRule {
    pub fn apply(&self, s: &mut Settings) {
        if self.profile >= 0 {
            s.profile = Profile::from_index(self.profile as i32);
        }
        match self.fan {
            0 => s.fan_mode = FanMode::Auto,
            1 => s.fan_mode = FanMode::Max,
            2 => {
                s.fan_mode = FanMode::Custom;
                s.fan_curve = false;
            }
            3 => {
                s.fan_mode = FanMode::Custom;
                s.fan_curve = true;
            }
            _ => {}
        }
        if let Some(p) = s.presets.iter().find(|p| !self.preset.is_empty() && p.name == self.preset) {
            let recent = std::mem::take(&mut s.lighting.recent);
            s.lighting = p.lighting.clone();
            s.lighting.recent = recent;
        } else if self.effect >= 0 {
            s.lighting.effect = Effect::from_index(self.effect as i32);
        }
    }
}

impl Settings {
    /// The curves the fans follow in Curve mode: the person's own, or the learned ones.
    pub fn curves(&self) -> ([u8; 5], [u8; 5]) {
        if self.learn_on { (self.learn_cpu, self.learn_gpu) } else { (self.curve_cpu, self.curve_gpu) }
    }

    /// Night falls between these two times, usually over midnight. `now`: minutes after it.
    pub fn is_night(&self, now: u16) -> bool {
        let (a, b) = (self.night_from, self.night_to);
        self.night_on && if a <= b { (a..b).contains(&now) } else { now >= a || now < b }
    }

    /// Puts the night's lighting over the normal one.
    pub fn apply_night(&mut self) {
        let normal = self.lighting.clone();
        if self.night_look == NIGHT_WARM {
            self.lighting = Lighting { effect: Effect::Static, zone_colors: [[255, 96, 20]; 4], zone_on: [true; 4], brightness: 100, ..normal };
            self.lighting.keys.clear();
        } else if let Some(p) = self.presets.iter().find(|p| !self.night_look.is_empty() && p.name == self.night_look) {
            self.lighting = Lighting { recent: normal.recent, ..p.lighting.clone() };
        }
        // lights that are off stay off
        let most = if normal.brightness == 0 { 0 } else { self.night_max };
        self.lighting.brightness = self.lighting.brightness.min(most);
        self.bar.brightness = self.bar.brightness.min(self.night_max);
        self.logo.brightness = self.logo.brightness.min(self.night_max);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nights() {
        let mut s = Settings { night_on: true, ..Default::default() };
        for (h, night) in [(20, false), (21, true), (23, true), (0, true), (6, true), (7, false), (12, false)] {
            assert_eq!(s.is_night(h * 60), night, "{h}");
        }
        (s.night_from, s.night_to) = (60, 300);
        assert!(s.is_night(60) && s.is_night(299) && !s.is_night(300) && !s.is_night(0));
        s.night_on = false;
        assert!(!s.is_night(100));
    }

    #[test]
    fn night_dims_and_keeps_off_off() {
        let mut s = Settings::default();
        s.apply_night();
        assert_eq!((s.lighting.effect, s.lighting.brightness, s.bar.brightness), (Effect::Wave, 30, 30));
        let mut s = Settings { night_look: NIGHT_WARM.into(), ..Default::default() };
        s.lighting.brightness = 0;
        s.apply_night();
        assert_eq!((s.lighting.effect, s.lighting.brightness), (Effect::Static, 0));
        let mut s = Settings { night_look: "gone".into(), ..Default::default() };
        s.lighting.brightness = 10;
        s.apply_night();
        assert_eq!(s.lighting.brightness, 10);
    }

    /// Settings saved by an older Pulse still load.
    #[test]
    fn old_files_load() {
        let s: Settings = serde_json::from_str(r#"{"lighting":{"effect":"Vortex"},"app_rules":[{"exe":"a.exe","profile":1}]}"#).unwrap();
        assert_eq!((s.lighting.effect, s.app_rules[0].keys, s.learn_target), (Effect::Vortex, 0, 75));
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            fan_mode: FanMode::Auto,
            fan_cpu: 50,
            fan_gpu: 50,
            profile: Profile::Balanced,
            lighting: Lighting::default(),
            fahrenheit: false,
            block_win_keys: false,
            backlight_timeout: false,
            launch_vk: 0,
            launch_scan: 0,
            launch_repeat: 0,
            launch_block: false,
            sync_windows_power: true,
            fan_guard: true,
            replace_nitrosense: true,
            // Acer "gaming key" event (type 0x07), key 0x05: the NitroSense key on the AN515-58
            launch_hw: vec![0x07, 0x05],
            fan_curve: false,
            curve_cpu: [25, 35, 55, 75, 100],
            curve_gpu: [25, 35, 55, 75, 100],
            learn_on: false,
            learn_target: 75,
            learn_cpu: LEARN_START,
            learn_gpu: LEARN_START,
            app_rules: Vec::new(),
            alert_on: true,
            alert_temp: 90,
            notify_flash: true,
            notify_color: [255, 255, 255],
            overlay_on: false,
            remote_on: false,
            remote_key: String::new(),
            my_effects: crate::custom::examples(),
            night_on: false,
            night_from: 21 * 60,
            night_to: 7 * 60,
            night_look: String::new(),
            night_max: 30,
            game_keys: false,
            game_color: [255, 40, 40],
            presets: Vec::new(),
            boost_keep: Vec::new(),
            layer_mic: true,
            layer_caps: false,
            layer_battery: true,
            shortcuts: true,
            overlay_corner: 0,
            overlay_size: 1,
            overlay_opacity: 90,
            overlay_mode_row: true,
            overlay_fps: true,
            overlay_chips: true,
            overlay_fans: true,
            tray_quick: true,
            bar: LightCfg::default(),
            logo: LightCfg::default(),
            oc_when: 0,
            oc_core: 0,
            oc_mem: 0,
            gpu_codes: [0; 2],
            gpu_codes_boot: 0,
            light_keys: [0; 2],
            light_keys_seen: false,
            wheel: 1,
            lock_popup: true,
            charge_sounds: true,
            charge_in: 0,
            charge_out: 0,
            charge_volume: 70,
            autostart_set: false,
            own_timeout_read: false,
        }
    }
}

#[cfg(windows)]
pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let d = base.join("Pulse");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// $XDG_CONFIG_HOME/pulse-acer, normally ~/.config/pulse-acer (PulseAudio owns ~/.config/pulse)
#[cfg(not(windows))]
pub fn dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    let d = base.join("pulse-acer");
    let _ = std::fs::create_dir_all(&d);
    d
}

impl Settings {
    pub fn load() -> (Self, bool) {
        match std::fs::read_to_string(dir().join("settings.json")) {
            Ok(s) => {
                let mut st: Settings = serde_json::from_str(&s).unwrap_or_default();
                // an everyday key (e.g. Win) caught by mistake while learning: forget it
                if crate::keys::ordinary_key(st.launch_vk) {
                    st.launch_vk = 0;
                    st.launch_scan = 0;
                }
                if st.launch_hw.is_empty() {
                    st.launch_hw = vec![0x07, 0x05];
                }
                (st, true)
            }
            Err(_) => (Settings::default(), false),
        }
    }
    pub fn save(&self) {
        if NO_SAVE.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let tmp = dir().join("settings.json.tmp");
        if std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap()).is_ok() {
            let _ = std::fs::rename(&tmp, dir().join("settings.json"));
        }
    }
}
