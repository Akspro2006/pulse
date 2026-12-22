//! Windows: the speakers' sound through WASAPI loopback, and the microphone's mute switch.

use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

pub struct Capture {
    client: IAudioClient,
    cap: IAudioCaptureClient,
    pub rate: f32,
    channels: usize,
    float: bool,
}

impl Capture {
    pub fn open() -> windows::core::Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            let fmt = client.GetMixFormat()?;
            let f = *fmt;
            let rate = f.nSamplesPerSec as f32;
            let channels = f.nChannels.max(1) as usize;
            // the shared-mode mix format is 32-bit float on current Windows; 16-bit is handled too
            let float = f.wBitsPerSample == 32;
            let r = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 1_000_000, 0, fmt, None);
            CoTaskMemFree(Some(fmt as *const _));
            r?;
            let cap: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok(Capture { client, cap, rate, channels, float })
        }
    }

    /// Hands over every sample that has arrived (both channels mixed). True if anything did,
    /// silence included; Err when the stream broke (device changed).
    pub fn read(&mut self, sample: &mut dyn FnMut(f32)) -> Result<bool, ()> {
        let mut any = false;
        unsafe {
            loop {
                let size = self.cap.GetNextPacketSize().map_err(|_| ())?;
                if size == 0 {
                    return Ok(any);
                }
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                self.cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None).map_err(|_| ())?;
                any = true;
                let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                if !silent && !data.is_null() {
                    for i in 0..frames as usize {
                        let mut x = 0f32;
                        for ch in 0..self.channels.min(2) {
                            let k = i * self.channels + ch;
                            x += if self.float { *(data as *const f32).add(k) } else { *(data as *const i16).add(k) as f32 / 32768.0 };
                        }
                        sample(x / self.channels.min(2) as f32);
                    }
                }
                let _ = self.cap.ReleaseBuffer(frames);
            }
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

/// Whether the default microphone is muted (None: no microphone). Called from the core poll.
pub fn mic_muted() -> Option<bool> {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eCommunications};
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    thread_local! {
        static EN: std::cell::OnceCell<Option<IMMDeviceEnumerator>> = const { std::cell::OnceCell::new() };
    }
    unsafe {
        EN.with(|en| {
            let en = en
                .get_or_init(|| {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
                })
                .as_ref()?;
            let dev = en.GetDefaultAudioEndpoint(eCapture, eCommunications).ok()?;
            let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
            vol.GetMute().ok().map(|b| b.as_bool())
        })
    }
}

/// Mutes the microphone, or puts it back on: the one for calls and the default one, which may
/// be two devices.
pub fn mute_mic(mute: bool) {
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eCommunications, eConsole};
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    unsafe {
        let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else { return };
        for role in [eCommunications, eConsole] {
            let vol = en.GetDefaultAudioEndpoint(eCapture, role).and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None));
            if let Ok(v) = vol {
                let _ = v.SetMute(mute, std::ptr::null());
            }
        }
    }
}
