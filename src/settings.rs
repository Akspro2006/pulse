//! Persistent settings in %APPDATA%\Pulse\settings.json (Linux: ~/.config/pulse-acer/settings.json;
//! not ~/.config/pulse, which is PulseAudio's)

use crate::hw::{FanMode, Profile};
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
}

impl Effect {
    pub const ALL: [Effect; 10] = [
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
        matches!(self, Effect::ScreenGlow | Effect::Thermal | Effect::Audio | Effect::AlbumArt)
    }
    pub fn uses_color(self) -> bool {
        matches!(self, Effect::Breathing | Effect::Shifting | Effect::Zoom)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
}

impl Default for GlowCfg {
    fn default() -> Self {
        GlowCfg {
            single: false, reaction: 1, punch: 1, keep_lit: false, mirror: false, brightness: 100,
            audio_style: 0, audio_sens: 1, audio_idle: true,
            thermal_mode: 0, thermal_lo: 45, thermal_hi: 90, thermal_breathe: true,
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

#[derive(Clone, Debug, Serialize, Deserialize)]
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
        }
    }
}

impl Lighting {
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
    /// Saved lighting looks.
    pub presets: Vec<Preset>,
    /// Apps game boost should never suggest closing.
    pub boost_keep: Vec<String>,
}

/// Set in demo/snapshot runs so sample changes never reach the real settings file.
pub static NO_SAVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Temperatures (°C) of the fan-curve points.
pub const CURVE_T: [f32; 5] = [40.0, 55.0, 70.0, 80.0, 90.0];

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
    /// -1 keep, 0 quiet, 1 balanced, 2 performance
    pub profile: i8,
    /// -1 keep, 0 auto, 1 max, 2 custom speeds, 3 custom curve
    pub fan: i8,
    /// -1 keep, else an Effect index
    pub effect: i8,
    /// A saved lighting preset by name; overrides `effect` when set.
    pub preset: String,
    /// Where the exe was when the profile was made, for its name and icon
    pub path: String,
}

impl Default for AppRule {
    fn default() -> Self {
        AppRule { exe: String::new(), profile: 2, fan: -1, effect: -1, preset: String::new(), path: String::new() }
    }
}

impl AppRule {
    pub fn apply(&self, s: &mut Settings) {
        match self.profile {
            0 => s.profile = Profile::Quiet,
            1 => s.profile = Profile::Balanced,
            2 => s.profile = Profile::Performance,
            _ => {}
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
            launch_block: false,
            sync_windows_power: true,
            fan_guard: true,
            replace_nitrosense: true,
            // Acer "gaming key" event (type 0x07), key 0x05: the NitroSense key on the AN515-58
            launch_hw: vec![0x07, 0x05],
            fan_curve: false,
            curve_cpu: [25, 35, 55, 75, 100],
            curve_gpu: [25, 35, 55, 75, 100],
            app_rules: Vec::new(),
            alert_on: true,
            alert_temp: 90,
            notify_flash: true,
            notify_color: [255, 255, 255],
            overlay_on: false,
            remote_on: false,
            remote_key: String::new(),
            presets: Vec::new(),
            boost_keep: Vec::new(),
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
