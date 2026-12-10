//! Linux backend: the same controls through what the kernel offers (see docs/linux.md).
//!
//!   - Sensors and fans: the mainline acer-wmi driver's hwmon device, named "acer"
//!     (temp1 CPU, temp2 GPU, temp3 system, fan1 CPU, fan2 GPU; Linux 6.14+). Fan control
//!     is its pwm1 / pwm2 with pwmN_enable 0 = full speed, 1 = manual, 2 = automatic,
//!     on models the driver enables it for (Linux 6.19+).
//!   - Power modes: acer-wmi's platform profile (/sys/class/platform-profile, or the older
//!     /sys/firmware/acpi/platform_profile).
//!   - Keyboard colours: /dev/acer-gkbbl-0 and /dev/acer-gkbbl-static-0 from the out-of-tree
//!     acer-predator-turbo-and-rgb-keyboard-linux-module. Mainline has no keyboard colour control.
//!
//! Nothing here needs root if the udev rule in packaging/linux is installed: it gives the
//! "pulse-acer" group write access to just these files.
//!
//! Untested on real hardware: written from the kernel sources, not run on a laptop.

use super::{FanMode, Profile, Sensors};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

const KB_DYNAMIC: &str = "/dev/acer-gkbbl-0";
const KB_STATIC: &str = "/dev/acer-gkbbl-static-0";
const PROFILE_CLASS: &str = "/sys/class/platform-profile";
const PROFILE_LEGACY: &str = "/sys/firmware/acpi/platform_profile";

pub struct Acer {
    /// acer-wmi's hwmon directory (/sys/class/hwmon/hwmonN, name "acer")
    hwmon: Option<PathBuf>,
    /// other chips' temperatures, for kernels without the acer hwmon device
    cpu_temp_fallback: Option<PathBuf>,
    gpu_temp_fallback: Option<PathBuf>,
    /// the platform profile file and the choices it takes
    profile: Option<PathBuf>,
    choices: Vec<String>,
    kb_dynamic: Option<File>,
    kb_static: Option<File>,
}

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn read_num(p: &Path) -> Option<i64> {
    read(p)?.parse().ok()
}

fn write(p: &Path, v: &str) -> Result<(), String> {
    std::fs::write(p, v).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => format!("{}: permission denied (install the udev rule, see docs/linux.md)", p.display()),
        _ => format!("{}: {e}", p.display()),
    })
}

fn writable(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

/// hwmon directories with the given chip names, in /sys/class/hwmon order.
fn hwmon_named(names: &[&str]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir("/sys/class/hwmon")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| read(&p.join("name")).is_some_and(|n| names.contains(&n.as_str())))
        .collect();
    out.sort();
    out
}

/// acer-wmi's platform profile: its own class device on Linux 6.14+, else the shared file.
fn find_profile() -> Option<(PathBuf, Vec<String>)> {
    let class = std::fs::read_dir(PROFILE_CLASS).into_iter().flatten().flatten().map(|e| e.path()).find(|p| read(&p.join("name")).as_deref() == Some("acer-wmi"));
    let (file, choices) = match class {
        Some(dir) => (dir.join("profile"), dir.join("choices")),
        None => (PathBuf::from(PROFILE_LEGACY), PathBuf::from(format!("{PROFILE_LEGACY}_choices"))),
    };
    if !file.exists() {
        return None;
    }
    let choices = read(&choices).map(|c| c.split_whitespace().map(str::to_string).collect()).unwrap_or_default();
    Some((file, choices))
}

fn open_dev(path: &str) -> Option<File> {
    match OpenOptions::new().write(true).open(path) {
        Ok(f) => Some(f),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            crate::log(&format!("{path}: {e}"));
            None
        }
    }
}

impl Acer {
    pub fn open() -> Result<Self, String> {
        let hwmon = hwmon_named(&["acer"]).into_iter().next();
        // older kernels: the CPU package sensor, and an AMD / Intel GPU's own sensor
        let cpu_temp_fallback = hwmon_named(&["coretemp", "k10temp", "zenpower"]).into_iter().next().map(|d| d.join("temp1_input"));
        let gpu_temp_fallback = hwmon_named(&["amdgpu", "nouveau"]).into_iter().last().map(|d| d.join("temp1_input"));
        let (profile, choices) = match find_profile() {
            Some((f, c)) => (Some(f), c),
            None => (None, Vec::new()),
        };
        let me = Acer { hwmon, cpu_temp_fallback, gpu_temp_fallback, profile, choices, kb_dynamic: open_dev(KB_DYNAMIC), kb_static: open_dev(KB_STATIC) };
        crate::log(&format!(
            "linux: hwmon {:?}, platform profile {:?} {:?}, keyboard {} / {}",
            me.hwmon,
            me.profile,
            me.choices,
            me.kb_dynamic.is_some(),
            me.kb_static.is_some()
        ));
        if me.hwmon.is_none() && me.profile.is_none() && me.kb_dynamic.is_none() && !Path::new(KB_DYNAMIC).exists() {
            return Err("Acer gaming controls not found: Pulse needs the acer-wmi driver (Linux 6.14+), see docs/linux.md".into());
        }
        Ok(me)
    }

    fn attr(&self, name: &str) -> Option<PathBuf> {
        self.hwmon.as_ref().map(|d| d.join(name)).filter(|p| p.exists())
    }

    /// The firmware's NitroSense key reports are switched on by the kernel driver itself.
    pub fn enable_hotkeys(&mut self) -> Result<u8, String> {
        Err("handled by the acer-wmi kernel driver".into())
    }

    /// Something the person should know: parts Pulse can see but not change.
    pub fn notice(&self) -> Option<String> {
        let locked = self.locked();
        (!locked.is_empty()).then(|| format!("Pulse can't change the {}: install its udev rule (docs/linux.md)", locked.join(", ")))
    }

    /// The parts Pulse found but may not change (no udev rule, or not in the group yet).
    pub fn locked(&self) -> Vec<&'static str> {
        let mut locked = Vec::new();
        if self.profile.as_ref().is_some_and(|p| !writable(p)) {
            locked.push("power modes");
        }
        if self.attr("pwm1_enable").is_some_and(|p| !writable(&p)) {
            locked.push("fans");
        }
        if self.kb_dynamic.is_none() && Path::new(KB_DYNAMIC).exists() {
            locked.push("keyboard lighting");
        }
        locked
    }

    // ---------------------------------------------------------------- sensors
    fn temp(&self, name: &str, fallback: &Option<PathBuf>) -> f32 {
        let p = self.attr(name).or_else(|| fallback.clone());
        p.and_then(|p| read_num(&p)).map(|m| m as f32 / 1000.0).unwrap_or(0.0)
    }

    pub fn sensors(&self) -> Sensors {
        let rpm = |n: &str| self.attr(n).and_then(|p| read_num(&p)).unwrap_or(0).max(0) as u32;
        Sensors {
            cpu_temp: self.temp("temp1_input", &self.cpu_temp_fallback),
            gpu_temp: self.temp("temp2_input", &self.gpu_temp_fallback),
            sys_temp: self.temp("temp3_input", &None),
            cpu_rpm: rpm("fan1_input"),
            gpu_rpm: rpm("fan2_input"),
        }
    }

    /// Same bits as the firmware's own answer (bit n = sensor n+1): 1 CPU temp, 2 CPU fan,
    /// 3 system temp, 6 GPU fan, 10 GPU temp. The driver only creates files for sensors
    /// the firmware reports.
    pub fn supported_sensors(&self) -> Option<u16> {
        let mut bits = 0u16;
        for (file, bit) in [("temp1_input", 0), ("fan1_input", 1), ("temp3_input", 2), ("fan2_input", 5), ("temp2_input", 9)] {
            if self.attr(file).is_some() {
                bits |= 1 << bit;
            }
        }
        if self.hwmon.is_none() && self.cpu_temp_fallback.is_some() {
            bits |= 1;
        }
        // 0 would mean "everything" to the model check; with nothing found say "CPU temp only"
        Some(if bits == 0 { 1 } else { bits })
    }

    // ---------------------------------------------------------------- fans
    /// The driver offers fan control on this model (pwm files present).
    pub fn fan_control(&self) -> bool {
        self.attr("pwm1_enable").is_some()
    }

    pub fn set_fan_mode(&self, m: FanMode) -> Result<(), String> {
        let v = match m {
            FanMode::Max => "0",
            FanMode::Custom => "1",
            FanMode::Auto => "2",
        };
        let mut any = false;
        for n in ["pwm1_enable", "pwm2_enable"] {
            if let Some(p) = self.attr(n) {
                write(&p, v)?;
                any = true;
            }
        }
        if any { Ok(()) } else { Err("fan control needs Linux 6.19+ on a supported model".into()) }
    }

    pub fn fan_mode(&self) -> Option<FanMode> {
        match read_num(&self.attr("pwm1_enable")?)? {
            0 => Some(FanMode::Max),
            1 => Some(FanMode::Custom),
            2 => Some(FanMode::Auto),
            _ => None,
        }
    }

    /// pct 0..=100 for CPU (pwm1) and GPU (pwm2); only effective in Custom mode.
    pub fn set_fan_speeds(&self, cpu: u8, gpu: u8) -> Result<(), String> {
        let to_pwm = |pct: u8| ((pct.min(100) as u32 * 255 + 50) / 100).to_string();
        if let Some(p) = self.attr("pwm1") {
            write(&p, &to_pwm(cpu))?;
        }
        if let Some(p) = self.attr("pwm2") {
            write(&p, &to_pwm(gpu))?;
        }
        Ok(())
    }

    pub fn fan_speeds(&self) -> Option<(u8, u8)> {
        let pct = |n: &str| self.attr(n).and_then(|p| read_num(&p)).map(|v| ((v.clamp(0, 255) * 100 + 127) / 255) as u8);
        Some((pct("pwm1")?, pct("pwm2").unwrap_or(0)))
    }

    // ---------------------------------------------------------------- power profile
    // acer-wmi's names for the firmware's modes: quiet, balanced, balanced-performance
    // (NitroSense's Performance), performance (Turbo) and low-power (Eco).
    pub fn set_profile(&self, p: Profile) -> Result<(), String> {
        let Some(file) = &self.profile else { return Err("no platform profile".into()) };
        let has = |c: &str| self.choices.is_empty() || self.choices.iter().any(|x| x == c);
        let name = match p {
            Profile::Quiet if has("quiet") => "quiet",
            Profile::Quiet => "low-power",
            Profile::Balanced => "balanced",
            Profile::Performance if has("balanced-performance") => "balanced-performance",
            Profile::Performance => "performance",
        };
        write(file, name)
    }

    pub fn profile(&self) -> Option<Profile> {
        match read(self.profile.as_ref()?)?.as_str() {
            "quiet" | "low-power" | "cool" => Some(Profile::Quiet),
            "balanced" => Some(Profile::Balanced),
            "balanced-performance" | "performance" => Some(Profile::Performance),
            _ => None,
        }
    }

    // ---------------------------------------------------------------- keyboard
    /// The gkbbl module's static device is there (four-zone colour keyboards).
    pub fn rgb_zones_answer(&self) -> bool {
        self.kb_static.is_some()
    }

    /// The gkbbl module's effect device is there.
    pub fn backlight_answer(&self) -> bool {
        self.kb_dynamic.is_some()
    }

    /// Same 16 bytes Pulse sends on Windows; the module passes them to the same firmware call.
    /// mode: 0 static, 1 breathing, 2 neon, 3 wave, 4 shifting, 5 zoom.
    /// speed 1..9, brightness 0..100, direction 1 = right-to-left, 2 = left-to-right.
    pub fn set_kb_effect(&self, mode: u8, speed: u8, brightness: u8, direction: u8, rgb: [u8; 3]) -> Result<(), String> {
        let Some(f) = &self.kb_dynamic else { return Err("no keyboard device".into()) };
        let mut b = [0u8; 16];
        b[0] = mode;
        b[1] = speed;
        b[2] = brightness.min(100);
        b[3] = if mode == 3 { 8 } else { 0 }; // the module's own tool sets this for Wave
        b[4] = direction;
        b[5..8].copy_from_slice(&rgb);
        b[9] = 1;
        (&*f).write_all(&b).map_err(|e| format!("{KB_DYNAMIC}: {e}"))
    }

    /// zone 0..4 (left to right)
    pub fn set_zone(&self, zone: usize, rgb: [u8; 3]) -> Result<(), String> {
        let Some(f) = &self.kb_static else { return Err("no keyboard device".into()) };
        let b = [1u8 << zone.min(3), rgb[0], rgb[1], rgb[2]];
        (&*f).write_all(&b).map_err(|e| format!("{KB_STATIC}: {e}"))
    }
}
