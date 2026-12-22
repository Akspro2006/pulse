//! Windows: PlaySound, the power source's own notification, and Windows' "System sounds" muted
//! for the moment its device sound would play over Pulse's.

use super::{Msg, wav};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, S_OK};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemServices::GUID_ACDC_POWER_SOURCE;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PCWSTR, w};

#[derive(Default)]
pub struct Player {
    /// what is playing: Windows reads from it until the end
    file: Vec<u8>,
}

impl Player {
    pub fn play(&mut self, samples: &[i16]) {
        unsafe {
            let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)); // ends the one before
            self.file = wav(samples);
            if !samples.is_empty() {
                let _ = PlaySoundW(PCWSTR(self.file.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
            }
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0));
        }
    }
}

static POWER: Mutex<Option<Sender<Msg>>> = Mutex::new(None);

unsafe extern "system" fn changed(_: *const c_void, _: u32, setting: *const c_void) -> u32 {
    if !setting.is_null() {
        let s = unsafe { &*(setting as *const POWERBROADCAST_SETTING) };
        if s.PowerSetting == GUID_ACDC_POWER_SOURCE {
            if let Some(tx) = POWER.lock().unwrap().as_ref() {
                // 0 charger, 1 battery, 2 a UPS
                noted("power source", Some(s.Data[0] == 0));
                let _ = tx.send(Msg::Power(s.Data[0] == 0));
            }
        }
    }
    0
}

/// One line in the log for each notice about the charger, with the milliseconds since the first
/// of them: which came first is what decides whether Windows' own sound is caught in time.
fn noted(what: &str, on: Option<bool>) {
    static FIRST: Mutex<Option<(Instant, Option<bool>)>> = Mutex::new(None);
    let mut first = FIRST.lock().unwrap();
    let t = match *first {
        Some((t, _)) if t.elapsed() < Duration::from_secs(4) => t,
        _ => Instant::now(),
    };
    let known = first.and_then(|(_, s)| s);
    *first = Some((t, on.or(known)));
    drop(first);
    // the battery's level moves every few minutes: only a change of the charger is worth a line
    if on.is_none() || on != known {
        let says = match on {
            Some(true) => "plugged in",
            Some(false) => "on battery",
            None => "something changed",
        };
        crate::log(&format!("charger: {what}, {says}, +{} ms", t.elapsed().as_millis()));
    }
}

const DBT_CONFIGCHANGED: usize = 0x18;

/// What Windows tells every window. Its taskbar plays the device sound on the first of these,
/// up to a second before the power source's own notification arrives.
unsafe extern "system" fn broadcast(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let tell = |m| {
        if let Some(tx) = POWER.lock().unwrap().as_ref() {
            let _ = tx.send(m);
        }
    };
    let config = msg == WM_DEVICECHANGE && wp.0 == DBT_CONFIGCHANGED;
    if config {
        tell(Msg::Hush);
        noted("hardware set-up", None);
    }
    if config || (msg == WM_POWERBROADCAST && wp.0 == PBT_APMPOWERSTATUSCHANGE as usize) {
        let on = crate::stats::power().on_ac;
        noted("power status", Some(on));
        tell(Msg::Power(on));
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// A hidden top-level window: messages to every window don't reach message-only ones.
fn hear_broadcasts() {
    let _ = std::thread::Builder::new().name("charger".into()).spawn(|| unsafe {
        let inst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW { lpfnWndProc: Some(broadcast), hInstance: inst.into(), lpszClassName: w!("PulseCharger"), ..Default::default() };
        RegisterClassW(&wc);
        if CreateWindowExW(WS_EX_TOOLWINDOW, w!("PulseCharger"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None).is_err() {
            crate::log("charging sounds: no window for the early notice");
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}

/// Windows says when the charger comes or goes in more than one way; the first one counts.
pub fn follow(tx: Sender<Msg>) {
    *POWER.lock().unwrap() = Some(tx);
    hear_broadcasts();
    let mut how = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(changed), Context: std::ptr::null_mut() };
    let mut handle = std::ptr::null_mut();
    // Windows keeps a copy of `how`; the registration lasts as long as Pulse
    let r = unsafe { PowerSettingRegisterNotification(&GUID_ACDC_POWER_SOURCE, DEVICE_NOTIFY_CALLBACK, HANDLE(&mut how as *mut _ as *mut _), &mut handle) };
    if r.is_err() {
        crate::log(&format!("charging sounds: Windows doesn't report the charger ({r:?})"));
    }
}

/// Mutes "System sounds" in the volume mixer for a moment. A file marks that moment, so a
/// Pulse that was cut off in the middle puts it right at its next start.
pub struct Quiet {
    devices: Option<IMMDeviceEnumerator>,
    muted: Vec<ISimpleAudioVolume>,
    until: Option<Instant>,
}

fn mark() -> PathBuf {
    crate::settings::dir().join("system-sounds-muted")
}

impl Quiet {
    pub fn new(real: bool) -> Self {
        let devices = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
        };
        let q = Quiet { devices, muted: Vec::new(), until: None };
        if real && mark().exists() {
            for v in q.sessions() {
                unsafe {
                    let _ = v.SetMute(false, std::ptr::null());
                }
            }
            let _ = std::fs::remove_file(mark());
        }
        q
    }

    /// The volume of "System sounds" on the default output.
    fn sessions(&self) -> Vec<ISimpleAudioVolume> {
        let find = || unsafe {
            let dev = self.devices.as_ref()?.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let all = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).ok()?.GetSessionEnumerator().ok()?;
            let mut out = Vec::new();
            for i in 0..all.GetCount().ok()? {
                let Ok(s) = all.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                if s.IsSystemSoundsSession() == S_OK {
                    out.extend(s.cast::<ISimpleAudioVolume>());
                }
            }
            Some(out)
        };
        find().unwrap_or_default()
    }

    /// Nothing to prepare on Windows.
    pub fn set(&mut self, _on: bool) {}

    pub fn moment(&mut self) {
        if self.until.is_none() {
            for v in self.sessions() {
                unsafe {
                    // muted by the person already: it stays so
                    if v.GetMute().is_ok_and(|m| !m.as_bool()) {
                        let _ = std::fs::write(mark(), "");
                        if v.SetMute(true, std::ptr::null()).is_ok() {
                            self.muted.push(v);
                        }
                    }
                }
            }
        }
        self.until = Some(Instant::now() + Duration::from_millis(2500));
    }

    pub fn until(&self) -> Option<Instant> {
        self.until
    }

    pub fn over(&mut self) {
        if self.until.take().is_none() {
            return;
        }
        for v in self.muted.drain(..) {
            unsafe {
                let _ = v.SetMute(false, std::ptr::null());
            }
        }
        let _ = std::fs::remove_file(mark());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mutes the real "System sounds" for an instant, so only when asked for by name.
    #[test]
    #[ignore]
    fn mutes_and_gives_back() {
        let mut q = Quiet::new(false);
        let s = q.sessions();
        assert!(!s.is_empty(), "no System sounds session");
        let state = || s.iter().map(|v| unsafe { v.GetMute().unwrap().as_bool() }).collect::<Vec<_>>();
        let before = state();
        let t = Instant::now();
        q.moment();
        let took = t.elapsed();
        let during = state();
        q.over();
        assert!(during.iter().all(|m| *m));
        assert_eq!(state(), before);
        assert!(!mark().exists());
        assert!(took < Duration::from_millis(60), "{took:?}");
    }

    /// For finding out who plays a sound when the charger moves: listens for PULSE_LISTEN seconds
    /// and prints which program's audio starts when, next to what Windows says about the charger.
    #[test]
    #[ignore]
    fn who_sounds() {
        use std::collections::HashMap;
        use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
        static START: Mutex<Option<Instant>> = Mutex::new(None);
        fn at() -> u128 {
            START.lock().unwrap().unwrap().elapsed().as_millis()
        }
        unsafe extern "system" fn told(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if matches!(msg, WM_DEVICECHANGE | WM_POWERBROADCAST | WM_SETTINGCHANGE | WM_DISPLAYCHANGE) {
                println!("{:>7} message {msg:#x} {:#x}, on ac {}", at(), wp.0, crate::stats::power().on_ac);
            }
            unsafe { DefWindowProcW(h, msg, wp, lp) }
        }
        *START.lock().unwrap() = Some(Instant::now());
        let q = Quiet::new(false);
        std::thread::spawn(|| unsafe {
            let inst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap();
            let wc = WNDCLASSW { lpfnWndProc: Some(told), hInstance: inst.into(), lpszClassName: w!("PulseListen"), ..Default::default() };
            RegisterClassW(&wc);
            let _h = CreateWindowExW(WS_EX_TOOLWINDOW, w!("PulseListen"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        let secs: u64 = std::env::var("PULSE_LISTEN").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
        let name = |pid: u32| format!("process {pid}");
        let mut sounding: HashMap<String, (bool, Instant, f32)> = HashMap::new();
        let mut list: Vec<(String, IAudioMeterInformation, Option<ISimpleAudioVolume>, bool)> = Vec::new();
        let (mut looked, mut ac) = (Instant::now() - Duration::from_secs(9), None);
        while at() < secs as u128 * 1000 {
            if looked.elapsed() > Duration::from_millis(150) {
                looked = Instant::now();
                let olds: HashMap<String, bool> = list.iter().map(|l| (l.0.clone(), l.3)).collect();
                list.clear();
                unsafe {
                    let all = q.devices.as_ref().unwrap().EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).unwrap();
                    for d in 0..all.GetCount().unwrap() {
                        let dev = all.Item(d).unwrap();
                        list.push((format!("[out {d}] everything"), dev.Activate(CLSCTX_ALL, None).unwrap(), None, false));
                        let Ok(ss) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|m| m.GetSessionEnumerator()) else { continue };
                        for i in 0..ss.GetCount().unwrap() {
                            let Ok(s) = ss.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                            let sys = s.IsSystemSoundsSession() == S_OK;
                            let label = format!("[out {d}] {} #{i}", if sys { "System sounds".into() } else { name(s.GetProcessId().unwrap_or(0)) });
                            let was = olds.get(&label).copied().unwrap_or(false);
                            if let Ok(m) = s.cast() {
                                list.push((label, m, s.cast().ok(), was));
                            }
                        }
                    }
                }
            }
            let now = crate::stats::power().on_ac;
            if ac.replace(now).is_some_and(|a| a != now) {
                println!("{:>7} CHARGER {}", at(), if now { "in" } else { "out" });
            }
            for (label, m, v, muted) in list.iter_mut() {
                let p = unsafe { m.GetPeakValue().unwrap_or(0.0) };
                if let Some(v) = v {
                    let is = unsafe { v.GetMute().map(|m| m.as_bool()).unwrap_or(false) };
                    if is != *muted {
                        println!("{:>7} {label} muted: {is}", at());
                        *muted = is;
                    }
                }
                let e = sounding.entry(label.clone()).or_insert((false, Instant::now(), 0.0));
                if p > 0.002 {
                    if !e.0 {
                        println!("{:>7} {label} starts to sound ({p:.3})", at());
                        e.0 = true;
                    }
                    (e.1, e.2) = (Instant::now(), e.2.max(p));
                } else if e.0 && e.1.elapsed() > Duration::from_millis(250) {
                    println!("{:>7} {label} is silent again (loudest {:.3})", at(), e.2);
                    *e = (false, Instant::now(), 0.0);
                }
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    /// Tells the real taskbar and Pulse at once what Windows tells them, without and with Pulse
    /// listening: the taskbar's sound must be heard the first time and not the second.
    #[test]
    #[ignore]
    fn taskbar_is_kept_quiet() {
        use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
        let q = Quiet::new(false);
        let meter: IAudioMeterInformation = unsafe { q.devices.as_ref().unwrap().GetDefaultAudioEndpoint(eRender, eConsole).unwrap().Activate(CLSCTX_ALL, None).unwrap() };
        let listen = |ms: u64| {
            let (t, mut top, mut first) = (Instant::now(), 0f32, None);
            while t.elapsed() < Duration::from_millis(ms) {
                let p = unsafe { meter.GetPeakValue().unwrap() };
                if p > 0.003 && first.is_none() {
                    first = Some(t.elapsed().as_millis());
                }
                top = top.max(p);
                std::thread::sleep(Duration::from_millis(3));
            }
            (top, first)
        };
        let tray = unsafe { FindWindowW(w!("SystemTray_Main"), None) }.expect("the taskbar's window");
        let tell = |h: HWND| unsafe { PostMessageW(Some(h), WM_DEVICECHANGE, WPARAM(DBT_CONFIGCHANGED), LPARAM(0)).unwrap() };
        println!("quiet before: {:?}", listen(300));
        tell(tray);
        println!("the taskbar alone: {:?}", listen(1800));
        let c = super::super::Choice { on: true, plug: 6, unplug: 6, volume: 70 };
        super::super::start(c, true);
        std::thread::sleep(Duration::from_millis(500));
        let own = unsafe { FindWindowW(w!("PulseCharger"), None) }.expect("Pulse's window");
        tell(tray);
        tell(own);
        let with = listen(1800);
        println!("with Pulse: {with:?}");
        super::super::stop();
        assert!(with.0 < 0.003);
        assert!(q.sessions().iter().all(|v| unsafe { !v.GetMute().unwrap().as_bool() }));
    }

    /// Plays Windows' own device sound the way its taskbar does, heard and muted.
    #[test]
    #[ignore]
    fn mute_reaches_the_device_sound() {
        use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
        let mut q = Quiet::new(false);
        let meter: IAudioMeterInformation = unsafe { q.devices.as_ref().unwrap().GetDefaultAudioEndpoint(eRender, eConsole).unwrap().Activate(CLSCTX_ALL, None).unwrap() };
        let listen = |ms: u64| {
            let (t, mut top, mut first) = (Instant::now(), 0f32, None);
            while t.elapsed() < Duration::from_millis(ms) {
                let p = unsafe { meter.GetPeakValue().unwrap() };
                if p > 0.003 && first.is_none() {
                    first = Some(t.elapsed().as_millis());
                }
                top = top.max(p);
                std::thread::sleep(Duration::from_millis(3));
            }
            (top, first)
        };
        let play = || unsafe { PlaySoundW(windows::core::w!("DeviceConnect"), None, SND_FLAGS(0x280003)).as_bool() };
        println!("before anything: {:?}", listen(400));
        println!("played {}: {:?}", play(), listen(1500));
        println!("again {}: {:?}", play(), listen(1500));
        let t = Instant::now();
        q.moment();
        println!("muting took {:?}", t.elapsed());
        println!("muted {}: {:?}", play(), listen(1500));
        q.over();
        play();
        let a = listen(200);
        q.moment();
        println!("muted 200 ms in: {a:?}, then {:?}, and {:?}", listen(60), listen(1200));
        q.over();
        let t = Instant::now();
        super::super::make(0, true, 70);
        println!("making a sound took {:?}", t.elapsed());
    }

    /// Windows reports the power source right after asking.
    #[test]
    #[ignore]
    fn reports_the_charger() {
        let (tx, rx) = std::sync::mpsc::channel();
        follow(tx);
        assert!(matches!(rx.recv_timeout(Duration::from_secs(3)), Ok(Msg::Power(on)) if on == crate::stats::power().on_ac));
    }
}
