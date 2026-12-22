//! Windows: the screen through DXGI Desktop Duplication. The frame never leaves the GPU at
//! full size: it is copied into a mip-mapped texture, the GPU averages it down
//! (GenerateMips) to ~120x68, and only that tiny mip (~32 KB) is read back.
//! When nothing on screen changes, AcquireNextFrame just times out and no work is done.

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

pub struct Capturer {
    ctx: ID3D11DeviceContext,
    dup: IDXGIOutputDuplication,
    mip_tex: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    staging: ID3D11Texture2D,
    level: u32,
    pub small_w: u32,
    pub small_h: u32,
}

impl Capturer {
    pub fn new() -> windows::core::Result<Self> {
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

    /// For the log: how the picture is made.
    pub fn how(&self) -> String {
        format!(", GPU mip level {}", self.level)
    }

    /// Ok(Some(pixels)) new frame (RGB f32), Ok(None) unchanged, Err -> recreate.
    pub fn grab(&mut self, timeout_ms: u32) -> windows::core::Result<Option<Vec<[f32; 3]>>> {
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

