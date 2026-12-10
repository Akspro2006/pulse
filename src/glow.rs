//! Screen Glow: the keyboard follows the colours on screen.
//!
//! Capture uses DXGI Desktop Duplication. The frame never leaves the GPU at full
//! size: it is copied into a mip-mapped texture, the GPU averages it down
//! (GenerateMips) to ~120x68, and only that tiny mip (~32 KB) is read back.
//! When nothing on screen changes, AcquireNextFrame just times out and no work is done.
//! Windows only: Linux has no capture path every desktop allows (Wayland asks through a
//! portal each time), so Screen glow is hidden there.

#[cfg(windows)]
use crate::hw::Acer;
use crate::settings::GlowCfg;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows::Win32::Foundation::HMODULE;
#[cfg(windows)]
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0};
#[cfg(windows)]
use windows::Win32::Graphics::Direct3D11::*;
#[cfg(windows)]
use windows::Win32::Graphics::Dxgi::Common::*;
#[cfg(windows)]
use windows::Win32::Graphics::Dxgi::*;
#[cfg(windows)]
use windows::core::Interface;

pub type Zones = [[u8; 3]; 4];

#[cfg(windows)]
struct Capturer {
    ctx: ID3D11DeviceContext,
    dup: IDXGIOutputDuplication,
    mip_tex: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    staging: ID3D11Texture2D,
    level: u32,
    small_w: u32,
    small_h: u32,
}

#[cfg(windows)]
impl Capturer {
    fn new() -> windows::core::Result<Self> {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
            // Find the output that shows the desktop origin (the laptop panel / primary display).
            let mut chosen = None;
            let mut i = 0;
            while let Ok(adapter) = factory.EnumAdapters1(i) {
                let mut j = 0;
                while let Ok(output) = adapter.EnumOutputs(j) {
                    let d = output.GetDesc()?;
                    if d.AttachedToDesktop.as_bool() && d.DesktopCoordinates.left == 0 && d.DesktopCoordinates.top == 0 {
                        chosen = Some((adapter.clone(), output));
                        break;
                    }
                    j += 1;
                }
                if chosen.is_some() {
                    break;
                }
                i += 1;
            }
            let (adapter, output) = chosen.ok_or_else(|| windows::core::Error::from_hresult(DXGI_ERROR_NOT_FOUND))?;

            let mut device = None;
            let mut ctx = None;
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                // one thread uses this device, and the driver's own worker threads (and the
                // memory they keep) aren't needed for one small copy 30 times a second
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
                Some(&[D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut ctx),
            )?;
            let device: ID3D11Device = device.unwrap();
            let ctx = ctx.unwrap();
            let dup = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
            let dd = dup.GetDesc();
            let (w, h) = (dd.ModeDesc.Width, dd.ModeDesc.Height);

            let mut level = 0;
            while (w >> level) > 128 {
                level += 1;
            }
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: level + 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            };
            let mut mip_tex = None;
            device.CreateTexture2D(&desc, None, Some(&mut mip_tex))?;
            let mip_tex = mip_tex.unwrap();
            let mut srv = None;
            device.CreateShaderResourceView(&mip_tex, None, Some(&mut srv))?;

            let (sw, sh) = ((w >> level).max(1), (h >> level).max(1));
            let sdesc = D3D11_TEXTURE2D_DESC {
                Width: sw,
                Height: sh,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut staging = None;
            device.CreateTexture2D(&sdesc, None, Some(&mut staging))?;

            Ok(Capturer { ctx, dup, mip_tex, srv: srv.unwrap(), staging: staging.unwrap(), level, small_w: sw, small_h: sh })
        }
    }

    /// Ok(Some(pixels)) new frame (RGB f32), Ok(None) unchanged, Err -> recreate.
    fn grab(&self, timeout_ms: u32) -> windows::core::Result<Option<Vec<[f32; 3]>>> {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res = None;
            match self.dup.AcquireNextFrame(timeout_ms, &mut info, &mut res) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                Err(e) => return Err(e),
            }
            if info.LastPresentTime == 0 {
                // only the mouse moved
                let _ = self.dup.ReleaseFrame();
                return Ok(None);
            }
            let tex: ID3D11Texture2D = res.unwrap().cast()?;
            self.ctx.CopySubresourceRegion(&self.mip_tex, 0, 0, 0, 0, &tex, 0, None);
            drop(tex);
            self.dup.ReleaseFrame()?;
            self.ctx.GenerateMips(&self.srv);
            self.ctx.CopySubresourceRegion(&self.staging, 0, 0, 0, 0, &self.mip_tex, self.level, None);
            // Don't block in Map: some drivers spin a core while waiting for the GPU.
            // Ask without waiting and sleep between tries instead.
            self.ctx.Flush();
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            let mut tries = 0;
            loop {
                match self.ctx.Map(&self.staging, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut m)) {
                    Ok(()) => break,
                    Err(e) if e.code() == DXGI_ERROR_WAS_STILL_DRAWING && tries < 40 => {
                        tries += 1;
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                    Err(e) if e.code() == DXGI_ERROR_WAS_STILL_DRAWING => {
                        self.ctx.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
            let mut px = Vec::with_capacity((self.small_w * self.small_h) as usize);
            for y in 0..self.small_h {
                let row = std::slice::from_raw_parts((m.pData as *const u8).add((y * m.RowPitch) as usize), (self.small_w * 4) as usize);
                for x in 0..self.small_w as usize {
                    let b = &row[x * 4..x * 4 + 3];
                    px.push([b[2] as f32 / 255.0, b[1] as f32 / 255.0, b[0] as f32 / 255.0]);
                }
            }
            self.ctx.Unmap(&self.staging, 0);
            Ok(Some(px))
        }
    }
}

// ------------------------------------------------------------------ colour maths
/// Dominant vivid colour (unit-ish RGB) and brightness of a set of pixels.
#[cfg_attr(not(windows), allow(dead_code))]
fn strip_colour(px: &[[f32; 3]]) -> ([f32; 3], f32) {
    let mut acc = [0f32; 3];
    let mut wsum = 0f32;
    let mut mxs: Vec<f32> = Vec::with_capacity(px.len());
    for p in px {
        let mx = p[0].max(p[1]).max(p[2]);
        let mn = p[0].min(p[1]).min(p[2]);
        mxs.push(mx);
        if mx <= 0.04 {
            continue; // near-black (letterbox bars)
        }
        let sat = (mx - mn) / mx;
        let w = 0.08 + sat.powf(1.5) * mx * 4.0;
        for c in 0..3 {
            acc[c] += p[c] * w;
        }
        wsum += w;
    }
    if wsum < 1e-3 || mxs.is_empty() {
        return ([0.0; 3], 0.0);
    }
    let mean = mxs.iter().sum::<f32>() / mxs.len() as f32;
    let idx = ((mxs.len() as f32 * 0.95) as usize).min(mxs.len() - 1);
    let p95 = *mxs.select_nth_unstable_by(idx, |a, b| a.total_cmp(b)).1;
    ([acc[0] / wsum, acc[1] / wsum, acc[2] / wsum], 0.5 * mean + 0.5 * p95)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn finish_colour(col: [f32; 3], bright: f32, cfg: &GlowCfg) -> [f32; 3] {
    let m = col[0].max(col[1]).max(col[2]);
    if m < 1e-4 {
        let floor = if cfg.keep_lit { 0.12 * 255.0 * cfg.brightness as f32 / 100.0 } else { 0.0 };
        return [floor; 3];
    }
    let (h, s, _) = rgb_to_hsv([col[0] / m, col[1] / m, col[2] / m]);
    let punch = [1.0, 1.5, 2.2][cfg.punch.min(2) as usize];
    let rgb = hsv_to_rgb(h, (s * punch).min(1.0), 1.0);
    let mut level = (bright * 1.6).min(1.0).powf(1.6);
    if cfg.keep_lit {
        level = 0.12 + 0.88 * level;
    }
    level *= cfg.brightness as f32 / 100.0;
    [rgb[0] * level * 255.0, rgb[1] * level * 255.0, rgb[2] * level * 255.0]
}

pub fn rgb_to_hsv(c: [f32; 3]) -> (f32, f32, f32) {
    let mx = c[0].max(c[1]).max(c[2]);
    let mn = c[0].min(c[1]).min(c[2]);
    let d = mx - mn;
    let h = if d < 1e-6 {
        0.0
    } else if mx == c[0] {
        ((c[1] - c[2]) / d).rem_euclid(6.0)
    } else if mx == c[1] {
        (c[2] - c[0]) / d + 2.0
    } else {
        (c[0] - c[1]) / d + 4.0
    } / 6.0;
    (h, if mx > 0.0 { d / mx } else { 0.0 }, mx)
}

pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h6 = (h.rem_euclid(1.0)) * 6.0;
    let i = h6.floor() as i32;
    let f = h6 - i as f32;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match i {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn targets(px: &[[f32; 3]], w: usize, h: usize, cfg: &GlowCfg) -> [[f32; 3]; 4] {
    let h_used = ((h as f32) * 0.95) as usize; // ignore taskbar
    let rows = &px[..h_used * w];
    let mut out = [[0f32; 3]; 4];
    if cfg.single {
        let (c, b) = strip_colour(rows);
        out = [finish_colour(c, b, cfg); 4];
    } else {
        let mut buf = Vec::with_capacity(rows.len() / 4 + h_used);
        for z in 0..4 {
            buf.clear();
            let (x0, x1) = (z * w / 4, (z + 1) * w / 4);
            for y in 0..h_used {
                buf.extend_from_slice(&rows[y * w + x0..y * w + x1]);
            }
            let (c, b) = strip_colour(&buf);
            out[z] = finish_colour(c, b, cfg);
        }
    }
    if cfg.mirror {
        out.reverse();
    }
    out
}

/// Runs until `stop` is set. Writes zone colours to the keyboard and to `shown`.
#[cfg(windows)]
pub fn run(acer: Arc<Mutex<Option<Acer>>>, cfg: Arc<Mutex<GlowCfg>>, stop: Arc<AtomicBool>, shown: Arc<Mutex<Zones>>, paused: Arc<AtomicBool>) {
    let mut cap: Option<Capturer> = None;
    let mut target = [[0f32; 3]; 4];
    let mut smooth = [[0f32; 3]; 4];
    let mut sent = [[-999f32; 3]; 4];
    let frame = Duration::from_millis(33);
    let mut last_err_log = Instant::now() - Duration::from_secs(60);
    let mut paused_for = 0u32;
    while !stop.load(Ordering::Relaxed) {
        let t0 = Instant::now();
        if paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            sent = [[-999f32; 3]; 4];
            paused_for += 1;
            if paused_for == 25 {
                cap = None; // paused for 5 s: give the GPU device and its memory back
            }
            continue;
        }
        paused_for = 0;
        let c = cfg.lock().unwrap().clone();
        if cap.is_none() {
            match Capturer::new() {
                Ok(k) => {
                    crate::log(&format!("screen capture started ({}x{} sample grid, GPU mip level {})", k.small_w, k.small_h, k.level));
                    cap = Some(k)
                }
                Err(e) => {
                    if last_err_log.elapsed() > Duration::from_secs(30) {
                        crate::log(&format!("screen capture unavailable: {e}"));
                        last_err_log = Instant::now();
                    }
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
            }
        }
        let k = cap.as_ref().unwrap();
        match k.grab(20) {
            Ok(Some(px)) => target = targets(&px, k.small_w as usize, k.small_h as usize, &c),
            Ok(None) => {}
            Err(_) => {
                cap = None; // display mode change, UAC desktop, etc.
                continue;
            }
        }
        let base = [0.6, 0.35, 0.15][c.reaction.min(2) as usize];
        let mut changed = false;
        for z in 0..4 {
            let diff = (0..3).map(|i| (target[z][i] - smooth[z][i]).abs()).fold(0.0, f32::max) / 255.0;
            let a = (base + diff * 1.2).clamp(base, 0.9);
            for i in 0..3 {
                smooth[z][i] += (target[z][i] - smooth[z][i]) * a;
            }
            let delta = (0..3).map(|i| (smooth[z][i] - sent[z][i]).abs()).fold(0.0, f32::max);
            if delta >= 2.5 {
                let rgb = smooth[z].map(|v| v.round().clamp(0.0, 255.0) as u8);
                if let Some(a) = acer.lock().unwrap().as_ref() {
                    let _ = a.set_zone(z, rgb);
                }
                sent[z] = smooth[z];
                changed = true;
            }
        }
        if changed {
            *shown.lock().unwrap() = smooth.map(|c| c.map(|v| v.round().clamp(0.0, 255.0) as u8));
        }
        if let Some(rest) = frame.checked_sub(t0.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

/// No screen capture here: the effect is hidden, and if a saved setting asks for it, nothing runs.
#[cfg(not(windows))]
pub fn run(
    _acer: std::sync::Arc<std::sync::Mutex<Option<crate::hw::Acer>>>,
    _cfg: std::sync::Arc<std::sync::Mutex<GlowCfg>>,
    _stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    _shown: std::sync::Arc<std::sync::Mutex<Zones>>,
    _paused: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
}
