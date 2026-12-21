//! Screen capture: persistent borderless `Windows.Graphics.Capture` (`CreateForMonitor`)
//! with transparent GDI `BitBlt` fallback.

use crate::input::virtual_screen_bounds;
use autoclick_domain::vision_types::{CaptureMode, Region};
use autoclick_vision::image_io::BgrImage;
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::time::Duration;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::Interface;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
    HBITMAP, HDC, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, ReleaseDC, SRCCOPY,
    SelectObject,
};

struct GdiSurface {
    screen_dc: HDC,
    mem_dc: HDC,
    bmp: HBITMAP,
    old_obj: *mut core::ffi::c_void,
    bits: *mut u8,
    w: i32,
    h: i32,
}

// SAFETY: `GdiSurface` is exclusively accessed behind a global `Mutex`.
unsafe impl Send for GdiSurface {}

impl Drop for GdiSurface {
    fn drop(&mut self) {
        // SAFETY: All handles belong to this surface and are released exactly once.
        unsafe {
            if !self.mem_dc.is_null() {
                SelectObject(self.mem_dc, self.old_obj);
                if !self.bmp.is_null() {
                    DeleteObject(self.bmp);
                }
                DeleteDC(self.mem_dc);
            }
            if !self.screen_dc.is_null() {
                ReleaseDC(std::ptr::null_mut(), self.screen_dc);
            }
        }
    }
}

impl GdiSurface {
    fn create(w: i32, h: i32) -> Option<Self> {
        // SAFETY: Handles are checked for null and released on failure via Drop.
        unsafe {
            let screen_dc = GetDC(std::ptr::null_mut());
            if screen_dc.is_null() {
                return None;
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return None;
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(
                screen_dc,
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut bits,
                std::ptr::null_mut(),
                0,
            );
            if bmp.is_null() || bits.is_null() {
                if !bmp.is_null() {
                    DeleteObject(bmp);
                }
                DeleteDC(mem_dc);
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                return None;
            }
            let old_obj = SelectObject(mem_dc, bmp);
            Some(Self {
                screen_dc,
                mem_dc,
                bmp,
                old_obj,
                bits: bits.cast::<u8>(),
                w,
                h,
            })
        }
    }
}

static GDI_CACHE: Mutex<Option<GdiSurface>> = Mutex::new(None);

#[must_use]
pub fn capture_gdi(region: Region) -> Option<BgrImage> {
    let (x, y, w, h) = region;
    if w <= 0 || h <= 0 || w > 16_384 || h > 16_384 {
        return None;
    }
    let (wi, hi) = (w as i32, h as i32);
    let mut guard = GDI_CACHE.lock().ok()?;
    if guard
        .as_ref()
        .is_none_or(|s| s.w != wi || s.h != hi)
    {
        *guard = GdiSurface::create(wi, hi);
    }
    let surf = guard.as_ref()?;
    // SAFETY: `surf` owns valid DCs and a top-down 32-bpp DIB of size `wi * hi * 4`.
    unsafe {
        if BitBlt(
            surf.mem_dc,
            0,
            0,
            wi,
            hi,
            surf.screen_dc,
            x as i32,
            y as i32,
            SRCCOPY | CAPTUREBLT,
        ) == 0
        {
            return None;
        }
        let n_px = (w * h) as usize;
        let src = std::slice::from_raw_parts(surf.bits, n_px * 4);
        let mut bgr = Vec::with_capacity(n_px * 3);
        for px in src.as_chunks::<4>().0 {
            bgr.extend_from_slice(&px[..3]);
        }
        Some(BgrImage {
            w: w as usize,
            h: h as usize,
            bgr,
        })
    }
}

#[must_use]
pub fn is_wgc_supported() -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        // SAFETY: `RoInitialize` is safe per-thread; error when already initialized is benign.
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        GraphicsCaptureSession::IsSupported().unwrap_or(false)
    })
}

fn monitor_for_point(px: i32, py: i32) -> Option<(isize, Region)> {
    // SAFETY: `MonitorFromPoint` and `GetMonitorInfoW` operate on stack-allocated `MONITORINFO`.
    unsafe {
        let hmon = MonitorFromPoint(
            windows_sys::Win32::Foundation::POINT { x: px, y: py },
            MONITOR_DEFAULTTOPRIMARY,
        );
        if hmon.is_null() {
            return None;
        }
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: windows_sys::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: windows_sys::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        };
        if GetMonitorInfoW(hmon, &raw mut mi) == 0 {
            return None;
        }
        let r = mi.rcMonitor;
        Some((
            hmon as isize,
            (
                i64::from(r.left),
                i64::from(r.top),
                i64::from(r.right - r.left),
                i64::from(r.bottom - r.top),
            ),
        ))
    }
}

fn region_fits_monitor(reg: Region, mon: Region) -> bool {
    reg.0 >= mon.0
        && reg.1 >= mon.1
        && reg.0 + reg.2 <= mon.0 + mon.2
        && reg.1 + reg.3 <= mon.1 + mon.3
}

struct LatestFrameSlot {
    frame: Mutex<Option<Direct3D11CaptureFrame>>,
    cvar: Condvar,
}

struct WgcSession {
    hmon: isize,
    mon_rect: Region,
    d3d_dev: ID3D11Device,
    d3d_ctx: ID3D11DeviceContext,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    token: i64,
    latest: Arc<LatestFrameSlot>,
    staging: Option<(u32, u32, ID3D11Texture2D)>,
    staging_box: Option<(u32, u32, u32, u32)>,
    has_staging_frame: bool,
}

impl Drop for WgcSession {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl WgcSession {
    fn open(hmon: isize, mon_rect: Region) -> Result<Self, String> {
        // SAFETY: `RoInitialize` is idempotent on this dedicated MTA thread.
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .map_err(|e| format!("WGC interop: {e}"))?;
        // SAFETY: `hmon` is a valid monitor handle from `MonitorFromPoint`.
        let item: GraphicsCaptureItem = unsafe {
            interop
                .CreateForMonitor(HMONITOR(hmon as *mut core::ffi::c_void))
                .map_err(|e| format!("WGC CreateForMonitor: {e}"))?
        };

        let mut d3d_dev: Option<ID3D11Device> = None;
        let mut d3d_ctx: Option<ID3D11DeviceContext> = None;
        // SAFETY: Creating hardware D3D11 device for WinRT frame pool.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                windows::Win32::Foundation::HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&raw mut d3d_dev),
                None,
                Some(&raw mut d3d_ctx),
            )
            .map_err(|e| format!("D3D11CreateDevice: {e}"))?;
        }
        let d3d_dev = d3d_dev.ok_or_else(|| "D3D11 device nulo".to_string())?;
        let d3d_ctx = d3d_ctx.ok_or_else(|| "D3D11 context nulo".to_string())?;
        let dxgi_dev: IDXGIDevice = d3d_dev.cast().map_err(|e| format!("IDXGIDevice: {e}"))?;
        // SAFETY: `dxgi_dev` is a valid `IDXGIDevice`.
        let winrt_dev = unsafe {
            CreateDirect3D11DeviceFromDXGIDevice(&dxgi_dev)
                .map_err(|e| format!("CreateDirect3D11DeviceFromDXGIDevice: {e}"))?
        };
        let winrt_d3d: windows::Graphics::DirectX::Direct3D11::IDirect3DDevice =
            winrt_dev
                .cast()
                .map_err(|e| format!("IDirect3DDevice: {e}"))?;

        let size = item.Size().map_err(|e| format!("WGC Size: {e}"))?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_d3d,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )
        .map_err(|e| format!("WGC FramePool: {e}"))?;

        let session = pool
            .CreateCaptureSession(&item)
            .map_err(|e| format!("WGC CreateCaptureSession: {e}"))?;
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetIsCursorCaptureEnabled(false);

        let latest = Arc::new(LatestFrameSlot {
            frame: Mutex::new(None),
            cvar: Condvar::new(),
        });
        let latest_cb = Arc::clone(&latest);

        let token = pool
            .FrameArrived(&TypedEventHandler::new(
                move |sender: windows::core::Ref<Direct3D11CaptureFramePool>, _| {
                    if let Ok(p) = sender.ok()
                        && let Ok(frame) = p.TryGetNextFrame()
                    {
                        let old = if let Ok(mut guard) = latest_cb.frame.lock() {
                            let prev = guard.replace(frame);
                            latest_cb.cvar.notify_all();
                            prev
                        } else {
                            None
                        };
                        drop(old);
                    }
                    Ok(())
                },
            ))
            .map_err(|e| format!("WGC FrameArrived: {e}"))?;

        session
            .StartCapture()
            .map_err(|e| format!("WGC StartCapture: {e}"))?;

        Ok(Self {
            hmon,
            mon_rect,
            d3d_dev,
            d3d_ctx,
            pool,
            session,
            token,
            latest,
            staging: None,
            staging_box: None,
            has_staging_frame: false,
        })
    }

    fn take_latest_frame(&self, wait: Duration) -> Option<Direct3D11CaptureFrame> {
        let mut guard = self.latest.frame.lock().ok()?;
        if let Some(f) = guard.take() {
            return Some(f);
        }
        if wait.is_zero() {
            return None;
        }
        let (mut guard, _) = self.latest.cvar.wait_timeout(guard, wait).ok()?;
        guard.take()
    }

    fn capture_region(&mut self, region: Region) -> Result<BgrImage, String> {
        let mon_w = self.mon_rect.2.max(0) as u32;
        let mon_h = self.mon_rect.3.max(0) as u32;
        let ox = ((region.0 - self.mon_rect.0).max(0) as u32).min(mon_w);
        let oy = ((region.1 - self.mon_rect.1).max(0) as u32).min(mon_h);
        let cw = (region.2.max(0) as u32).min(mon_w.saturating_sub(ox));
        let ch = (region.3.max(0) as u32).min(mon_h.saturating_sub(oy));
        if cw == 0 || ch == 0 {
            return Err("Recorte fora da área capturada".into());
        }
        let req_box = (ox, oy, cw, ch);

        let same_box = self.has_staging_frame && self.staging_box == Some(req_box);
        let frame_opt = if same_box {
            // Do not stall for a 15.6ms timer tick on a static screen when we already have the exact sub-rect.
            self.take_latest_frame(Duration::ZERO)
        } else {
            Some(
                self.take_latest_frame(Duration::from_millis(450))
                    .ok_or_else(|| "WGC timeout aguardando frame".to_string())?,
            )
        };

        if let Some(frame) = frame_opt {
            let surface = frame.Surface().map_err(|e| format!("WGC Surface: {e}"))?;
            let access: IDirect3DDxgiInterfaceAccess =
                surface.cast().map_err(|e| format!("DXGI access: {e}"))?;
            // SAFETY: Extracting `ID3D11Texture2D` from the WinRT capture frame surface.
            let tex: ID3D11Texture2D = unsafe {
                access
                    .GetInterface()
                    .map_err(|e| format!("GetInterface<ID3D11Texture2D>: {e}"))?
            };
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            // SAFETY: `desc` is a valid out-parameter.
            unsafe { tex.GetDesc(&raw mut desc) };

            let bx_right = (ox + cw).min(desc.Width);
            let bx_bottom = (oy + ch).min(desc.Height);
            let copy_w = bx_right.saturating_sub(ox);
            let copy_h = bx_bottom.saturating_sub(oy);
            if copy_w == 0 || copy_h == 0 {
                return Err("Recorte fora da textura WGC".into());
            }

            let need_new_staging = self
                .staging
                .as_ref()
                .is_none_or(|(sw, sh, _)| *sw != copy_w || *sh != copy_h);
            if need_new_staging {
                desc.Width = copy_w;
                desc.Height = copy_h;
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                desc.MiscFlags = 0;
                let mut staging: Option<ID3D11Texture2D> = None;
                // SAFETY: Creating reusable CPU-readable sub-rect staging texture.
                unsafe {
                    self.d3d_dev
                        .CreateTexture2D(&raw const desc, None, Some(&raw mut staging))
                        .map_err(|e| format!("CreateTexture2D staging: {e}"))?;
                }
                let staging = staging.ok_or_else(|| "Staging texture nula".to_string())?;
                self.staging = Some((copy_w, copy_h, staging));
            }
            if let Some((_, _, ref staging)) = self.staging {
                let src_box = D3D11_BOX {
                    left: ox,
                    top: oy,
                    front: 0,
                    right: bx_right,
                    bottom: bx_bottom,
                    back: 1,
                };
                // SAFETY: `src_box` is clamped within `tex` dimensions and matches `staging` size.
                unsafe {
                    self.d3d_ctx.CopySubresourceRegion(
                        staging,
                        0,
                        0,
                        0,
                        0,
                        &tex,
                        0,
                        Some(&raw const src_box),
                    );
                }
                self.staging_box = Some((ox, oy, copy_w, copy_h));
                self.has_staging_frame = true;
            }
        }

        let (sw, sh, staging) = self
            .staging
            .as_ref()
            .ok_or_else(|| "Staging WGC indisponível".to_string())?;
        let cw_us = *sw as usize;
        let ch_us = *sh as usize;

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: Mapping staging texture for CPU read, unmapped immediately after copying the crop.
        unsafe {
            self.d3d_ctx
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&raw mut mapped))
                .map_err(|e| format!("D3D11 Map: {e}"))?;
        }

        let pitch = mapped.RowPitch as usize;
        let mut out = Vec::with_capacity(cw_us * ch_us * 3);
        // SAFETY: `mapped.pData` covers `ch_us * pitch` bytes until `Unmap`.
        let src_bytes =
            unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), ch_us * pitch) };
        for y in 0..ch_us {
            let src_row = &src_bytes[y * pitch..y * pitch + cw_us * 4];
            for px in src_row.as_chunks::<4>().0 {
                out.extend_from_slice(&px[..3]);
            }
        }

        // SAFETY: Balancing `Map` above.
        unsafe {
            self.d3d_ctx.Unmap(staging, 0);
        }

        Ok(BgrImage {
            w: cw_us,
            h: ch_us,
            bgr: out,
        })
    }
}

struct WgcReq {
    hmon: isize,
    mon_rect: Region,
    region: Region,
    reply: mpsc::Sender<Result<BgrImage, String>>,
}

fn wgc_worker_tx() -> &'static Mutex<mpsc::Sender<WgcReq>> {
    static TX: OnceLock<Mutex<mpsc::Sender<WgcReq>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<WgcReq>();
        let _ = std::thread::Builder::new()
            .name("autoclick-wgc".into())
            .spawn(move || {
                let mut active: Option<WgcSession> = None;
                loop {
                    let req = if active.is_some() {
                        match rx.recv_timeout(Duration::from_secs(10)) {
                            Ok(r) => r,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                active = None;
                                continue;
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    } else {
                        match rx.recv() {
                            Ok(r) => r,
                            Err(_) => break,
                        }
                    };
                    if active
                        .as_ref()
                        .is_some_and(|s| s.hmon != req.hmon || s.mon_rect != req.mon_rect)
                    {
                        active = None;
                    }
                    if active.is_none() {
                        match WgcSession::open(req.hmon, req.mon_rect) {
                            Ok(s) => active = Some(s),
                            Err(e) => {
                                let _ = req.reply.send(Err(e));
                                continue;
                            }
                        }
                    }
                    let res = active
                        .as_mut()
                        .expect("wgc session initialized")
                        .capture_region(req.region);
                    if res.is_err() {
                        active = None;
                    }
                    let _ = req.reply.send(res);
                }
            });
        Mutex::new(tx)
    })
}

fn capture_wgc_monitor(region: Region) -> Result<BgrImage, String> {
    if !is_wgc_supported() {
        return Err("WGC não suportado nesta versão do Windows".into());
    }
    if region.2 <= 0 || region.3 <= 0 {
        return Err("Região inválida".into());
    }
    let cx = (region.0 + region.2 / 2) as i32;
    let cy = (region.1 + region.3 / 2) as i32;
    let (hmon, mon_rect) =
        monitor_for_point(cx, cy).ok_or_else(|| "Monitor não encontrado para WGC".to_string())?;
    if !region_fits_monitor(region, mon_rect) {
        return Err("Região cruza múltiplos monitores; usando GDI".into());
    }

    let (reply_tx, reply_rx) = mpsc::channel();
    let req = WgcReq {
        hmon,
        mon_rect,
        region,
        reply: reply_tx,
    };
    wgc_worker_tx()
        .lock()
        .map_err(|_| "WGC worker mutex poisoned".to_string())?
        .send(req)
        .map_err(|_| "WGC worker thread encerrada".to_string())?;
    reply_rx
        .recv_timeout(Duration::from_millis(1200))
        .map_err(|_| "WGC worker timeout".to_string())?
}

/// Pure WGC capture without GDI fallback (for diagnostics & benchmarks).
pub fn capture_wgc_only(region: Option<Region>) -> Result<(BgrImage, (i64, i64)), String> {
    let reg = region
        .unwrap_or_else(|| monitor_for_point(0, 0).map_or_else(virtual_screen_bounds, |(_, r)| r));
    let origin = (reg.0, reg.1);
    let img = capture_wgc_monitor(reg)?;
    Ok((img, origin))
}

pub fn capture_region(
    region: Option<Region>,
    mode: CaptureMode,
) -> Result<(BgrImage, (i64, i64)), String> {
    let reg = region.unwrap_or_else(virtual_screen_bounds);
    let origin = (reg.0, reg.1);
    match mode {
        CaptureMode::Gdi => capture_gdi(reg)
            .map(|img| (img, origin))
            .ok_or_else(|| "Falha ao capturar tela via GDI.".into()),
        CaptureMode::Wgc => capture_wgc_monitor(reg)
            .map(|img| (img, origin))
            .or_else(|_| {
                capture_gdi(reg)
                    .map(|img| (img, origin))
                    .ok_or_else(|| "Falha ao capturar tela via WGC e fallback GDI.".into())
            }),
        CaptureMode::Auto => {
            let target = region.unwrap_or_else(|| monitor_for_point(0, 0).map_or(reg, |(_, r)| r));
            if target == reg
                && let Ok(img) = capture_wgc_monitor(target)
            {
                return Ok((img, origin));
            }
            capture_gdi(reg)
                .map(|img| (img, origin))
                .ok_or_else(|| "Falha ao capturar tela.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_gdi_smoke_or_headless() {
        let res = capture_gdi((0, 0, 64, 64));
        if let Some(img) = res {
            assert_eq!((img.w, img.h), (64, 64));
            assert_eq!(img.bgr.len(), 64 * 64 * 3);
        }
    }

    #[test]
    fn capture_wgc_only_warm_reuse_smoke() {
        if !is_wgc_supported() {
            return;
        }
        if let Ok((img1, _)) = capture_wgc_only(Some((0, 0, 64, 64))) {
            assert_eq!((img1.w, img1.h), (64, 64));
            let (img2, _) = capture_wgc_only(Some((0, 0, 64, 64))).expect("warm wgc frame");
            assert_eq!((img2.w, img2.h), (64, 64));
        }
    }
}
