//! Direct access to the Acer gaming WMI interface (root\WMI AcerGamingFunction).
//!
//! Instead of going through the WMI COM service (which costs a round trip into
//! WmiPrvSE.exe per call), this talks to the kernel WMI layer directly with the
//! `WmiOpenBlock` / `WmiExecuteMethodW` data-block API from advapi32. That is the
//! same path the WMI provider uses internally, so the BIOS sees identical calls,
//! but each call is a single cheap ioctl.

use super::{FanMode, Profile, Sensors};
use std::cell::RefCell;
use std::ffi::c_void;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::*;
use windows::core::{GUID, PCSTR, PCWSTR, w};

const ACER_GAMING_GUID: GUID = GUID::from_u128(0x7A4DDFE7_5B5D_40B4_8595_4408E0CC7F56);
/// APGeAction (Linux: WMID_GUID3), the "device function" interface. Method 1 = SetFunction.
const APGE_ACTION_GUID: GUID = GUID::from_u128(0x61EF69EA_865C_4BC3_A502_A0DEBA0CB531);
/// SetFunction input: function 1, communication and other devices left as they are (0xFFFF),
/// app status "Launch Manager active" with its mask bit. Until some app sends this after a
/// boot or wake, the firmware keeps the NitroSense / PredatorSense key to itself and never
/// reports it. Acer's own service sends it; with that service switched off, Pulse must.
/// Same value the Linux acer-wmi driver sends on every Nitro and Predator.
const LAUNCH_MANAGER_ACTIVE: u64 = 0x0001_01FF_FFFF_FF01;
const WMIGUID_QUERY: u32 = 0x0001;
const WMIGUID_EXECUTE: u32 = 0x0010;

// Method ids (WmiMethodId qualifiers of AcerGamingFunction)
const M_GET_SYS_INFO: u32 = 5;
const M_SET_RGB_KB: u32 = 6;
const M_GET_RGB_KB: u32 = 7;
const M_SET_FAN_BEHAVIOR: u32 = 14;
const M_GET_FAN_BEHAVIOR: u32 = 15;
const M_SET_FAN_SPEED: u32 = 16;
const M_GET_FAN_SPEED: u32 = 17;
const M_SET_KB_BACKLIGHT: u32 = 20;
const M_GET_KB_BACKLIGHT: u32 = 21;

type FnOpen = unsafe extern "system" fn(*const GUID, u32, *mut HANDLE) -> u32;
type FnClose = unsafe extern "system" fn(HANDLE) -> u32;
type FnExec = unsafe extern "system" fn(HANDLE, PCWSTR, u32, u32, *const c_void, *mut u32, *mut c_void) -> u32;

pub struct Acer {
    handle: HANDLE,
    instance: Vec<u16>,
    /// APGeAction block and the ACPI device that answers for it, once known
    apge: Option<(HANDLE, RefCell<Vec<u16>>)>,
    exec_fn: FnExec,
    close_fn: FnClose,
}

// The block handle is a plain kernel handle; we only ever use it from one thread at a time.
unsafe impl Send for Acer {}

impl Drop for Acer {
    fn drop(&mut self) {
        unsafe { (self.close_fn)(self.handle) };
        if let Some((h, _)) = &self.apge {
            unsafe { (self.close_fn)(*h) };
        }
    }
}

impl Acer {
    pub fn open() -> Result<Self, String> {
        unsafe {
            let lib = LoadLibraryW(w!("advapi32.dll")).map_err(|e| e.to_string())?;
            let get = |n: &[u8]| GetProcAddress(lib, PCSTR(n.as_ptr())).ok_or_else(|| "WMI API missing".to_string());
            let open_fn: FnOpen = std::mem::transmute(get(b"WmiOpenBlock\0")?);
            let close_fn: FnClose = std::mem::transmute(get(b"WmiCloseBlock\0")?);
            let exec_fn: FnExec = std::mem::transmute(get(b"WmiExecuteMethodW\0")?);

            let mut handle = HANDLE::default();
            let rc = open_fn(&ACER_GAMING_GUID, WMIGUID_QUERY | WMIGUID_EXECUTE, &mut handle);
            if rc != 0 {
                return Err(if rc == 5 {
                    "Access denied: Pulse must run as administrator".into()
                } else {
                    format!("Acer gaming interface not found (error {rc})")
                });
            }
            let mut apge = None;
            let mut ah = HANDLE::default();
            if open_fn(&APGE_ACTION_GUID, WMIGUID_EXECUTE, &mut ah) == 0 {
                apge = Some((ah, RefCell::default()));
            }
            let mut me = Acer { handle, instance: Vec::new(), apge, exec_fn, close_fn };
            // Find the ACPI WMI instance that owns the gaming GUID: try every PNP0C14 device.
            for cand in pnp0c14_instances() {
                me.instance = cand.encode_utf16().chain(Some(0)).collect();
                if me.call(M_GET_SYS_INFO, 0x0101).is_ok() {
                    return Ok(me);
                }
            }
            Err("Acer gaming interface: no responding ACPI instance".into())
        }
    }

    pub(super) fn exec(&self, method: u32, input: &[u8]) -> Result<[u8; 64], String> {
        let mut out = [0u8; 64];
        let mut out_len = out.len() as u32;
        let rc = unsafe {
            (self.exec_fn)(
                self.handle,
                PCWSTR(self.instance.as_ptr()),
                method,
                input.len() as u32,
                input.as_ptr() as *const c_void,
                &mut out_len,
                out.as_mut_ptr() as *mut c_void,
            )
        };
        if rc != 0 { Err(format!("WMI method {method} failed ({rc})")) } else { Ok(out) }
    }

    /// The device function interface: method 1 sets, 2 gets.
    pub(super) fn apge(&self, method: u32, input: &[u8]) -> Result<[u8; 64], String> {
        let Some((h, inst)) = &self.apge else { return Err("APGeAction interface not found".into()) };
        let try_on = |inst: &[u16]| {
            let mut out = [0u8; 64];
            let mut len = out.len() as u32;
            let rc = unsafe { (self.exec_fn)(*h, PCWSTR(inst.as_ptr()), method, input.len() as u32, input.as_ptr() as *const c_void, &mut len, out.as_mut_ptr() as *mut c_void) };
            (rc == 0).then_some(out)
        };
        let mut inst = inst.borrow_mut();
        if !inst.is_empty() {
            return try_on(&inst).ok_or_else(|| format!("device function {method} failed"));
        }
        // find the ACPI device that owns the interface (usually the same APGE device)
        for cand in pnp0c14_instances() {
            let w: Vec<u16> = cand.encode_utf16().chain(Some(0)).collect();
            if let Some(o) = try_on(&w) {
                *inst = w;
                return Ok(o);
            }
        }
        Err("no ACPI device answers for the device functions".into())
    }

    /// Tells the firmware an Acer key app is running, so it reports the NitroSense /
    /// PredatorSense key (event 7, key 5 or 4) instead of swallowing it. Needed after every
    /// start and wake. Returns the firmware's error byte (0 = fine).
    pub fn enable_hotkeys(&mut self) -> Result<u8, String> {
        self.apge(1, &LAUNCH_MANAGER_ACTIVE.to_le_bytes()).map(|o| o[0])
    }

    fn call(&self, method: u32, input: u64) -> Result<u64, String> {
        let out = self.exec(method, &input.to_le_bytes())?;
        Ok(u64::from_le_bytes(out[..8].try_into().unwrap()))
    }

    fn call32(&self, method: u32, input: u32) -> Result<u64, String> {
        let out = self.exec(method, &input.to_le_bytes())?;
        Ok(u64::from_le_bytes(out[..8].try_into().unwrap()))
    }

    // ---------------------------------------------------------------- sensors
    fn sensor(&self, id: u32) -> Option<u32> {
        let v = self.call32(M_GET_SYS_INFO, 0x01 | (id << 8)).ok()?;
        if v & 0xFF != 0 { None } else { Some(((v >> 8) & 0xFFFF) as u32) }
    }

    pub fn sensors(&self) -> Sensors {
        Sensors {
            cpu_temp: self.sensor(0x01).unwrap_or(0) as f32,
            cpu_rpm: self.sensor(0x02).unwrap_or(0),
            sys_temp: self.sensor(0x03).unwrap_or(0) as f32,
            gpu_rpm: self.sensor(0x06).unwrap_or(0),
            gpu_temp: self.sensor(0x0A).unwrap_or(0) as f32,
        }
    }

    // ---------------------------------------------------------------- fans
    pub fn set_fan_mode(&self, m: FanMode) -> Result<(), String> {
        let v = match m {
            FanMode::Auto => 0x410009,
            FanMode::Max => 0x820009,
            FanMode::Custom => 0xC30009,
        };
        self.call(M_SET_FAN_BEHAVIOR, v).map(|_| ())
    }

    pub fn fan_mode(&self) -> Option<FanMode> {
        let v = self.call32(M_GET_FAN_BEHAVIOR, 9).ok()?;
        match (v >> 8) & 0xFF {
            0x41 => Some(FanMode::Auto),
            0x82 => Some(FanMode::Max),
            0xC3 => Some(FanMode::Custom),
            _ => None,
        }
    }

    /// pct 0..=100 for CPU (index 1) and GPU (index 4) fans; only effective in Custom mode.
    pub fn set_fan_speeds(&self, cpu: u8, gpu: u8) -> Result<(), String> {
        self.call(M_SET_FAN_SPEED, 0x01 | ((cpu.min(100) as u64) << 8))?;
        self.call(M_SET_FAN_SPEED, 0x04 | ((gpu.min(100) as u64) << 8))?;
        Ok(())
    }

    pub fn fan_speeds(&self) -> Option<(u8, u8)> {
        let c = self.call32(M_GET_FAN_SPEED, 1).ok()?;
        let g = self.call32(M_GET_FAN_SPEED, 4).ok()?;
        Some((((c >> 8) & 0xFF) as u8, ((g >> 8) & 0xFF) as u8))
    }

    // ---------------------------------------------------------------- power profile
    pub fn set_profile(&self, p: Profile) -> Result<(), String> {
        self.fw_set_profile(p)
    }

    pub fn profile(&self) -> Option<Profile> {
        self.fw_profile()
    }

    /// The power modes this laptop takes, gentlest first (empty: none).
    pub fn modes(&self, _predator: bool) -> Vec<Profile> {
        if self.profile().is_none() {
            return Vec::new();
        }
        self.fw_modes().unwrap_or_else(|| vec![Profile::Quiet, Profile::Balanced, Profile::Performance])
    }

    /// Bit n set = sensor n+1 is there (1 CPU temp, 2 CPU fan, 3 system temp, 6 GPU fan, 10 GPU temp).
    pub fn supported_sensors(&self) -> Option<u16> {
        let v = self.call32(M_GET_SYS_INFO, 0x0000).ok()?;
        (v & 0xFF == 0).then(|| ((v >> 24) & 0xFFFF) as u16)
    }

    /// The firmware answers a read of keyboard zone 1's colour (RGB keyboards do).
    pub fn rgb_zones_answer(&self) -> bool {
        self.call32(M_GET_RGB_KB, 1).is_ok_and(|v| v & 0xFF == 0)
    }

    /// Whether the firmware knows the keyboard's light settings: it answers the question for them
    /// with 0 first. Where only the Fn key sets the light it answers too, with an error number.
    pub fn backlight_answer(&self) -> Option<bool> {
        self.exec(M_GET_KB_BACKLIGHT, &1u32.to_le_bytes()).ok().map(|o| o[0] == 0)
    }

    /// Fan modes and speeds can be set (always, through the WMI interface).
    pub fn fan_control(&self) -> bool {
        true
    }

    /// Something the person should know about the hardware access (nothing on Windows).
    pub fn notice(&self) -> Option<String> {
        None
    }

    // ---------------------------------------------------------------- keyboard
    pub(super) fn fw_set_kb_effect(&self, mode: u8, speed: u8, brightness: u8, direction: u8, rgb: [u8; 3]) -> Result<(), String> {
        let mut b = [0u8; 16];
        b[0] = mode;
        b[1] = speed;
        b[2] = brightness.min(100);
        b[4] = direction;
        b[5..8].copy_from_slice(&rgb);
        b[9] = 1;
        self.exec(M_SET_KB_BACKLIGHT, &b).map(|_| ())
    }

    pub(super) fn fw_set_zone(&self, zone: usize, rgb: [u8; 3]) -> Result<(), String> {
        let v = (1u64 << zone) | (rgb[0] as u64) << 8 | (rgb[1] as u64) << 16 | (rgb[2] as u64) << 24;
        self.call(M_SET_RGB_KB, v).map(|_| ())
    }
}

/// WMI instance names of ACPI-WMI devices: "ACPI\PNP0C14\<id>_0" for each device under Enum\ACPI\PNP0C14.
fn pnp0c14_instances() -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, w!("SYSTEM\\CurrentControlSet\\Enum\\ACPI\\PNP0C14"), Some(0), KEY_READ, &mut key).is_ok() {
            let mut i = 0;
            loop {
                let mut name = [0u16; 128];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(key, i, Some(windows::core::PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                    break;
                }
                out.push(format!("ACPI\\PNP0C14\\{}_0", String::from_utf16_lossy(&name[..len as usize])));
                i += 1;
            }
            let _ = RegCloseKey(key);
        }
    }
    // Acer's gaming GUID usually lives on the APGE device; try that first.
    out.sort_by_key(|s| if s.contains("APGE") { 0 } else { 1 });
    out
}
