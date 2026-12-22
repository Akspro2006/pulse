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
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;
use windows::core::{Interface, PCWSTR};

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
                let _ = tx.send(Msg::Power(s.Data[0] == 0));
            }
        }
    }
    0
}

/// Windows says at once when the charger comes or goes; no window or polling needed.
pub fn follow(tx: Sender<Msg>) {
    *POWER.lock().unwrap() = Some(tx);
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

    /// Windows reports the power source right after asking.
    #[test]
    #[ignore]
    fn reports_the_charger() {
        let (tx, rx) = std::sync::mpsc::channel();
        follow(tx);
        assert!(matches!(rx.recv_timeout(Duration::from_secs(3)), Ok(Msg::Power(on)) if on == crate::stats::power().on_ac));
    }
}
