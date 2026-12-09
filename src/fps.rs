//! Frame rate of the app in front, the way PresentMon measures it: Windows reports each
//! frame a program hands to DirectX (the "Present" event of the DXGI and Direct3D 9
//! providers) through Event Tracing. Only the time of each frame and the process id are
//! read. Needs administrator rights, which Pulse has. Vulkan and OpenGL games don't go
//! through DirectX, so the graphics kernel's own present events (Microsoft-Windows-DxgKrnl,
//! as PresentMon uses them) count their frames. Each app is counted from one source only:
//! DirectX's events when it has them, otherwise the kernel event it sends most often.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Mutex;
use std::time::Instant;
use windows::core::{GUID, PCWSTR};
use windows::Win32::System::Diagnostics::Etw::*;
use windows::Win32::System::Performance::QueryPerformanceFrequency;

const DXGI: GUID = GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9);
const D3D9: GUID = GUID::from_u128(0x783ACA0A_790E_4D7F_8451_AA850511C6B9);
const DXGI_PRESENT_START: u16 = 42;
const D3D9_PRESENT_START: u16 = 1;
const DXGKRNL: GUID = GUID::from_u128(0x802EC45A_1E99_4B83_9920_87C98277BA9D);
/// Blit_Info, Flip_Info, PresentHistory_Start, Present_Info, PresentHistoryDetailed_Start
const KERNEL_IDS: [u16; 5] = [166, 168, 171, 184, 215];
/// DxgKrnl keywords Base | Present (PresentMon leaves the Performance channel bit out on purpose)
const DXGKRNL_KEYWORDS: u64 = 0x0800_0001;
const SESSION: &str = "Pulse frame rate";

/// Frame-time histogram: 1 ms buckets, the last one holds everything slower.
pub const BUCKETS: usize = 250;

struct Src {
    frames: u32,
    last_ts: i64,
    hist: Vec<u32>,
}

/// Source 0 is DirectX (DXGI or Direct3D 9); 1.. are the kernel events in KERNEL_IDS order.
struct Pid {
    src: [Option<Src>; 1 + KERNEL_IDS.len()],
}

static FRAMES: Mutex<Option<HashMap<u32, Pid>>> = Mutex::new(None);
static QPF: AtomicI64 = AtomicI64::new(10_000_000);
static RUNNING: AtomicBool = AtomicBool::new(false);
static LAST_TAKE: Mutex<Option<Instant>> = Mutex::new(None);

#[derive(Clone)]
pub struct Sample {
    pub fps: f32,
    pub hist: Vec<u32>,
}

/// Frame rate at the slowest 1 % of frames, from a histogram.
pub fn low_1pct(hist: &[u32]) -> Option<f32> {
    let total: u32 = hist.iter().sum();
    if total < 30 {
        return None;
    }
    let mut seen = 0u32;
    for (i, n) in hist.iter().enumerate().rev() {
        seen += n;
        if seen as f32 >= total as f32 * 0.01 {
            return Some(1000.0 / (i as f32 + 0.5));
        }
    }
    None
}

unsafe extern "system" fn on_event(ev: *mut EVENT_RECORD) {
    let e = unsafe { &*ev };
    let h = &e.EventHeader;
    let id = h.EventDescriptor.Id;
    let slot = if (h.ProviderId == DXGI && id == DXGI_PRESENT_START) || (h.ProviderId == D3D9 && id == D3D9_PRESENT_START) {
        0
    } else if h.ProviderId == DXGKRNL {
        match KERNEL_IDS.iter().position(|k| *k == id) {
            Some(i) => i + 1,
            None => return,
        }
    } else {
        return;
    };
    if h.ProcessId == 0 || h.ProcessId == 4 {
        return; // the kernel's own work, not an app
    }
    let qpf = QPF.load(Ordering::Relaxed).max(1);
    let mut g = FRAMES.lock().unwrap();
    let map = g.get_or_insert_with(HashMap::new);
    if map.len() > 64 && !map.contains_key(&h.ProcessId) {
        return;
    }
    let pid = map.entry(h.ProcessId).or_insert_with(|| Pid { src: Default::default() });
    let p = pid.src[slot].get_or_insert_with(|| Src { frames: 0, last_ts: 0, hist: vec![0; BUCKETS] });
    p.frames += 1;
    if p.last_ts > 0 {
        let ms = (h.TimeStamp - p.last_ts) as f64 * 1000.0 / qpf as f64;
        if ms > 0.0 {
            p.hist[(ms as usize).min(BUCKETS - 1)] += 1;
        }
    }
    p.last_ts = h.TimeStamp;
}

fn props(name: &[u16]) -> Vec<u8> {
    let size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + name.len() * 2 + 16;
    let mut buf = vec![0u8; size];
    let p = buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    unsafe {
        (*p).Wnode.BufferSize = size as u32;
        (*p).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        (*p).Wnode.ClientContext = 1; // timestamps from the performance counter
        (*p).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        (*p).LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
        (*p).FlushTimer = 1;
    }
    buf
}

/// Starts listening (once). Returns false if Windows refused, e.g. without administrator rights.
pub fn start() -> bool {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return true;
    }
    let mut f = 0i64;
    unsafe {
        let _ = QueryPerformanceFrequency(&mut f);
    }
    QPF.store(f.max(1), Ordering::Relaxed);
    let name: Vec<u16> = SESSION.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        // a session left behind by an earlier Pulse that didn't close cleanly
        let mut old = props(&name);
        let _ = ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, PCWSTR(name.as_ptr()), old.as_mut_ptr() as *mut _, EVENT_TRACE_CONTROL_STOP);
        let mut buf = props(&name);
        let mut h = CONTROLTRACE_HANDLE::default();
        let r = StartTraceW(&mut h, PCWSTR(name.as_ptr()), buf.as_mut_ptr() as *mut _);
        if r.0 != 0 {
            crate::log(&format!("frame rate: can't start tracing ({})", r.0));
            RUNNING.store(false, Ordering::SeqCst);
            return false;
        }
        for g in [DXGI, D3D9] {
            let _ = EnableTraceEx2(h, &g, EVENT_CONTROL_CODE_ENABLE_PROVIDER.0, TRACE_LEVEL_INFORMATION as u8, 0, 0, 0, None);
        }
        // the graphics kernel sends a lot; an event-id filter keeps only the five present events
        let mut ids = vec![0u8; std::mem::size_of::<EVENT_FILTER_EVENT_ID>() + (KERNEL_IDS.len() - 1) * 2];
        let f = ids.as_mut_ptr() as *mut EVENT_FILTER_EVENT_ID;
        (*f).FilterIn = true.into();
        (*f).Count = KERNEL_IDS.len() as u16;
        let first = std::ptr::addr_of_mut!((*f).Events) as *mut u16;
        for (i, k) in KERNEL_IDS.iter().enumerate() {
            *first.add(i) = *k;
        }
        let mut desc = EVENT_FILTER_DESCRIPTOR { Ptr: ids.as_ptr() as u64, Size: ids.len() as u32, Type: EVENT_FILTER_TYPE_EVENT_ID };
        let params = ENABLE_TRACE_PARAMETERS {
            Version: ENABLE_TRACE_PARAMETERS_VERSION_2,
            EnableFilterDesc: &mut desc,
            FilterDescCount: 1,
            ..Default::default()
        };
        let r = EnableTraceEx2(h, &DXGKRNL, EVENT_CONTROL_CODE_ENABLE_PROVIDER.0, TRACE_LEVEL_INFORMATION as u8, DXGKRNL_KEYWORDS, 0, 0, Some(&params));
        if r.0 != 0 {
            crate::log(&format!("frame rate: Vulkan and OpenGL counting unavailable ({})", r.0));
        }
    }
    let _ = std::thread::Builder::new().name("fps".into()).spawn(move || unsafe {
        let mut name = name;
        let mut lf: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
        lf.LoggerName = windows::core::PWSTR(name.as_mut_ptr());
        lf.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        lf.Anonymous2.EventRecordCallback = Some(on_event);
        let th = OpenTraceW(&mut lf);
        if th.Value == u64::MAX {
            crate::log("frame rate: can't open the trace");
            RUNNING.store(false, Ordering::SeqCst);
            return;
        }
        let _ = ProcessTrace(&[th], None, None); // returns when the session stops
        let _ = CloseTrace(th);
        RUNNING.store(false, Ordering::SeqCst);
    });
    true
}

/// Stops the trace session (on exit).
pub fn stop() {
    let name: Vec<u16> = SESSION.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = props(&name);
    unsafe {
        let _ = ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, PCWSTR(name.as_ptr()), buf.as_mut_ptr() as *mut _, EVENT_TRACE_CONTROL_STOP);
    }
}

/// Frames `pid` drew since the last call, as a rate and a frame-time histogram.
pub fn take(pid: u32) -> Option<Sample> {
    let now = Instant::now();
    let secs = {
        let mut l = LAST_TAKE.lock().unwrap();
        let s = l.map(|t| now.duration_since(t).as_secs_f32()).unwrap_or(1.0);
        *l = Some(now);
        s.max(0.2)
    };
    let mut g = FRAMES.lock().unwrap();
    let map = g.as_mut()?;
    let p = map.remove(&pid);
    // keep only the timing of other apps' last frame, so switching apps doesn't start with a gap
    for v in map.values_mut() {
        for s in v.src.iter_mut().flatten() {
            s.frames = 0;
            s.hist.iter_mut().for_each(|x| *x = 0);
        }
    }
    map.retain(|_, v| v.src.iter().flatten().any(|s| s.last_ts > 0));
    let mut p = p?;
    // DirectX's own count when there is one, else the kernel event seen most often
    let best = if p.src[0].as_ref().is_some_and(|s| s.frames >= 2) {
        0
    } else {
        (1..p.src.len()).max_by_key(|i| p.src[*i].as_ref().map_or(0, |s| s.frames))?
    };
    let chosen = p.src[best].take()?;
    if chosen.frames < 2 {
        return None;
    }
    let mut keep = Pid { src: Default::default() };
    for (i, s) in p.src.iter().enumerate() {
        if let Some(s) = s {
            keep.src[i] = Some(Src { frames: 0, last_ts: s.last_ts, hist: vec![0; BUCKETS] });
        }
    }
    keep.src[best] = Some(Src { frames: 0, last_ts: chosen.last_ts, hist: vec![0; BUCKETS] });
    map.insert(pid, keep);
    Some(Sample { fps: chosen.frames as f32 / secs, hist: chosen.hist })
}
