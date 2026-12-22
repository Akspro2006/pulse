//! Clock offsets on Linux: Pulse writes what it wants into /var/lib/pulse-acer/gpu-clock (its
//! group may), systemd's pulse-acer-gpu.path sees the file and runs `pulse --gpu-clock` as
//! root, and that holds the numbers inside the limits, sets them and leaves its answer.

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::path::Path;
use std::time::{Duration, Instant};

const ASK: &str = "/var/lib/pulse-acer/gpu-clock";
const ANSWER: &str = "/var/lib/pulse-acer/gpu-clock-answer";
const UNIT: &str = "/etc/systemd/system/pulse-acer-gpu.path";

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

/// NVIDIA's own driver runs the GPU (nouveau has no offsets) and the service is installed.
pub fn present() -> bool {
    Path::new("/proc/driver/nvidia/version").exists() && Path::new(UNIT).exists()
}

/// None when the laptop's own screen is off (lid closed) or can't be found.
pub fn nvidia_drives_screen() -> Option<bool> {
    let screens = std::fs::read_dir("/sys/class/drm").ok()?.flatten().map(|e| e.path());
    let own = screens.filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().contains("-eDP-")) && read(&p.join("status")).as_deref() == Some("connected"));
    let on: Vec<_> = own.filter(|p| read(&p.join("enabled")).as_deref() == Some("enabled")).collect();
    // .../cardN/cardN-eDP-1/device is the card, and its device the chip
    let vendor = read(&on.first()?.join("device/device/vendor"))?;
    Some(vendor == "0x10de")
}

pub fn boot_time() -> u64 {
    std::fs::read_to_string("/proc/stat").ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("btime ")?.trim().parse().ok())).unwrap_or(0)
}

type Dev = *mut c_void;

struct Nvml(*mut c_void, Dev);

impl Drop for Nvml {
    fn drop(&mut self) {
        unsafe {
            if let Ok(f) = self.get::<unsafe extern "C" fn() -> c_int>(c"nvmlShutdown") {
                f();
            }
            libc::dlclose(self.0);
        }
    }
}

impl Nvml {
    fn open() -> Result<Nvml, String> {
        unsafe {
            let lib = libc::dlopen(c"libnvidia-ml.so.1".as_ptr(), libc::RTLD_NOW);
            if lib.is_null() {
                return Err("NVIDIA's libnvidia-ml.so.1 isn't installed".into());
            }
            let mut n = Nvml(lib, std::ptr::null_mut());
            let init = n.get::<unsafe extern "C" fn() -> c_int>(c"nvmlInit_v2")?;
            n.ok(init())?;
            let by_index = n.get::<unsafe extern "C" fn(c_uint, *mut Dev) -> c_int>(c"nvmlDeviceGetHandleByIndex_v2")?;
            let mut d = std::ptr::null_mut();
            n.ok(by_index(0, &mut d))?;
            n.1 = d;
            Ok(n)
        }
    }

    unsafe fn get<F: Copy>(&self, name: &CStr) -> Result<F, String> {
        unsafe {
            let p = libc::dlsym(self.0, name.as_ptr());
            if p.is_null() { Err(format!("this NVIDIA driver has no {}", name.to_string_lossy())) } else { Ok(std::mem::transmute_copy(&p)) }
        }
    }

    fn ok(&self, r: c_int) -> Result<(), String> {
        if r == 0 {
            return Ok(());
        }
        let text = unsafe { self.get::<unsafe extern "C" fn(c_int) -> *const c_char>(c"nvmlErrorString").map(|f| CStr::from_ptr(f(r)).to_string_lossy().into_owned()) };
        Err(format!("NVIDIA driver: {}", text.unwrap_or_else(|_| format!("error {r}"))))
    }

    fn range(&self, name: &CStr) -> Result<(i32, i32), String> {
        let (mut lo, mut hi) = (0, 0);
        unsafe {
            let f = self.get::<unsafe extern "C" fn(Dev, *mut c_int, *mut c_int) -> c_int>(name)?;
            self.ok(f(self.1, &mut lo, &mut hi))?;
        }
        Ok((lo, hi))
    }

    fn set(&self, name: &CStr, mhz: i32) -> Result<(), String> {
        unsafe {
            let f = self.get::<unsafe extern "C" fn(Dev, c_int) -> c_int>(name)?;
            self.ok(f(self.1, mhz))
        }
    }

    fn limits(&self) -> Result<((i32, i32), (i32, i32)), String> {
        let l = (self.range(c"nvmlDeviceGetGpcClkMinMaxVfOffset")?, self.range(c"nvmlDeviceGetMemClkMinMaxVfOffset").unwrap_or((0, 0)));
        if l.0.1 <= 0 && l.1.1 <= 0 { Err("this GPU's clocks are locked".into()) } else { Ok(l) }
    }
}

/// The lowest and highest core and memory offset (MHz) the driver takes.
pub fn limits() -> Result<((i32, i32), (i32, i32)), String> {
    Nvml::open()?.limits()
}

/// "120 400" as two numbers
fn parse(s: &str) -> Option<(i32, i32)> {
    let (c, m) = s.trim().split_once(' ')?;
    Some((c.parse().ok()?, m.parse().ok()?))
}

/// Asks the service and waits for its answer.
pub fn set_offsets(core: i32, mem: i32) -> Result<(i32, i32), String> {
    let _ = std::fs::remove_file(ANSWER);
    let tmp = format!("{ASK}.new");
    std::fs::write(&tmp, format!("{core} {mem}\n")).and_then(|_| std::fs::rename(&tmp, ASK)).map_err(|e| format!("{ASK}: {e}"))?;
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(6) {
        if let Some(a) = std::fs::read_to_string(ANSWER).ok().filter(|a| a.ends_with('\n')) {
            return parse(&a).ok_or_else(|| a.trim().to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = std::fs::remove_file(ASK);
    Err("Pulse's graphics clock service didn't answer (systemctl status pulse-acer-gpu)".into())
}

/// `pulse --gpu-clock`, run as root by systemd. The folder belongs to Pulse's group, so
/// nothing in it is trusted: two small numbers are read, and the answer is a new file.
pub fn helper() -> i32 {
    use std::io::{Read, Write};
    use std::os::unix::fs::OpenOptionsExt;
    let mut text = String::new();
    let asked = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(ASK).and_then(|f| f.take(64).read_to_string(&mut text));
    let _ = std::fs::remove_file(ASK);
    let done = asked.map_err(|e| e.to_string()).and_then(|_| parse(&text).ok_or("not two numbers".into())).and_then(|(core, mem)| {
        let n = Nvml::open()?;
        let l = n.limits()?;
        let (core, mem) = super::clamp(core, mem, l);
        if l.0.1 > 0 {
            n.set(c"nvmlDeviceSetGpcClkVfOffset", core)?;
        }
        if l.1.1 > 0 {
            n.set(c"nvmlDeviceSetMemClkVfOffset", mem)?;
        }
        Ok((core, mem))
    });
    let (line, code) = match done {
        Ok((c, m)) => (format!("{c} {m}\n"), 0),
        Err(e) => (format!("{e}\n"), 1),
    };
    print!("{line}");
    let _ = std::fs::remove_file(ANSWER);
    // create_new never follows a link or opens what is there
    if let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o644).open(ANSWER) {
        let _ = f.write_all(line.as_bytes());
    }
    code
}

#[cfg(test)]
mod tests {
    #[test]
    fn two_numbers_or_nothing() {
        assert_eq!(super::parse("120 400\n"), Some((120, 400)));
        assert_eq!(super::parse("120"), None);
        assert_eq!(super::parse("this GPU's clocks are locked\n"), None);
    }
}
