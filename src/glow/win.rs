//! Windows: the screen through DXGI Desktop Duplication. The frame never leaves the GPU at
//! full size and is never copied there either (that copy was 16 MB): a small shader
//! (shrink/shrink.hlsl) averages it straight into ~120x68 pixels, and only those (~32 KB) are
//! read back. When nothing on screen changes, AcquireNextFrame just times out and no work is done.

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

pub struct Capturer {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dup: IDXGIOutputDuplication,
    small: ID3D11Texture2D,
    staging: ID3D11Texture2D,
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
            let (sw, sh) = ((w >> level).max(1), (h >> level).max(1));
            let desc = D3D11_TEXTURE2D_DESC {
                Width: sw,
                Height: sh,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let (mut small, mut target, mut staging) = (None, None, None);
            device.CreateTexture2D(&desc, None, Some(&mut small))?;
            let small: ID3D11Texture2D = small.unwrap();
            device.CreateRenderTargetView(&small, None, Some(&mut target))?;
            let sdesc = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..desc };
            device.CreateTexture2D(&sdesc, None, Some(&mut staging))?;

            // nothing else uses this device, so everything is set once
            let (mut vs, mut ps, mut between) = (None, None, None);
            device.CreateVertexShader(include_bytes!("shrink/vs.bin"), None, Some(&mut vs))?;
            device.CreatePixelShader(include_bytes!("shrink/ps.bin"), None, Some(&mut ps))?;
            let sampler = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                MaxAnisotropy: 1,
                ..Default::default()
            };
            device.CreateSamplerState(&sampler, Some(&mut between))?;
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(vs.as_ref(), None);
            ctx.PSSetShader(ps.as_ref(), None);
            ctx.PSSetSamplers(0, Some(&[between]));
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: sw as f32, Height: sh as f32, MaxDepth: 1.0, ..Default::default() }]));
            ctx.OMSetRenderTargets(Some(&[target]), None);

            Ok(Capturer { device, ctx, dup, small, staging: staging.unwrap(), small_w: sw, small_h: sh })
        }
    }

    /// For the log: how the picture is made.
    pub fn how(&self) -> String {
        ", shrunk on the GPU".into()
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
            let mut screen = None;
            let seen = self.device.CreateShaderResourceView(&tex, None, Some(&mut screen));
            if seen.is_ok() {
                self.ctx.PSSetShaderResources(0, Some(&[screen]));
                self.ctx.Draw(3, 0);
                self.ctx.PSSetShaderResources(0, Some(&[None]));
                self.ctx.CopyResource(&self.staging, &self.small);
            }
            drop(tex);
            self.dup.ReleaseFrame()?;
            seen?;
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

