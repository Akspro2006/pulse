//! What's playing, and the speaker volume.
//!
//! Reads the "now playing" session Windows shows in its media flyout (Spotify, browsers,
//! media players), takes four colours from its cover art for the lighting, and passes on
//! play/pause/skip and volume changes from the phone. The cover is shrunk to 24×24 pixels
//! to pick colours and dropped; nothing is kept.
//! Windows only for now: elsewhere nothing is reported as playing and Album art is hidden.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
#[cfg(windows)]
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows::core::Interface;
#[cfg(windows)]
use windows::Graphics::Imaging::*;
#[cfg(windows)]
use windows::Media::Control::*;
#[cfg(windows)]
use windows::Storage::Streams::IRandomAccessStream;
#[cfg(windows)]
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
#[cfg(windows)]
use windows::Win32::Media::Audio::*;
#[cfg(windows)]
use windows::Win32::System::Com::*;

#[derive(Clone, Default, Debug)]
pub struct Now {
    /// a session exists
    pub has: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    /// four colours from the cover, strongest first
    pub palette: Option<[[u8; 3]; 4]>,
    /// 0..=100
    pub volume: u8,
    pub muted: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub enum Ask {
    PlayPause,
    Next,
    Previous,
    Volume(u8),
    Mute(bool),
}

static NOW: OnceLock<Mutex<Now>> = OnceLock::new();
static TX: OnceLock<Mutex<Sender<Ask>>> = OnceLock::new();

/// Sample track for demo runs.
pub static DEMO: Mutex<Option<Now>> = Mutex::new(None);

pub fn now() -> Now {
    if let Some(d) = DEMO.lock().unwrap().clone() {
        return d;
    }
    NOW.get().map(|m| m.lock().unwrap().clone()).unwrap_or_default()
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn palette() -> Option<[[u8; 3]; 4]> {
    NOW.get().and_then(|m| m.lock().unwrap().palette)
}

pub fn ask(a: Ask) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock().unwrap().send(a);
    }
}

pub fn start() {
    let (tx, rx) = channel();
    if TX.set(Mutex::new(tx)).is_err() {
        return;
    }
    let _ = NOW.set(Mutex::new(Now::default()));
    let _ = std::thread::Builder::new().name("media".into()).spawn(move || run(rx));
}

#[cfg(windows)]
fn run(rx: Receiver<Ask>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut mgr: Option<GlobalSystemMediaTransportControlsSessionManager> = None;
    let mut vol: Option<IAudioEndpointVolume> = None;
    let mut cover_key = String::new();
    let mut last_try = Instant::now() - Duration::from_secs(60);
    loop {
        // answer requests at once; otherwise look again every second
        let req = rx.recv_timeout(Duration::from_millis(1000));
        if matches!(req, Err(std::sync::mpsc::RecvTimeoutError::Disconnected)) {
            return;
        }
        if mgr.is_none() && last_try.elapsed() > Duration::from_secs(10) {
            last_try = Instant::now();
            mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|op| op.join()).ok();
        }
        if vol.is_none() {
            vol = endpoint_volume();
        }
        let session = mgr.as_ref().and_then(|m| m.GetCurrentSession().ok());
        if let Ok(r) = req {
            match r {
                Ask::PlayPause => {
                    if let Some(s) = &session {
                        let _ = s.TryTogglePlayPauseAsync().and_then(|o| o.join());
                    }
                }
                Ask::Next => {
                    if let Some(s) = &session {
                        let _ = s.TrySkipNextAsync().and_then(|o| o.join());
                    }
                }
                Ask::Previous => {
                    if let Some(s) = &session {
                        let _ = s.TrySkipPreviousAsync().and_then(|o| o.join());
                    }
                }
                Ask::Volume(v) => {
                    let bad = vol.as_ref().is_some_and(|e| unsafe { e.SetMasterVolumeLevelScalar(v.min(100) as f32 / 100.0, std::ptr::null()) }.is_err());
                    if bad {
                        vol = None;
                    }
                }
                Ask::Mute(m) => {
                    if let Some(e) = &vol {
                        let _ = unsafe { e.SetMute(m, std::ptr::null()) };
                    }
                }
            }
        }
        let mut n = Now::default();
        let mut lost = false;
        if let Some(e) = &vol {
            unsafe {
                match e.GetMasterVolumeLevelScalar() {
                    Ok(v) => n.volume = (v * 100.0).round() as u8,
                    Err(_) => lost = true, // the output device changed: find the new one next time
                }
                n.muted = e.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            }
        }
        if lost {
            vol = None;
        }
        if let Some(s) = &session {
            n.has = true;
            n.playing = s
                .GetPlaybackInfo()
                .and_then(|i| i.PlaybackStatus())
                .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                .unwrap_or(false);
            if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|o| o.join()) {
                n.title = p.Title().map(|h| h.to_string()).unwrap_or_default();
                n.artist = p.Artist().map(|h| h.to_string()).unwrap_or_default();
                let k = format!("{}\u{1}{}", n.title, n.artist);
                let old = NOW.get().unwrap().lock().unwrap().palette;
                if k != cover_key {
                    cover_key = k;
                    n.palette = cover_palette(&p).or(old);
                } else {
                    n.palette = old;
                }
            }
        } else {
            n.palette = NOW.get().unwrap().lock().unwrap().palette;
        }
        *NOW.get().unwrap().lock().unwrap() = n;
    }
}

#[cfg(windows)]
fn endpoint_volume() -> Option<IAudioEndpointVolume> {
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        dev.Activate(CLSCTX_ALL, None).ok()
    }
}

/// Four strong colours from the cover art.
#[cfg(windows)]
fn cover_palette(p: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<[[u8; 3]; 4]> {
    let stream = p.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let stream: IRandomAccessStream = stream.cast().ok()?;
    let dec = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
    let tf = BitmapTransform::new().ok()?;
    tf.SetScaledWidth(24).ok()?;
    tf.SetScaledHeight(24).ok()?;
    tf.SetInterpolationMode(BitmapInterpolationMode::Fant).ok()?;
    let px = dec
        .GetPixelDataTransformedAsync(BitmapPixelFormat::Rgba8, BitmapAlphaMode::Straight, &tf, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)
        .ok()?
        .join()
        .ok()?
        .DetachPixelData()
        .ok()?;
    Some(palette_of(&px))
}

/// Groups pixels by hue, weighs each by how vivid it is, and returns the four strongest
/// groups as colours bright enough for LEDs. A grey cover gives soft white.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn palette_of(rgba: &[u8]) -> [[u8; 3]; 4] {
    const BINS: usize = 18;
    let mut w = [0f32; BINS];
    let mut sum = [[0f32; 3]; BINS];
    for p in rgba.chunks_exact(4) {
        let (r, g, b) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let sat = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
        if sat < 0.18 || mx < 0.15 {
            continue;
        }
        let d = mx - mn;
        let h = if mx == r { ((g - b) / d).rem_euclid(6.0) } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 } / 6.0;
        let bin = ((h * BINS as f32) as usize).min(BINS - 1);
        let k = sat * sat * mx;
        w[bin] += k;
        for i in 0..3 {
            sum[bin][i] += [r, g, b][i] * k;
        }
    }
    let mut order: Vec<usize> = (0..BINS).filter(|&i| w[i] > 0.0).collect();
    order.sort_by(|a, b| w[*b].partial_cmp(&w[*a]).unwrap());
    // skip neighbouring bins of one already taken, so four distinct colours come out
    let mut picked: Vec<usize> = Vec::new();
    for &i in &order {
        if picked.iter().all(|&j| {
            let d = (i as i32 - j as i32).rem_euclid(BINS as i32);
            d.min(BINS as i32 - d) > 1
        }) {
            picked.push(i);
        }
        if picked.len() == 4 {
            break;
        }
    }
    let total: f32 = w.iter().sum();
    if picked.is_empty() || total < 1.0 {
        return [[255, 236, 214], [214, 228, 255], [255, 236, 214], [214, 228, 255]];
    }
    let mut cols: Vec<[u8; 3]> = picked
        .iter()
        .map(|&i| {
            let c = sum[i].map(|v| v / w[i]);
            // LEDs need full value and plenty of saturation to show a colour at all
            let mx = c[0].max(c[1]).max(c[2]).max(1e-3);
            let mut c = c.map(|v| v / mx);
            let mn = c[0].min(c[1]).min(c[2]);
            for v in c.iter_mut() {
                *v = ((*v - mn * 0.6) / (1.0 - mn * 0.6)).clamp(0.0, 1.0);
            }
            c.map(|v| (v * 255.0).round() as u8)
        })
        .collect();
    while cols.len() < 4 {
        cols.push(cols[cols.len() % picked.len().max(1)]);
    }
    [cols[0], cols[1], cols[2], cols[3]]
}

/// No media session to read here: answer the phone's requests with nothing.
#[cfg(not(windows))]
fn run(rx: Receiver<Ask>) {
    while rx.recv().is_ok() {}
}
