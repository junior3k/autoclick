//! Screen capture: borderless `Windows.Graphics.Capture` (WGC) with transparent GDI `BitBlt` fallback.

use crate::input::virtual_screen_bounds;
use autoclick_domain::vision_types::{CaptureMode, Region};
use autoclick_vision::image_io::BgrImage;
use std::sync::mpsc;
use std::time::Duration;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::Interface;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SRCCOPY, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetDesktopWindow;

#[must_use]
pub fn capture_gdi(region: Region) -> Option<BgrImage> {
    let (x, y, w, h) = region;
    if w <= 0 || h <= 0 || w > 16_384 || h > 16_384 {
        return None;
    }
    // SAFETY: GDI DC/bitmap/DIBits handles are checked for null and released on all paths.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w as i32, h as i32);
        let mut img = None;
        if !mem.is_null() && !bmp.is_null() {
            let old = SelectObject(mem, bmp);
            if BitBlt(
                mem,
                0,
                0,
                w as i32,
                h as i32,
                screen,
                x as i32,
                y as i32,
                SRCCOPY | CAPTUREBLT,
            ) != 0
            {
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                };
                let mut buf = vec![0u8; (w * h * 4) as usize];
                let rows = GetDIBits(
                    mem,
                    bmp,
                    0,
                    h as u32,
                    buf.as_mut_ptr().cast(),
                    &raw mut info,
                    DIB_RGB_COLORS,
                );
                if rows == h as i32 {
                    let mut bgr = vec![0u8; (w * h * 3) as usize];
                    for (i, px) in buf.as_chunks::<4>().0.iter().enumerate() {
                        bgr[i * 3..i * 3 + 3].copy_from_slice(&px[..3]);
                    }
                    img = Some(BgrImage {
                        w: w as usize,
                        h: h as usize,
                        bgr,
                    });
                }
            }
            SelectObject(mem, old);
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem.is_null() {
            DeleteDC(mem);
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        img
    }
}

#[must_use]
pub fn is_wgc_supported() -> bool {
    // SAFETY: `RoInitialize` is safe per-thread; error when already initialized is benign.
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    GraphicsCaptureSession::IsSupported().unwrap_or(false)
}

fn capture_wgc_monitor(region: Region) -> Result<BgrImage, String> {
    if !is_wgc_supported() {
        return Err("WGC não suportado nesta versão do Windows".into());
    }
    let (rx, ry, rw, rh) = region;
    if rw <= 0 || rh <= 0 {
        return Err("Região inválida".into());
    }

    // SAFETY: `GetDesktopWindow` returns the desktop HWND for primary screen capture.
    let hwnd = unsafe { GetDesktopWindow() };
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .map_err(|e| format!("WGC interop: {e}"))?;
    // SAFETY: `hwnd` is a valid HWND.
    let item: GraphicsCaptureItem = unsafe {
        interop
            .CreateForWindow(windows::Win32::Foundation::HWND(hwnd))
            .map_err(|e| format!("WGC CreateForWindow: {e}"))?
    };

    let mut d3d_dev: Option<ID3D11Device> = None;
    let mut d3d_ctx: Option<ID3D11DeviceContext> = None;
    // SAFETY: Creating a hardware D3D11 device with BGRA support for WinRT interop.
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
    let winrt_d3d: windows::Graphics::DirectX::Direct3D11::IDirect3DDevice = winrt_dev
        .cast()
        .map_err(|e| format!("IDirect3DDevice: {e}"))?;

    let size = item.Size().map_err(|e| format!("WGC Size: {e}"))?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &winrt_d3d,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        1,
        size,
    )
    .map_err(|e| format!("WGC FramePool: {e}"))?;

    let session = pool
        .CreateCaptureSession(&item)
        .map_err(|e| format!("WGC CreateCaptureSession: {e}"))?;
    // Hide the yellow capture border when supported (Windows 11 / Win10 21H1+).
    let _ = session.SetIsBorderRequired(false);

    let (tx, rx_chan) = mpsc::channel();
    let token = pool
        .FrameArrived(&TypedEventHandler::new(
            move |sender: windows::core::Ref<Direct3D11CaptureFramePool>, _| {
                if let Ok(p) = sender.ok()
                    && let Ok(frame) = p.TryGetNextFrame()
                {
                    let _ = tx.send(frame);
                }
                Ok(())
            },
        ))
        .map_err(|e| format!("WGC FrameArrived: {e}"))?;

    session
        .StartCapture()
        .map_err(|e| format!("WGC StartCapture: {e}"))?;

    let frame = rx_chan
        .recv_timeout(Duration::from_millis(500))
        .map_err(|_| "WGC timeout aguardando frame".to_string())?;
    let _ = pool.RemoveFrameArrived(token);
    let _ = session.Close();

    let surface = frame.Surface().map_err(|e| format!("WGC Surface: {e}"))?;
    let access: IDirect3DDxgiInterfaceAccess =
        surface.cast().map_err(|e| format!("DXGI access: {e}"))?;
    // SAFETY: Extracting the underlying `ID3D11Texture2D` from the WinRT surface.
    let tex: ID3D11Texture2D = unsafe {
        access
            .GetInterface()
            .map_err(|e| format!("GetInterface<ID3D11Texture2D>: {e}"))?
    };

    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: `desc` is a valid out-param.
    unsafe { tex.GetDesc(&raw mut desc) };
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    desc.MiscFlags = 0;

    let mut staging: Option<ID3D11Texture2D> = None;
    // SAFETY: Creating a CPU-readable staging texture and copying the captured frame into it.
    unsafe {
        d3d_dev
            .CreateTexture2D(&raw const desc, None, Some(&raw mut staging))
            .map_err(|e| format!("CreateTexture2D staging: {e}"))?;
    }
    let staging = staging.ok_or_else(|| "Staging texture nula".to_string())?;
    // SAFETY: `staging` and `tex` have identical dimensions and format.
    unsafe {
        d3d_ctx.CopyResource(&staging, &tex);
    }

    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: Mapping staging texture for CPU read, then unmapping before return.
    unsafe {
        d3d_ctx
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&raw mut mapped))
            .map_err(|e| format!("D3D11 Map: {e}"))?;
    }

    let full_w = desc.Width as usize;
    let full_h = desc.Height as usize;
    let pitch = mapped.RowPitch as usize;
    let mut full_bgr = vec![0u8; full_w * full_h * 3];
    // SAFETY: `mapped.pData` is valid for `full_h * pitch` bytes until `Unmap`.
    let src_bytes =
        unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), full_h * pitch) };
    for y in 0..full_h {
        let row = &src_bytes[y * pitch..y * pitch + full_w * 4];
        for (x, px) in row.as_chunks::<4>().0.iter().enumerate() {
            let dst = (y * full_w + x) * 3;
            full_bgr[dst..dst + 3].copy_from_slice(&px[..3]);
        }
    }
    // SAFETY: Balancing `Map` above.
    unsafe {
        d3d_ctx.Unmap(&staging, 0);
    }

    let _ = pool.Close();

    // Crop requested sub-region if smaller than monitor
    let full_img = BgrImage {
        w: full_w,
        h: full_h,
        bgr: full_bgr,
    };
    let ox = (rx.max(0) as usize).min(full_w);
    let oy = (ry.max(0) as usize).min(full_h);
    let cw = (rw as usize).min(full_w.saturating_sub(ox));
    let ch = (rh as usize).min(full_h.saturating_sub(oy));
    if ox == 0 && oy == 0 && cw == full_w && ch == full_h {
        Ok(full_img)
    } else {
        Ok(crop_bgr(&full_img, ox, oy, cw, ch))
    }
}

fn crop_bgr(src: &BgrImage, ox: usize, oy: usize, w: usize, h: usize) -> BgrImage {
    let mut bgr = Vec::with_capacity(w * h * 3);
    for y in oy..(oy + h).min(src.h) {
        let start = (y * src.w + ox) * 3;
        let end = start + w * 3;
        if end <= src.bgr.len() {
            bgr.extend_from_slice(&src.bgr[start..end]);
        }
    }
    BgrImage { w, h, bgr }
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
            // Try WGC for single-monitor / non-negative primary captures; fallback transparently to GDI
            if region.is_some()
                && reg.0 >= 0
                && reg.1 >= 0
                && let Ok(img) = capture_wgc_monitor(reg)
            {
                return Ok((img, origin));
            }
            capture_gdi(reg)
                .map(|img| (img, origin))
                .ok_or_else(|| "Falha ao capturar tela.".into())
        }
    }
}
