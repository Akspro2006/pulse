use std::ffi::c_void;
use std::sync::OnceLock;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::core::{PCSTR, w};

const NVIDIA: u32 = 0x10DE;

/// (adapter, vendor) of every graphics chip
fn adapters() -> Vec<((u32, i32), u32)> {
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return Vec::new() };
        (0..).map_while(|i| f.EnumAdapters1(i).ok()).filter_map(|a| a.GetDesc1().ok()).map(|d| ((d.AdapterLuid.LowPart, d.AdapterLuid.HighPart), d.VendorId)).collect()
    }
}

/// There is an NVIDIA GPU, and its driver takes calls.
pub fn present() -> bool {
    adapters().iter().any(|a| a.1 == NVIDIA) && unsafe { LoadLibraryW(w!("nvapi64.dll")) }.is_ok()
}

/// None when the laptop's own screen is off (lid closed) or can't be found.
pub fn nvidia_drives_screen() -> Option<bool> {
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) != ERROR_SUCCESS {
            return None;
        }
        paths.truncate(np as usize);
        let own = paths.iter().find(|p| {
            [DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED].contains(&p.targetInfo.outputTechnology)
        })?;
        let id = own.sourceInfo.adapterId;
        adapters().iter().find(|a| a.0 == (id.LowPart, id.HighPart)).map(|a| a.1 == NVIDIA)
    }
}

/// When this start of Windows began (seconds, good to a few seconds).
pub fn boot_time() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    now.saturating_sub(unsafe { GetTickCount64() } / 1000)
}

// ---------------------------------------------------------------- NVAPI
// Functions are fetched by number. The numbers and the version 1 layout of
// NV_GPU_PERF_PSTATES20_INFO are from NVIDIA's public NVAPI headers and docs/firmware.md.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Delta {
    value: i32,
    min: i32,
    max: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Clock {
    domain: u32,
    kind: u32,
    editable: u32,
    delta: Delta,
    data: [u32; 5],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PState {
    id: u32,
    editable: u32,
    clocks: [Clock; 8],
    voltages: [[u32; 6]; 4],
}

#[repr(C)]
struct PStates {
    version: u32,
    editable: u32,
    states: u32,
    clocks: u32,
    voltages: u32,
    state: [PState; 16],
}

const CORE: u32 = 0;
const MEMORY: u32 = 4;

impl PStates {
    fn new() -> Box<PStates> {
        Box::new(PStates { version: std::mem::size_of::<PStates>() as u32 | 1 << 16, editable: 0, states: 0, clocks: 0, voltages: 0, state: [PState::default(); 16] })
    }
}

type Query = unsafe extern "C" fn(u32) -> *const c_void;
type FnStates = unsafe extern "C" fn(*mut c_void, *mut PStates) -> i32;

struct Nv {
    gpu: *mut c_void,
    get: FnStates,
    set: FnStates,
}
// NVAPI's handles may be used from any thread
unsafe impl Send for Nv {}
unsafe impl Sync for Nv {}

fn nv() -> Result<&'static Nv, String> {
    static NV: OnceLock<Result<Nv, String>> = OnceLock::new();
    NV.get_or_init(|| unsafe {
        let lib = LoadLibraryW(w!("nvapi64.dll")).map_err(|_| "no NVIDIA driver")?;
        let q: Query = std::mem::transmute(GetProcAddress(lib, PCSTR(c"nvapi_QueryInterface".as_ptr() as *const u8)).ok_or("NVAPI missing")?);
        let find = |id: u32| Some(q(id)).filter(|p| !p.is_null()).ok_or(format!("NVAPI has no {id:#x}"));
        let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(find(0x0150_E828)?);
        let list: unsafe extern "C" fn(*mut *mut c_void, *mut u32) -> i32 = std::mem::transmute(find(0xE5AC_921F)?);
        let get: FnStates = std::mem::transmute(find(0x6FF8_1213)?);
        let set: FnStates = std::mem::transmute(find(0x0F4D_AE6B)?);
        let r = init();
        if r != 0 {
            return Err(format!("NVAPI didn't start ({r})"));
        }
        let mut gpus = [std::ptr::null_mut(); 64];
        let mut n = 0;
        let r = list(gpus.as_mut_ptr(), &mut n);
        if r != 0 || n == 0 {
            return Err(format!("no NVIDIA GPU answers ({r})"));
        }
        Ok(Nv { gpu: gpus[0], get, set })
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// The lowest and highest core and memory offset (MHz) the driver takes.
pub fn limits() -> Result<((i32, i32), (i32, i32)), String> {
    let nv = nv()?;
    let mut s = PStates::new();
    let r = unsafe { (nv.get)(nv.gpu, &mut *s) };
    if r != 0 {
        return Err(format!("the NVIDIA driver doesn't show its clocks ({r})"));
    }
    let top = s.state.iter().take((s.states as usize).min(16)).find(|p| p.id == 0).ok_or("no top performance state")?;
    let of = |domain| {
        let c = top.clocks.iter().take((s.clocks as usize).min(8)).find(|c| c.domain == domain && c.editable & 1 != 0);
        c.map(|c| (c.delta.min / 1000, c.delta.max / 1000)).unwrap_or((0, 0))
    };
    let l = (of(CORE), of(MEMORY));
    if l.0.1 <= 0 && l.1.1 <= 0 { Err("this GPU's clocks are locked".into()) } else { Ok(l) }
}

/// Sets the offsets (MHz), held inside `clamp`; (0, 0) is NVIDIA's own setting.
pub fn set_offsets(core: i32, mem: i32) -> Result<(i32, i32), String> {
    let l = limits()?;
    let (core, mem) = super::clamp(core, mem, l);
    let nv = nv()?;
    let mut s = PStates::new();
    s.states = 1;
    let mut n = 0;
    for (domain, mhz, (_, max)) in [(CORE, core, l.0), (MEMORY, mem, l.1)] {
        if max > 0 {
            s.state[0].clocks[n] = Clock { domain, delta: Delta { value: mhz * 1000, ..Default::default() }, ..Default::default() };
            n += 1;
        }
    }
    s.clocks = n as u32;
    match unsafe { (nv.set)(nv.gpu, &mut *s) } {
        0 => Ok((core, mem)),
        r => Err(format!("the NVIDIA driver refused the clocks ({r})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvapi_layout() {
        assert_eq!(std::mem::size_of::<PStates>(), 7316);
        assert_eq!(PStates::new().version, 0x11C94);
        assert_eq!(std::mem::offset_of!(Clock, delta), 12);
    }
}
