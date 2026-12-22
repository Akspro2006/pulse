//! Windows: CPU / GPU load and clocks, RAM and battery.
//! The processor's come from Windows' performance counters, the graphics card's from Windows'
//! graphics kernel, both as in Task Manager. Neither wakes a sleeping RTX GPU, whose clock then
//! stays empty (NitroSense shows "--" then too). The performance counters for the graphics card
//! say the same, but for every program and engine by itself: ten times the work and memory.

use super::{Power, Stats};
use std::ffi::c_void;
use std::time::Instant;
use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Performance::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::core::{PCSTR, w};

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

struct Nvml {
    dev: *mut c_void,
    clock: NvClock,
}

/// The NVIDIA card, as Windows' graphics kernel sees it.
struct Card {
    luid: LUID,
    engines: Vec<Engine>,
    /// the engine whose turn it is
    turn: usize,
}

#[derive(Clone, Copy, Default)]
struct Engine {
    /// how long it has run, in 100 ns, and when that was read
    ran: Option<(i64, Instant)>,
    share: f32,
}

impl Card {
    fn find() -> Option<Card> {
        let luid = nvidia_luid()?;
        let mut q = D3DKMT_QUERYSTATISTICS { Type: D3DKMT_QUERYSTATISTICS_ADAPTER, AdapterLuid: luid, ..Default::default() };
        let engines = unsafe {
            if D3DKMTQueryStatistics(&raw mut q).is_err() {
                return None;
            }
            q.QueryResult.AdapterInformation.NodeCount
        };
        let mut c = Card { luid, engines: vec![Engine::default(); engines.min(64) as usize], turn: 0 };
        for i in 0..c.engines.len() {
            c.read(i);
        }
        Some(c)
    }

    /// Brings one engine's share up to date: the average since it was last read. Gives its clock in Hz.
    fn read(&mut self, i: usize) -> u64 {
        let mut q = D3DKMT_QUERYSTATISTICS { Type: D3DKMT_QUERYSTATISTICS_NODE, AdapterLuid: self.luid, ..Default::default() };
        q.Anonymous.QueryNode.NodeId = i as u32;
        let n = unsafe {
            if D3DKMTQueryStatistics(&raw mut q).is_err() {
                return 0;
            }
            q.QueryResult.NodeInformation
        };
        let (e, now) = (&mut self.engines[i], Instant::now());
        let ran = n.GlobalInformation.RunningTime;
        if let Some((before, at)) = e.ran {
            let past = (now - at).as_nanos() as f32 / 100.0;
            e.share = ((ran - before).max(0) as f32 / past.max(1.0) * 100.0).min(100.0);
        }
        e.ran = Some((ran, now));
        n.NodePerfData.Frequency
    }

    /// The busiest engine in percent, and the card's clock in MHz (0: not told).
    fn sample(&mut self) -> (f32, f32) {
        let n = self.engines.len();
        if n == 0 {
            return (0.0, 0.0);
        }
        // each question costs half a millisecond, as the driver looks up the clock every time.
        // So: the one that draws, those at work, and two of the idle ones in turn.
        let mut ask: Vec<usize> = (0..n).filter(|i| *i == 0 || self.engines[*i].share > 5.0).collect();
        for _ in 0..2 {
            self.turn = (self.turn + 1) % n;
            if !ask.contains(&self.turn) {
                ask.push(self.turn);
            }
        }
        let hz = ask.into_iter().map(|i| self.read(i)).max().unwrap_or(0);
        (self.engines.iter().map(|e| e.share).fold(0.0, f32::max), hz as f32 / 1e6)
    }
}

pub struct Monitor {
    query: PDH_HQUERY,
    cpu_util: PDH_HCOUNTER,
    cpu_perf: PDH_HCOUNTER,
    cpu_freq: PDH_HCOUNTER,
    card: Option<Card>,
    nvml: Option<Nvml>,
    nvml_tried: bool,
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
                card: Card::find(),
                nvml: None,
                nvml_tried: false,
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

    /// The clock from the NVIDIA driver itself, where Windows doesn't know it: 20 MB more.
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
        let (gpu_load, mhz) = self.card.as_mut().map_or((0.0, 0.0), Card::sample);
        let gpu_mhz = if gpu_load <= 0.5 { None } else if mhz > 0.0 { Some(mhz) } else { self.nv_clock() };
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

fn nvidia_luid() -> Option<LUID> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut i = 0;
        while let Ok(a) = f.EnumAdapters1(i) {
            if let Ok(d) = a.GetDesc1() {
                if d.VendorId == 0x10DE {
                    return Some(d.AdapterLuid);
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
        if init() != 0 {
            return None;
        }
        let mut dev = std::ptr::null_mut();
        if handle(0, &mut dev) != 0 {
            return None;
        }
        Some(Nvml { dev, clock })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keeps the NVIDIA card about half busy for some seconds.
    fn work(secs: u64) -> windows::core::Result<()> {
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
        use windows::Win32::Graphics::Direct3D11::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        unsafe {
            let f: IDXGIFactory1 = CreateDXGIFactory1()?;
            let card = (0..).map_while(|i| f.EnumAdapters1(i).ok()).find(|a| a.GetDesc1().is_ok_and(|d| d.VendorId == 0x10DE)).ok_or(windows::core::Error::empty())?;
            let (mut dev, mut ctx) = (None, None);
            D3D11CreateDevice(&card, D3D_DRIVER_TYPE_UNKNOWN, Default::default(), D3D11_CREATE_DEVICE_FLAG(0), None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
            let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
            let desc = D3D11_TEXTURE2D_DESC {
                Width: 4096,
                Height: 4096,
                MipLevels: 0,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            };
            let (mut tex, mut view) = (None, None);
            dev.CreateTexture2D(&desc, None, Some(&mut tex))?;
            dev.CreateShaderResourceView(&tex.unwrap(), None, Some(&mut view))?;
            let (view, t) = (view.unwrap(), Instant::now());
            while t.elapsed().as_secs() < secs {
                for _ in 0..6 {
                    ctx.GenerateMips(&view);
                }
                ctx.Flush();
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
        }
        Ok(())
    }

    /// Prints the loads and clocks, with the NVIDIA driver's own clock beside it.
    #[test]
    #[ignore]
    fn loads() {
        let mut m = Monitor::new();
        let busy = std::thread::spawn(|| work(4).is_ok());
        for _ in 0..8 {
            std::thread::sleep(std::time::Duration::from_millis(700));
            let s = m.sample();
            let raw = m.card.as_mut().map(|c| c.sample().1);
            println!("{s:?}, card says {raw:?}, driver {:?}", m.nv_clock());
            let t = Instant::now();
            unsafe { PdhCollectQueryData(m.query) };
            let pdh = t.elapsed();
            let t = Instant::now();
            m.card.as_mut().map(Card::sample);
            println!("processor {pdh:?}, card {:?} ({:?} engines)", t.elapsed(), m.card.as_ref().map(|c| c.engines.len()));
        }
        println!("worked: {:?}", busy.join());
    }
}
