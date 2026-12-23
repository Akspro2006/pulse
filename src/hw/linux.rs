//! Linux backend. Two ways to the same firmware:
//!
//!   - Pulse's own small driver (packaging/linux/driver, /dev/pulse-acer) makes exactly the
//!     firmware calls Pulse makes on Windows (hw/win.rs): sensors, fans, keyboard lighting, and
//!     power modes where the kernel has none. Used first for everything it can do.
//!   - Without it, what the kernel offers by itself:
//!       - Sensors and fans: acer-wmi's hwmon device, named "acer" (temp1 CPU, temp2 GPU,
//!         temp3 system, fan1 CPU, fan2 GPU; Linux 6.14+; pwm1 / pwm2 with pwmN_enable
//!         0 = full speed, 1 = manual, 2 = automatic, on some models, Linux 6.19+).
//!       - Keyboard colours: /dev/acer-gkbbl-0 and /dev/acer-gkbbl-static-0 from the
//!         acer-predator-turbo-and-rgb-keyboard-linux-module, if that is installed.
//!   - Power modes go through acer-wmi's platform profile whenever it is there, so the kernel
//!     and the desktop's power slider know about them.
//!
//! Nothing here needs root: the udev rule in packaging/linux gives the "pulse-acer" group
//! access to just these files.
//!
//! Untested on real hardware: written from the kernel sources and Pulse's Windows side.

use super::{FanMode, Profile, Sensors};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Pulse's own driver. The numbers and byte layouts below are the ones in hw/win.rs.
const DRIVER: &str = "/dev/pulse-acer";

/// struct pulse_call in packaging/linux/driver/pulse_acer.c
#[repr(C)]
struct Call {
    method: u32,
    in_len: u32,
    input: [u8; 16],
    out_len: u32,
    out: [u8; 64],
}

/// _IOWR('P', 1, struct pulse_call)
const PULSE_CALL: u64 = 3 << 30 | (std::mem::size_of::<Call>() as u64) << 16 | (b'P' as u64) << 8 | 1;

struct Firmware(File);

impl Firmware {
    fn open() -> Option<Self> {
        let f = open_dev(DRIVER)?;
        let me = Firmware(f);
        match me.call(5, &0u32.to_le_bytes()) {
            Ok(_) => Some(me),
            Err(e) => {
                crate::log(&format!("{DRIVER}: {e}"));
                None
            }
        }
    }

    fn call(&self, method: u32, input: &[u8]) -> Result<u64, String> {
        self.exec(method, input).map(|o| u64::from_le_bytes(o[..8].try_into().unwrap()))
    }

    fn exec(&self, method: u32, input: &[u8]) -> Result<[u8; 64], String> {
        use std::os::fd::AsRawFd;
        let mut c = Call { method, in_len: input.len() as u32, input: [0; 16], out_len: 0, out: [0; 64] };
        c.input[..input.len()].copy_from_slice(input);
        if unsafe { libc::ioctl(self.0.as_raw_fd(), PULSE_CALL as _, &mut c) } != 0 {
            return Err(format!("firmware call {method}: {}", std::io::Error::last_os_error()));
        }
        Ok(c.out)
    }

    fn get(&self, method: u32, input: u32) -> Option<u64> {
        self.call(method, &input.to_le_bytes()).ok()
    }

    fn set(&self, method: u32, input: u64) -> Result<u64, String> {
        self.call(method, &input.to_le_bytes())
    }

    fn sensor(&self, id: u32) -> Option<u32> {
        let v = self.get(5, 0x01 | (id << 8))?;
        (v & 0xFF == 0).then_some(((v >> 8) & 0xFFFF) as u32)
    }
}

fn fan_mode_input(m: FanMode) -> u64 {
    match m {
        FanMode::Auto => 0x410009,
        FanMode::Max => 0x820009,
        FanMode::Custom => 0xC30009,
    }
}

fn fan_mode_from(v: u64) -> Option<FanMode> {
    match (v >> 8) & 0xFF {
        0x41 => Some(FanMode::Auto),
        0x82 => Some(FanMode::Max),
        0xC3 => Some(FanMode::Custom),
        _ => None,
    }
}

fn effect_input(mode: u8, speed: u8, brightness: u8, direction: u8, rgb: [u8; 3]) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[0] = mode;
    b[1] = speed;
    b[2] = brightness.min(100);
    b[4] = direction;
    b[5..8].copy_from_slice(&rgb);
    b[9] = 1;
    b
}

fn zone_input(zone: usize, rgb: [u8; 3]) -> u64 {
    (1u64 << zone.min(3)) | (rgb[0] as u64) << 8 | (rgb[1] as u64) << 16 | (rgb[2] as u64) << 24
}

/// The platform profile as Pulse last set or accepted it, and its file: what the Acer key's
/// change is told apart from, and put back to (acpi/linux.rs).
static OURS: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);

fn accept(file: &Path, name: &str) {
    *OURS.lock().unwrap() = Some((file.into(), name.into()));
}

/// The kernel just switched the power mode by itself: the Acer key. `undo` puts it back.
pub fn mode_key_pressed(undo: bool) -> bool {
    let ours = OURS.lock().unwrap();
    let Some((file, name)) = ours.as_ref() else { return false };
    if read(file).is_none_or(|now| now == *name) {
        return false;
    }
    if undo {
        if let Err(e) = write(file, name) {
            crate::log(&format!("power mode after the Acer key: {e}"));
        }
    }
    true
}

const KB_DYNAMIC: &str = "/dev/acer-gkbbl-0";
const KB_STATIC: &str = "/dev/acer-gkbbl-static-0";
const PROFILE_CLASS: &str = "/sys/class/platform-profile";
const PROFILE_LEGACY: &str = "/sys/firmware/acpi/platform_profile";

pub struct Acer {
    fw: Option<Firmware>,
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
        if let Some((f, now)) = profile.as_ref().and_then(|f: &PathBuf| Some((f, read(f)?))) {
            accept(f, &now);
        }
        let me = Acer { fw: Firmware::open(), hwmon, cpu_temp_fallback, gpu_temp_fallback, profile, choices, kb_dynamic: open_dev(KB_DYNAMIC), kb_static: open_dev(KB_STATIC) };
        crate::log(&format!(
            "linux: driver {}, hwmon {:?}, platform profile {:?} {:?}, keyboard {} / {}",
            me.fw.is_some(),
            me.hwmon,
            me.profile,
            me.choices,
            me.kb_dynamic.is_some(),
            me.kb_static.is_some()
        ));
        if me.hwmon.is_none() && me.profile.is_none() && !Path::new(DRIVER).exists() && !Path::new(KB_DYNAMIC).exists() {
            return Err("Acer gaming controls not found: Pulse's driver isn't loaded and the kernel offers none, see docs/linux.md".into());
        }
        Ok(me)
    }

    /// A firmware call through Pulse's driver, which lets only its own short list through.
    pub(super) fn exec(&self, method: u32, input: &[u8]) -> Result<[u8; 64], String> {
        self.fw.as_ref().ok_or("needs Pulse's driver (docs/linux.md)")?.exec(method, input)
    }

    /// The device function interface: method 1 sets, 2 gets (0x100 marks it for the driver).
    pub(super) fn apge(&self, method: u32, input: &[u8]) -> Result<[u8; 64], String> {
        self.exec(0x100 | method, input)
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
        if self.fw.is_some() {
            return locked;
        }
        let driver = Path::new(DRIVER).exists() && !writable(Path::new(DRIVER));
        if driver || self.attr("pwm1_enable").is_some_and(|p| !writable(&p)) {
            locked.push("fans");
        }
        if driver || self.kb_dynamic.is_none() && Path::new(KB_DYNAMIC).exists() {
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
        if let Some(f) = &self.fw {
            let get = |id| f.sensor(id).unwrap_or(0);
            return Sensors { cpu_temp: get(0x01) as f32, cpu_rpm: get(0x02), sys_temp: get(0x03) as f32, gpu_rpm: get(0x06), gpu_temp: get(0x0A) as f32 };
        }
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
        if let Some(v) = self.fw.as_ref().and_then(|f| f.get(5, 0)).filter(|v| v & 0xFF == 0) {
            return Some(((v >> 24) & 0xFFFF) as u16);
        }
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
    /// Through Pulse's driver, or the kernel's pwm files on models that have them.
    pub fn fan_control(&self) -> bool {
        self.fw.is_some() || self.attr("pwm1_enable").is_some()
    }

    pub fn set_fan_mode(&self, m: FanMode) -> Result<(), String> {
        if let Some(f) = &self.fw {
            return f.set(14, fan_mode_input(m)).map(|_| ());
        }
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
        if any { Ok(()) } else { Err("fan control needs Pulse's driver (docs/linux.md)".into()) }
    }

    pub fn fan_mode(&self) -> Option<FanMode> {
        if let Some(f) = &self.fw {
            return fan_mode_from(f.get(15, 9)?);
        }
        match read_num(&self.attr("pwm1_enable")?)? {
            0 => Some(FanMode::Max),
            1 => Some(FanMode::Custom),
            2 => Some(FanMode::Auto),
            _ => None,
        }
    }

    /// pct 0..=100 for CPU (pwm1) and GPU (pwm2); only effective in Custom mode.
    pub fn set_fan_speeds(&self, cpu: u8, gpu: u8) -> Result<(), String> {
        if let Some(f) = &self.fw {
            f.set(16, 0x01 | ((cpu.min(100) as u64) << 8))?;
            return f.set(16, 0x04 | ((gpu.min(100) as u64) << 8)).map(|_| ());
        }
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
        if let Some(f) = &self.fw {
            let (c, g) = (f.get(17, 1)?, f.get(17, 4)?);
            return Some((((c >> 8) & 0xFF) as u8, ((g >> 8) & 0xFF) as u8));
        }
        let pct = |n: &str| self.attr(n).and_then(|p| read_num(&p)).map(|v| ((v.clamp(0, 255) * 100 + 127) / 255) as u8);
        Some((pct("pwm1")?, pct("pwm2").unwrap_or(0)))
    }

    // ---------------------------------------------------------------- power profile
    // acer-wmi's names for the firmware's modes: quiet, balanced, balanced-performance
    // (NitroSense's Performance), performance (Turbo) and low-power (Eco).
    pub fn set_profile(&self, p: Profile) -> Result<(), String> {
        let Some(file) = &self.profile else {
            return self.fw_set_profile(p);
        };
        let has = |c: &str| self.choices.is_empty() || self.choices.iter().any(|x| x == c);
        let name = match p {
            Profile::Quiet if has("quiet") => "quiet",
            Profile::Quiet | Profile::Eco => "low-power",
            Profile::Balanced => "balanced",
            Profile::Performance if has("balanced-performance") => "balanced-performance",
            Profile::Performance | Profile::Turbo => "performance",
        };
        // told first, so the Acer key's watcher never takes this change for a key press
        let mut ours = OURS.lock().unwrap();
        write(file, name)?;
        *ours = Some((file.clone(), name.into()));
        Ok(())
    }

    pub fn profile(&self) -> Option<Profile> {
        let Some(file) = &self.profile else {
            return self.fw_profile();
        };
        profile_named(&read(file)?, &self.choices)
    }

    /// The power modes this laptop takes, gentlest first (empty: none).
    pub fn modes(&self, predator: bool) -> Vec<Profile> {
        if self.profile().is_none() {
            return Vec::new();
        }
        let usual = || vec![Profile::Quiet, Profile::Balanced, Profile::Performance];
        if self.profile.is_none() {
            return self.fw_modes().unwrap_or_else(usual);
        }
        if self.choices.is_empty() {
            return usual();
        }
        believable(&self.choices, self.fw_modes(), predator)
    }

    /// Pulse goes along with a power mode something else chose (the desktop's slider, the key).
    pub fn accept_profile(&self) {
        if let Some((f, now)) = self.profile.as_ref().and_then(|f| Some((f, read(f)?))) {
            accept(f, &now);
        }
    }

    // ---------------------------------------------------------------- keyboard
    /// The firmware answers a read of keyboard zone 1's colour (RGB keyboards do), or the
    /// gkbbl module's device for the zones is there.
    pub fn rgb_zones_answer(&self) -> bool {
        if let Some(f) = &self.fw {
            return f.get(7, 1).is_some_and(|v| v & 0xFF == 0);
        }
        self.kb_static.is_some()
    }

    /// The same for the keyboard's effects. None: nobody to ask.
    pub fn backlight_answer(&self) -> Option<bool> {
        if let Some(f) = &self.fw {
            return f.get(21, 1).map(|v| v & 0xFF == 0);
        }
        self.kb_dynamic.is_some().then_some(true)
    }

    /// Pulse's driver is loaded: the keyboard answers for itself, as on Windows.
    pub fn driver(&self) -> bool {
        self.fw.is_some()
    }

    /// The same 16 bytes Pulse sends on Windows; both drivers pass them to the same firmware call.
    pub(super) fn fw_set_kb_effect(&self, mode: u8, speed: u8, brightness: u8, direction: u8, rgb: [u8; 3]) -> Result<(), String> {
        let mut b = effect_input(mode, speed, brightness, direction, rgb);
        if let Some(f) = &self.fw {
            return f.call(20, &b).map(|_| ());
        }
        let Some(f) = &self.kb_dynamic else { return Err("no keyboard device".into()) };
        b[3] = if mode == 3 { 8 } else { 0 }; // the gkbbl module's own tool sets this for Wave
        (&*f).write_all(&b).map_err(|e| format!("{KB_DYNAMIC}: {e}"))
    }

    pub(super) fn fw_set_zone(&self, zone: usize, rgb: [u8; 3]) -> Result<(), String> {
        if let Some(f) = &self.fw {
            return f.set(6, zone_input(zone, rgb)).map(|_| ());
        }
        let Some(f) = &self.kb_static else { return Err("no keyboard device".into()) };
        let b = [1u8 << zone.min(3), rgb[0], rgb[1], rgb[2]];
        (&*f).write_all(&b).map_err(|e| format!("{KB_STATIC}: {e}"))
    }
}

/// The modes the laptop really has. Many kernels offer all five on every Nitro and Predator
/// (all before 6.14, and the newest again), also Eco and Turbo where the firmware has neither.
/// So the firmware's own list decides, `fw`, which takes Pulse's driver to read. Without it, a
/// Nitro offered all five is taken to have the usual three.
fn believable(choices: &[String], fw: Option<Vec<Profile>>, predator: bool) -> Vec<Profile> {
    let offered: Vec<Profile> = [Profile::Eco, Profile::Quiet, Profile::Balanced, Profile::Performance, Profile::Turbo]
        .into_iter()
        .filter(|p| choices.iter().any(|c| profile_named(c, choices) == Some(*p)))
        .collect();
    let extra = |p: &Profile| matches!(p, Profile::Eco | Profile::Turbo);
    let real: Vec<Profile> = match fw {
        Some(fw) => offered.iter().copied().filter(|p| fw.contains(p)).collect(),
        None if offered.len() == 5 && !predator => offered.iter().copied().filter(|p| !extra(p)).collect(),
        None => offered.clone(),
    };
    if real.is_empty() { offered } else { real }
}

/// acer-wmi calls the firmware's Performance "balanced-performance" and its Turbo
/// "performance", its Eco "low-power". With only one of a pair there, it is the plain mode.
fn profile_named(n: &str, choices: &[String]) -> Option<Profile> {
    let has = |c: &str| choices.iter().any(|x| x == c);
    match n {
        "low-power" if has("quiet") => Some(Profile::Eco),
        "quiet" | "low-power" | "cool" => Some(Profile::Quiet),
        "balanced" => Some(Profile::Balanced),
        "performance" if has("balanced-performance") => Some(Profile::Turbo),
        "balanced-performance" | "performance" => Some(Profile::Performance),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The driver's struct and command number, and the same inputs hw/win.rs sends.
    #[test]
    fn firmware_calls() {
        assert_eq!(std::mem::size_of::<Call>(), 92);
        assert_eq!(PULSE_CALL, 0xC05C_5001);
        assert_eq!(zone_input(2, [0x11, 0x22, 0x33]), 0x3322_1104);
        assert_eq!(effect_input(3, 5, 200, 2, [1, 2, 3]), [3, 5, 100, 0, 2, 1, 2, 3, 0, 1, 0, 0, 0, 0, 0, 0]);
        for m in [FanMode::Auto, FanMode::Max, FanMode::Custom] {
            assert_eq!(fan_mode_from(fan_mode_input(m) >> 8), Some(m));
        }
    }

    #[test]
    fn kernel_mode_names() {
        let all: Vec<String> = ["low-power", "quiet", "balanced", "balanced-performance", "performance"].map(String::from).into();
        let three: Vec<String> = ["quiet", "balanced", "performance"].map(String::from).into();
        let names = |c: &[String]| c.iter().filter_map(|n| profile_named(n, c)).collect::<Vec<_>>();
        assert_eq!(names(&all), [Profile::Eco, Profile::Quiet, Profile::Balanced, Profile::Performance, Profile::Turbo]);
        assert_eq!(names(&three), [Profile::Quiet, Profile::Balanced, Profile::Performance]);
    }

    /// AN515-58: the kernel offers all five, the firmware has three.
    #[test]
    fn no_eco_or_turbo_where_the_laptop_has_none() {
        let v = |c: &[&str]| c.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let all = v(&["low-power", "quiet", "balanced", "balanced-performance", "performance"]);
        let three = vec![Profile::Quiet, Profile::Balanced, Profile::Performance];
        assert_eq!(believable(&all, Some(three.clone()), false), three);
        // before the driver answers
        assert_eq!(believable(&all, None, false), three);
        assert_eq!(believable(&all, None, true).len(), 5);
        // a kernel that asked the firmware is believed; so is a firmware that has Turbo
        let four = v(&["quiet", "balanced", "balanced-performance", "performance"]);
        assert_eq!(believable(&four, None, false).last(), Some(&Profile::Turbo));
        let fw = vec![Profile::Quiet, Profile::Balanced, Profile::Performance, Profile::Turbo];
        assert_eq!(believable(&all, Some(fw.clone()), false), fw);
        // nothing in common: the kernel's word
        assert_eq!(believable(&v(&["balanced"]), Some(vec![Profile::Eco]), false), [Profile::Balanced]);
        assert_eq!(Profile::Turbo.nearest(&three), Profile::Performance);
        assert_eq!(Profile::Eco.nearest(&three), Profile::Quiet);
        assert_eq!(Profile::Turbo.nearest(&fw), Profile::Turbo);
    }

    #[test]
    fn acer_key_is_a_change_pulse_did_not_make() {
        let f = std::env::temp_dir().join(format!("pulse-profile-{}", std::process::id()));
        std::fs::write(&f, "balanced\n").unwrap();
        accept(&f, "balanced");
        assert!(!mode_key_pressed(true));
        std::fs::write(&f, "quiet\n").unwrap();
        assert!(mode_key_pressed(true));
        assert_eq!(read(&f).as_deref(), Some("balanced"));
        let _ = std::fs::remove_file(&f);
    }
}
