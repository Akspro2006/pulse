//! Windows: the battery driver's own figures, process times, and the graphics counters Task
//! Manager reads.

use super::{Cell, SYSTEM};
use std::collections::HashMap;
use std::ffi::c_void;
use std::time::Instant;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Performance::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Threading::*;
use windows::core::{PCWSTR, PWSTR, w};

fn ask<I, O>(h: HANDLE, code: u32, i: &I, o: &mut O) -> bool {
    let mut n = 0u32;
    unsafe {
        DeviceIoControl(h, code, Some(i as *const I as *const c_void), size_of::<I>() as u32, Some(o as *mut O as *mut c_void), size_of::<O>() as u32, Some(&mut n), None).is_ok()
    }
}

/// The first real battery; laptops with two are read as one.
pub fn cell() -> Option<Cell> {
    const RELATIVE: u32 = 0x4000_0000; // BATTERY_CAPACITY_RELATIVE: in %, not mWh
    const SYSTEM_BATTERY: u32 = 0x8000_0000;
    const UNKNOWN: u32 = 0xFFFF_FFFF;
    let mut sum: Option<Cell> = None;
    for path in devices() {
        let Ok(h) = (unsafe { CreateFileW(PCWSTR(path.as_ptr()), FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None) }) else { continue };
        if let Some(c) = one(h, RELATIVE, SYSTEM_BATTERY, UNKNOWN) {
            sum = Some(match sum {
                None => c,
                Some(s) => Cell {
                    design: s.design + c.design,
                    full: s.full + c.full,
                    left: s.left + c.left,
                    cycles: s.cycles.max(c.cycles),
                    watts: s.watts.zip(c.watts).map(|(a, b)| a + b).or(s.watts).or(c.watts),
                },
            });
        }
        unsafe {
            let _ = CloseHandle(h);
        }
    }
    sum
}

fn one(h: HANDLE, relative: u32, system: u32, unknown: u32) -> Option<Cell> {
    let mut tag = 0u32;
    if !ask(h, IOCTL_BATTERY_QUERY_TAG, &0u32, &mut tag) || tag == 0 {
        return None;
    }
    let q = BATTERY_QUERY_INFORMATION { BatteryTag: tag, InformationLevel: BatteryInformation, AtRate: 0 };
    let mut i = BATTERY_INFORMATION::default();
    if !ask(h, IOCTL_BATTERY_QUERY_INFORMATION, &q, &mut i) || i.Capabilities & system == 0 || i.Capabilities & relative != 0 {
        return None;
    }
    let mut s = BATTERY_STATUS::default();
    let there = ask(h, IOCTL_BATTERY_QUERY_STATUS, &BATTERY_WAIT_STATUS { BatteryTag: tag, ..Default::default() }, &mut s);
    let known = |v: u32| if v == unknown { 0 } else { v };
    Some(Cell {
        design: known(i.DesignedCapacity),
        full: known(i.FullChargedCapacity),
        left: if there { known(s.Capacity) } else { 0 },
        // many batteries say 0 when they don't count
        cycles: Some(i.CycleCount).filter(|c| (1..20_000).contains(c)),
        // BATTERY_UNKNOWN_RATE is the lowest number there is
        watts: Some(s.Rate).filter(|r| there && *r != i32::MIN && *r != 0).map(|r| (r as i64).abs() as f32 / 1000.0),
    })
}

/// Paths of the battery devices, each ending in a zero.
fn devices() -> Vec<Vec<u16>> {
    let mut len = 0u32;
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut len, &GUID_DEVICE_BATTERY, None, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS || len < 2 {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&GUID_DEVICE_BATTERY, None, &mut buf, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return Vec::new();
        }
        buf.split(|c| *c == 0).filter(|p| !p.is_empty()).map(|p| p.iter().copied().chain([0]).collect()).collect()
    }
}

/// Windows' own programs, shown as one line.
fn windows_own(exe: &str) -> bool {
    crate::sys::is_shell_exe(exe) && !exe.starts_with("pulse")
        || matches!(
            exe,
            "system" | "registry" | "memory compression" | "secure system" | "svchost.exe" | "dwm.exe" | "csrss.exe" | "lsass.exe" | "services.exe" | "smss.exe" | "wininit.exe" | "winlogon.exe"
                | "fontdrvhost.exe" | "sihost.exe" | "ctfmon.exe" | "taskhostw.exe" | "runtimebroker.exe" | "backgroundtaskhost.exe" | "conhost.exe" | "dllhost.exe" | "audiodg.exe"
                | "wmiprvse.exe" | "searchindexer.exe" | "searchprotocolhost.exe" | "searchfilterhost.exe" | "msmpeng.exe" | "nissrv.exe" | "mpdefendercoreservice.exe" | "securityhealthservice.exe"
                | "trustedinstaller.exe" | "tiworker.exe" | "wudfhost.exe" | "spoolsv.exe" | "smartscreen.exe" | "dashost.exe" | "unsecapp.exe" | "lsaiso.exe" | "ngciso.exe" | "vmmem"
        )
}

struct Proc {
    exe: String,
    /// 100 ns of processor time, and when it started: numbers of ended processes are used again
    time: u64,
    born: u64,
}

pub struct Work {
    seen: HashMap<u32, Proc>,
    paths: HashMap<String, String>,
    at: Instant,
    cores: f32,
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    buf: Vec<u64>,
}

impl Work {
    pub fn new() -> Self {
        let (mut query, mut engines) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
        unsafe {
            PdhOpenQueryW(None, 0, &mut query);
            PdhAddEnglishCounterW(query, w!("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut engines);
        }
        let cores = std::thread::available_parallelism().map_or(8, |n| n.get()) as f32;
        Work { seen: HashMap::new(), paths: HashMap::new(), at: Instant::now(), cores, query, engines, buf: Vec::new() }
    }

    pub fn path(&self, exe: &str) -> Option<String> {
        self.paths.get(exe).cloned()
    }

    /// Every program's use since the last time: its share of the processor plus that of the
    /// graphics chips, each 0 to 1.
    pub fn sample(&mut self) -> Vec<(String, f32)> {
        let secs = self.at.elapsed().as_secs_f32().max(0.1);
        self.at = Instant::now();
        let gpu = self.gpu();
        let mut now = HashMap::new();
        let mut sum: HashMap<String, f32> = HashMap::new();
        for (pid, exe) in processes() {
            let Some((time, born)) = self.times(pid, &exe) else { continue };
            let before = self.seen.get(&pid).filter(|p| p.born == born).map(|p| p.time);
            let cpu = before.map_or(0.0, |b| time.saturating_sub(b) as f32 / 1e7 / secs / self.cores);
            let used = cpu.min(1.0) + gpu.get(&pid).copied().unwrap_or(0.0);
            let key = if windows_own(&exe) { SYSTEM.to_string() } else { exe.clone() };
            *sum.entry(key).or_default() += used;
            now.insert(pid, Proc { exe, time, born });
        }
        self.seen = now;
        sum.into_iter().map(|(n, v)| (n, v.min(2.0))).collect()
    }

    fn times(&mut self, pid: u32, exe: &str) -> Option<(u64, u64)> {
        let num = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut t = [FILETIME::default(); 4];
            let [a, b, c, d] = &mut t;
            let ok = GetProcessTimes(h, a, b, c, d).is_ok();
            // the path, once per program: for its name and icon
            if ok && !self.seen.get(&pid).is_some_and(|p| p.exe == exe) && !windows_own(exe) && !self.paths.contains_key(exe) {
                let mut buf = [0u16; 1024];
                let mut n = buf.len() as u32;
                if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok() {
                    self.paths.insert(exe.to_string(), String::from_utf16_lossy(&buf[..n as usize]));
                }
            }
            let _ = CloseHandle(h);
            ok.then(|| (num(t[2]) + num(t[3]), num(t[0])))
        }
    }

    /// Each process's use of the graphics chips: its busiest engine on each.
    fn gpu(&mut self) -> HashMap<u32, f32> {
        let mut out: HashMap<(u32, String), f32> = HashMap::new();
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return HashMap::new();
            }
            let (mut size, mut count) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(self.engines, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if size == 0 {
                return HashMap::new();
            }
            self.buf.resize(size as usize / 8 + 8, 0);
            let items = self.buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(self.engines, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 {
                return HashMap::new();
            }
            for i in 0..count as usize {
                let it = &*items.add(i);
                let v = it.FmtValue.Anonymous.doubleValue as f32 / 100.0;
                if v < 0.001 {
                    continue;
                }
                // pid_1234_luid_0x00000000_0x0000d1b2_phys_0_eng_3_engtype_3d
                let name = it.szName.to_string().unwrap_or_default();
                let Some((pid, rest)) = name.strip_prefix("pid_").and_then(|n| n.split_once('_')) else { continue };
                let (Ok(pid), chip) = (pid.parse(), rest.split("_eng_").next().unwrap_or("")) else { continue };
                let e = out.entry((pid, chip.to_string())).or_default();
                *e = e.max(v.min(1.0));
            }
        }
        let mut sum: HashMap<u32, f32> = HashMap::new();
        for ((pid, _), v) in out {
            *sum.entry(pid).or_default() += v;
        }
        sum
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

/// Every process's number and lower-case file name.
fn processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            if e.th32ProcessID != 0 {
                let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                out.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase()));
            }
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}
