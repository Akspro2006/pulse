//! Linux: CPU load from /proc/stat, clocks from cpufreq, memory from /proc/meminfo, battery
//! from /sys/class/power_supply. The GPU is only asked while it is already awake (its PCI
//! runtime power state is "active"), so polling never wakes a sleeping discrete GPU:
//! NVIDIA through NVML (libnvidia-ml.so.1, loaded and released per reading), AMD through
//! amdgpu's gpu_busy_percent.

use super::{Power, Stats};
use std::ffi::c_void;
use std::path::{Path, PathBuf};

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

pub fn power() -> Power {
    let mut p = Power { on_ac: true, battery_pct: -1, charging: false };
    let mut saw_mains = false;
    for e in std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten() {
        let d = e.path();
        match read(&d.join("type")).as_deref() {
            Some("Mains") => {
                let online = read(&d.join("online")).as_deref() == Some("1");
                p.on_ac = if saw_mains { p.on_ac || online } else { online };
                saw_mains = true;
            }
            Some("Battery") if p.battery_pct < 0 => {
                if let Some(c) = read(&d.join("capacity")).and_then(|v| v.parse().ok()) {
                    p.battery_pct = c;
                }
                p.charging = read(&d.join("status")).as_deref() == Some("Charging");
            }
            _ => {}
        }
    }
    p
}

type NvInit = unsafe extern "C" fn() -> i32;
type NvShutdown = unsafe extern "C" fn() -> i32;
type NvHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type NvClock = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
type NvUtil = unsafe extern "C" fn(*mut c_void, *mut [u32; 2]) -> i32;

struct Nvml {
    init: NvInit,
    shutdown: NvShutdown,
    handle: NvHandle,
    clock: NvClock,
    util: NvUtil,
}

unsafe fn load_nvml() -> Option<Nvml> {
    unsafe {
        let lib = libc::dlopen(c"libnvidia-ml.so.1".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        if lib.is_null() {
            return None;
        }
        let get = |n: &std::ffi::CStr| {
            let p = libc::dlsym(lib, n.as_ptr());
            (!p.is_null()).then_some(p)
        };
        Some(Nvml {
            init: std::mem::transmute::<*mut c_void, NvInit>(get(c"nvmlInit_v2")?),
            shutdown: std::mem::transmute::<*mut c_void, NvShutdown>(get(c"nvmlShutdown")?),
            handle: std::mem::transmute::<*mut c_void, NvHandle>(get(c"nvmlDeviceGetHandleByIndex_v2")?),
            clock: std::mem::transmute::<*mut c_void, NvClock>(get(c"nvmlDeviceGetClockInfo")?),
            util: std::mem::transmute::<*mut c_void, NvUtil>(get(c"nvmlDeviceGetUtilizationRates")?),
        })
    }
}

enum Gpu {
    Nvidia { pci: PathBuf },
    Amd { dev: PathBuf },
}

/// The discrete GPU: NVIDIA first, then an AMD card with a load counter.
fn find_gpu() -> Option<Gpu> {
    let mut pcis: Vec<PathBuf> = std::fs::read_dir("/sys/bus/pci/devices").into_iter().flatten().flatten().map(|e| e.path()).collect();
    pcis.sort();
    for d in &pcis {
        let display = read(&d.join("class")).is_some_and(|c| c.starts_with("0x03"));
        if display && read(&d.join("vendor")).as_deref() == Some("0x10de") {
            return Some(Gpu::Nvidia { pci: d.clone() });
        }
    }
    let mut cards: Vec<PathBuf> = std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten().map(|e| e.path().join("device")).collect();
    cards.sort();
    cards.into_iter().filter(|d| d.join("gpu_busy_percent").exists()).last().map(|dev| Gpu::Amd { dev })
}

/// The device is powered up (or has no runtime power management at all).
fn awake(dev: &Path) -> bool {
    read(&dev.join("power").join("runtime_status")).is_none_or(|s| s == "active")
}

pub struct Monitor {
    last_cpu: Option<(u64, u64)>,
    gpu: Option<Gpu>,
    nvml: Option<Nvml>,
    nvml_tried: bool,
}

impl Monitor {
    pub fn new() -> Self {
        let mut m = Monitor { last_cpu: None, gpu: find_gpu(), nvml: None, nvml_tried: false };
        m.cpu_load();
        m
    }

    /// (busy, total) jiffies since boot, from the first line of /proc/stat.
    fn cpu_times() -> Option<(u64, u64)> {
        let s = std::fs::read_to_string("/proc/stat").ok()?;
        let v: Vec<u64> = s.lines().next()?.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
        let total: u64 = v.iter().take(8).sum();
        let idle = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
        Some((total - idle, total))
    }

    fn cpu_load(&mut self) -> f32 {
        let Some(now) = Self::cpu_times() else { return 0.0 };
        let load = match self.last_cpu {
            Some((b0, t0)) if now.1 > t0 => (now.0.saturating_sub(b0)) as f32 * 100.0 / (now.1 - t0) as f32,
            _ => 0.0,
        };
        self.last_cpu = Some(now);
        load.clamp(0.0, 100.0)
    }

    /// Average current clock of all cores, MHz.
    fn cpu_mhz() -> f32 {
        let (mut sum, mut n) = (0u64, 0u64);
        for e in std::fs::read_dir("/sys/devices/system/cpu").into_iter().flatten().flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with("cpu") || !name[3..].chars().all(|c| c.is_ascii_digit()) || name.len() == 3 {
                continue;
            }
            if let Some(khz) = read(&e.path().join("cpufreq/scaling_cur_freq")).and_then(|v| v.parse::<u64>().ok()) {
                sum += khz;
                n += 1;
            }
        }
        if n == 0 { 0.0 } else { (sum / n) as f32 / 1000.0 }
    }

    /// GPU load (%) and clock (MHz) while the GPU is awake; (0, None) while it sleeps.
    fn gpu(&mut self) -> (f32, Option<f32>) {
        match &self.gpu {
            Some(Gpu::Nvidia { pci }) => {
                if !awake(pci) {
                    return (0.0, None);
                }
                if self.nvml.is_none() && !self.nvml_tried {
                    self.nvml_tried = true;
                    self.nvml = unsafe { load_nvml() };
                }
                let Some(n) = &self.nvml else { return (0.0, None) };
                // initialised per reading and shut down again, so NVML never holds the GPU awake
                unsafe {
                    if (n.init)() != 0 {
                        return (0.0, None);
                    }
                    let mut dev = std::ptr::null_mut();
                    let mut out = (0.0, None);
                    if (n.handle)(0, &mut dev) == 0 {
                        let mut u = [0u32; 2];
                        if (n.util)(dev, &mut u) == 0 {
                            out.0 = u[0] as f32;
                        }
                        let mut mhz = 0u32;
                        if (n.clock)(dev, 0, &mut mhz) == 0 {
                            out.1 = Some(mhz as f32);
                        }
                    }
                    (n.shutdown)();
                    out
                }
            }
            Some(Gpu::Amd { dev }) => {
                if !awake(dev) {
                    return (0.0, None);
                }
                let load = read(&dev.join("gpu_busy_percent")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                // the active line of pp_dpm_sclk looks like "1: 1800Mhz *"
                let mhz = read(&dev.join("pp_dpm_sclk")).and_then(|s| {
                    s.lines().find(|l| l.ends_with('*')).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.trim_end_matches("Mhz").parse::<f32>().ok())
                });
                (load, if load > 0.5 { mhz } else { None })
            }
            None => (0.0, None),
        }
    }

    pub fn sample(&mut self) -> Stats {
        let cpu_load = self.cpu_load();
        let (gpu_load, gpu_mhz) = self.gpu();
        let mem = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let kb = |key: &str| mem.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let (total, avail) = (kb("MemTotal:"), kb("MemAvailable:"));
        let gb = 1024.0 * 1024.0;
        Stats {
            cpu_load,
            cpu_mhz: Self::cpu_mhz(),
            gpu_load,
            gpu_mhz,
            ram_used_gb: (total.saturating_sub(avail) as f64 / gb) as f32,
            ram_total_gb: (total as f64 / gb) as f32,
        }
    }
}
