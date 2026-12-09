//! CPU / GPU load and clocks, RAM and battery.
//! Uses Windows performance counters (the same ones Task Manager uses). The NVIDIA
//! driver (NVML) is only asked for the GPU clock while the GPU is already busy,
//! so polling never wakes a sleeping RTX GPU (NitroSense shows "--" then too).

use std::collections::HashMap;
use std::ffi::c_void;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Performance::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::core::{PCSTR, w};

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub cpu_load: f32,
    pub cpu_mhz: f32,
    pub gpu_load: f32,
    pub gpu_mhz: Option<f32>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Power {
    pub on_ac: bool,
    pub battery_pct: i32, // -1 = no battery
    pub charging: bool,
}

pub fn power() -> Power {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe {
        let _ = GetSystemPowerStatus(&mut s);
    }
    Power {
        on_ac: s.ACLineStatus == 1,
        battery_pct: if s.BatteryLifePercent == 255 { -1 } else { s.BatteryLifePercent as i32 },
        charging: s.BatteryFlag & 8 != 0,
    }
}

type NvInit = unsafe extern "C" fn() -> i32;
type NvHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type NvClock = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
type NvUtil = unsafe extern "C" fn(*mut c_void, *mut [u32; 2]) -> i32;

struct Nvml {
    dev: *mut c_void,
    clock: NvClock,
    util: NvUtil,
}

pub struct Monitor {
    query: PDH_HQUERY,
    cpu_util: PDH_HCOUNTER,
    cpu_perf: PDH_HCOUNTER,
    cpu_freq: PDH_HCOUNTER,
    gpu_engine: PDH_HCOUNTER,
    nv_luid: Option<String>,
    nvml: Option<Nvml>,
    nvml_tried: bool,
    buf: Vec<u8>,
}

unsafe impl Send for Monitor {}

impl Monitor {
    pub fn new() -> Self {
        unsafe {
            let mut q = PDH_HQUERY::default();
            PdhOpenQueryW(None, 0, &mut q);
            let add = |path: windows::core::PCWSTR| {
                let mut c = PDH_HCOUNTER::default();
                PdhAddEnglishCounterW(q, path, 0, &mut c);
                c
            };
            let m = Monitor {
                query: q,
                cpu_util: add(w!("\\Processor Information(_Total)\\% Processor Utility")),
                cpu_perf: add(w!("\\Processor Information(_Total)\\% Processor Performance")),
                cpu_freq: add(w!("\\Processor Information(_Total)\\Processor Frequency")),
                gpu_engine: add(w!("\\GPU Engine(*)\\Utilization Percentage")),
                nv_luid: nvidia_luid(),
                nvml: None,
                nvml_tried: false,
                buf: Vec::new(),
            };
            PdhCollectQueryData(q);
            m
        }
    }

    fn value(c: PDH_HCOUNTER) -> f64 {
        let mut v = PDH_FMT_COUNTERVALUE::default();
        unsafe {
            if PdhGetFormattedCounterValue(c, PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000), None, &mut v) == 0 {
                return v.Anonymous.doubleValue;
            }
        }
        0.0
    }

    /// Highest engine utilisation of the NVIDIA adapter (Task Manager style).
    fn gpu_util(&mut self) -> f32 {
        let Some(luid) = &self.nv_luid else { return 0.0 };
        unsafe {
            let (mut size, mut count) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(self.gpu_engine, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if size == 0 {
                return 0.0;
            }
            self.buf.resize(size as usize + 64, 0);
            let items = self.buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(self.gpu_engine, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 {
                return 0.0;
            }
            // sum per engine across processes, then take the busiest engine
            let mut per_engine: HashMap<String, f64> = HashMap::new();
            for i in 0..count as usize {
                let it = &*items.add(i);
                let name = it.szName.to_string().unwrap_or_default().to_ascii_lowercase();
                if !name.contains(luid.as_str()) {
                    continue;
                }
                let eng = name.split("_eng_").nth(1).unwrap_or("").to_string();
                *per_engine.entry(eng).or_default() += it.FmtValue.Anonymous.doubleValue;
            }
            per_engine.values().cloned().fold(0.0, f64::max).min(100.0) as f32
        }
    }

    fn nv_clock(&mut self) -> Option<f32> {
        if self.nvml.is_none() && !self.nvml_tried {
            self.nvml_tried = true;
            self.nvml = unsafe { load_nvml() };
        }
        let n = self.nvml.as_ref()?;
        let mut mhz = 0u32;
        unsafe {
            if (n.clock)(n.dev, 0, &mut mhz) == 0 { Some(mhz as f32) } else { None }
        }
    }

    pub fn sample(&mut self) -> Stats {
        unsafe {
            PdhCollectQueryData(self.query);
        }
        let cpu_load = Self::value(self.cpu_util).clamp(0.0, 100.0) as f32;
        let cpu_mhz = (Self::value(self.cpu_freq) * Self::value(self.cpu_perf) / 100.0) as f32;
        let mut gpu_load = self.gpu_util();
        let gpu_mhz = if gpu_load > 0.5 { self.nv_clock() } else { None };
        if gpu_mhz.is_some() {
            if let Some(n) = &self.nvml {
                let mut u = [0u32; 2];
                if unsafe { (n.util)(n.dev, &mut u) } == 0 {
                    gpu_load = gpu_load.max(u[0] as f32);
                }
            }
        }
        let mut ms = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe {
            let _ = GlobalMemoryStatusEx(&mut ms);
        }
        let gb = 1024.0 * 1024.0 * 1024.0;
        Stats {
            cpu_load,
            cpu_mhz,
            gpu_load,
            gpu_mhz,
            ram_used_gb: ((ms.ullTotalPhys - ms.ullAvailPhys) as f64 / gb) as f32,
            ram_total_gb: (ms.ullTotalPhys as f64 / gb) as f32,
        }
    }
}

fn nvidia_luid() -> Option<String> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut i = 0;
        while let Ok(a) = f.EnumAdapters1(i) {
            if let Ok(d) = a.GetDesc1() {
                if d.VendorId == 0x10DE {
                    return Some(format!("luid_0x{:08x}_0x{:08x}", d.AdapterLuid.HighPart as u32, d.AdapterLuid.LowPart));
                }
            }
            i += 1;
        }
    }
    None
}

unsafe fn load_nvml() -> Option<Nvml> {
    unsafe {
        let lib = LoadLibraryW(w!("nvml.dll")).ok()?;
        let get = |n: &[u8]| GetProcAddress(lib, PCSTR(n.as_ptr()));
        let init: NvInit = std::mem::transmute(get(b"nvmlInit_v2\0")?);
        let handle: NvHandle = std::mem::transmute(get(b"nvmlDeviceGetHandleByIndex_v2\0")?);
        let clock: NvClock = std::mem::transmute(get(b"nvmlDeviceGetClockInfo\0")?);
        let util: NvUtil = std::mem::transmute(get(b"nvmlDeviceGetUtilizationRates\0")?);
        if init() != 0 {
            return None;
        }
        let mut dev = std::ptr::null_mut();
        if handle(0, &mut dev) != 0 {
            return None;
        }
        Some(Nvml { dev, clock, util })
    }
}
