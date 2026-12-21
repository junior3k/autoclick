//! Native Win32 layered Direct2D/DirectWrite On-Screen Display (OSD) controller.
//!
//! Runs on a dedicated `autoclick-osd` message-loop thread with two minimal popup windows:
//! 1. **HUD + Toast**: click-through (`WS_EX_TRANSPARENT`), `WS_EX_NOACTIVATE`,
//!    `WDA_EXCLUDEFROMCAPTURE`, draggable when unlocked or holding `Alt`.
//! 2. **Detection Overlay**: stays hidden (`SW_HIDE`, 0% CPU/GPU) until a detection/click event
//!    fires in `hud_deteccao` or `completo` mode, animates a bounding box + ripple, then hides.

#[cfg(not(windows))]
use autoclick_domain::osd::OsdSettings;
#[cfg(not(windows))]
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsdHotkeys {
    pub pausar: String,
    pub parar: String,
    pub gravar: String,
    pub reproduzir: String,
}

impl Default for OsdHotkeys {
    fn default() -> Self {
        Self {
            pausar: "F8".into(),
            parar: "F9".into(),
            gravar: "F10".into(),
            reproduzir: "F11".into(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct OsdStateUpdate {
    pub modo: String,
    pub rodando: bool,
    pub pausado: bool,
    pub segundos: f64,
    pub partida: i64,
    pub acoes: i64,
    pub ultimo: Option<String>,
    pub etapa: Option<String>,
    pub avisos: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsdToastKind {
    Info,
    Ok,
    Warn,
    Danger,
}

#[cfg(windows)]
mod imp {
    use super::{OsdHotkeys, OsdStateUpdate, OsdToastKind};
    use autoclick_domain::osd::{OsdDensity, OsdSettings, OsdVisibility};
    use std::cell::{Cell, RefCell};
    use std::mem::size_of;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{
        COLORREF, HWND as WinHWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
    };
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
    };
    use windows::Win32::Graphics::Direct2D::{
        D2D1_DASH_STYLE_DASH, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
        D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
        D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
        D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory,
        ID2D1StrokeStyle,
    };
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING,
        DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
        IDWriteTextLayout,
    };
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
        HBITMAP, HDC, ReleaseDC, SelectObject,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, ReleaseCapture, SetCapture, VK_MENU, VK_TAB,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWL_EXSTYLE,
        GetCursorPos, GetMessageW, GetWindowLongPtrW, HWND_TOPMOST, IDC_SIZEALL, KillTimer,
        LoadCursorW, MA_NOACTIVATE, MSG, PostThreadMessageW, RegisterClassW, SW_HIDE,
        SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SetCursor,
        SetTimer, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        TranslateMessage, ULW_ALPHA, UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE, WM_APP,
        WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_QUIT,
        WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows::core::PCWSTR;
    use windows_numerics::Vector2;

    const TIMER_TICK: usize = 1;
    const TIMER_ALT_POLL: usize = 2;
    const TIMER_DETECT_ANIM: usize = 3;

    const TOAST_DURATION: Duration = Duration::from_millis(2600);
    const FINISH_HOLD_DURATION: Duration = Duration::from_millis(3000);
    const DETECT_TOTAL_DURATION: Duration = Duration::from_millis(1450);
    const DETECT_RIPPLE_DURATION_MS: f32 = 720.0;
    const ALT_HIT_MARGIN_PX: i32 = 24;

    enum OsdMsg {
        SyncConfig {
            settings: OsdSettings,
            app_tema: String,
            game_name: String,
            hotkeys: OsdHotkeys,
        },
        SetStatus(OsdStateUpdate),
        SetFinished {
            modo: String,
            motivo: String,
        },
        SetCountdown(f64),
        SetMouse {
            x: i64,
            y: i64,
        },
        SetMainVisible(bool),
        ShowToast {
            title: String,
            detail: String,
            kind: OsdToastKind,
            force: bool,
        },
        ShowDetection {
            label: String,
            score: f64,
            rect: Option<(i64, i64, i64, i64)>,
            click_point: (i64, i64),
            force: bool,
        },
        ResetPosition,
    }

    pub struct OsdController {
        tid: AtomicU32,
        tx: Mutex<Option<mpsc::Sender<OsdMsg>>>,
        handle: Mutex<Option<JoinHandle<()>>>,
    }

    impl OsdController {
        pub fn spawn(
            initial_settings: OsdSettings,
            app_tema: String,
            game_name: String,
            hotkeys: OsdHotkeys,
            on_position_saved: Arc<dyn Fn(i64, i64) + Send + Sync>,
        ) -> Arc<Self> {
            let (tx, rx) = mpsc::channel::<OsdMsg>();
            let tid = Arc::new(AtomicU32::new(0));
            let tid_bg = tid.clone();
            let (ready_tx, ready_rx) = mpsc::channel::<()>();

            let handle = std::thread::Builder::new()
                .name("autoclick-osd".into())
                .spawn(move || {
                    run_osd_thread(
                        initial_settings,
                        app_tema,
                        game_name,
                        hotkeys,
                        on_position_saved,
                        &rx,
                        &tid_bg,
                        &ready_tx,
                    );
                })
                .ok();

            let _ = ready_rx.recv();

            Arc::new(Self {
                tid: AtomicU32::new(tid.load(Ordering::SeqCst)),
                tx: Mutex::new(Some(tx)),
                handle: Mutex::new(handle),
            })
        }

        fn send(&self, msg: OsdMsg) {
            if let Ok(g) = self.tx.lock()
                && let Some(tx) = g.as_ref()
            {
                let _ = tx.send(msg);
            }
            self.wake();
        }

        fn wake(&self) {
            let tid = self.tid.load(Ordering::SeqCst);
            if tid != 0 {
                // SAFETY: `WM_APP` wakes `GetMessageW` on the OSD thread.
                unsafe {
                    let _ = PostThreadMessageW(tid, WM_APP, WPARAM(0), LPARAM(0));
                }
            }
        }

        pub fn sync_config(
            &self,
            settings: OsdSettings,
            app_tema: String,
            game_name: String,
            hotkeys: OsdHotkeys,
        ) {
            self.send(OsdMsg::SyncConfig {
                settings,
                app_tema,
                game_name,
                hotkeys,
            });
        }

        pub fn set_status(&self, st: OsdStateUpdate) {
            self.send(OsdMsg::SetStatus(st));
        }

        pub fn set_finished(&self, modo: String, motivo: String) {
            self.send(OsdMsg::SetFinished { modo, motivo });
        }

        pub fn set_countdown(&self, seconds: f64) {
            self.send(OsdMsg::SetCountdown(seconds));
        }

        pub fn set_mouse(&self, x: i64, y: i64) {
            self.send(OsdMsg::SetMouse { x, y });
        }

        pub fn set_main_window_visible(&self, visible: bool) {
            self.send(OsdMsg::SetMainVisible(visible));
        }

        pub fn show_toast(&self, title: String, detail: String, kind: OsdToastKind) {
            self.send(OsdMsg::ShowToast {
                title,
                detail,
                kind,
                force: false,
            });
        }

        pub fn test_toast(&self, title: String, detail: String, kind: OsdToastKind) {
            self.send(OsdMsg::ShowToast {
                title,
                detail,
                kind,
                force: true,
            });
        }

        pub fn show_detection(
            &self,
            label: String,
            score: f64,
            rect: Option<(i64, i64, i64, i64)>,
            click_point: (i64, i64),
        ) {
            self.send(OsdMsg::ShowDetection {
                label,
                score,
                rect,
                click_point,
                force: false,
            });
        }

        pub fn test_detection(
            &self,
            label: String,
            score: f64,
            rect: Option<(i64, i64, i64, i64)>,
            click_point: (i64, i64),
        ) {
            self.send(OsdMsg::ShowDetection {
                label,
                score,
                rect,
                click_point,
                force: true,
            });
        }

        pub fn reset_position(&self) {
            self.send(OsdMsg::ResetPosition);
        }

        pub fn shutdown(&self) {
            if let Ok(mut g) = self.tx.lock() {
                *g = None;
            }
            let tid = self.tid.load(Ordering::SeqCst);
            if tid != 0 {
                // SAFETY: `WM_QUIT` cleanly ends the OSD message loop.
                unsafe {
                    let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
                }
            }
            if let Ok(mut g) = self.handle.lock()
                && let Some(h) = g.take()
            {
                let _ = h.join();
            }
        }
    }

    impl Drop for OsdController {
        fn drop(&mut self) {
            self.shutdown();
        }
    }

    struct OsdPalette {
        bg: D2D1_COLOR_F,
        border: D2D1_COLOR_F,
        text: D2D1_COLOR_F,
        soft: D2D1_COLOR_F,
        muted: D2D1_COLOR_F,
        kbd_bg: D2D1_COLOR_F,
        kbd_border: D2D1_COLOR_F,
        accent: D2D1_COLOR_F,
        ok: D2D1_COLOR_F,
        warn: D2D1_COLOR_F,
        danger: D2D1_COLOR_F,
        idle_dot: D2D1_COLOR_F,
        badge_bg: D2D1_COLOR_F,
        badge_fg: D2D1_COLOR_F,
    }

    #[allow(non_snake_case)]
    const fn d2d_pt(x: f32, y: f32) -> Vector2 {
        Vector2 { X: x, Y: y }
    }

    fn rgba(hex: u32, a: f32) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: ((hex >> 16) & 0xFF) as f32 / 255.0,
            g: ((hex >> 8) & 0xFF) as f32 / 255.0,
            b: (hex & 0xFF) as f32 / 255.0,
            a,
        }
    }

    fn palette_for(dark: bool, opacity_pct: u8) -> OsdPalette {
        let a = (opacity_pct.clamp(45, 100) as f32) / 100.0;
        if dark {
            OsdPalette {
                bg: rgba(0x000e_1218, a),
                border: rgba(0x0024_2c3a, 0.96),
                text: rgba(0x00e8_ebf2, 1.0),
                soft: rgba(0x00b9_c1d1, 1.0),
                muted: rgba(0x008e_98ab, 1.0),
                kbd_bg: rgba(0x0023_2b3a, (a + 0.06).min(1.0)),
                kbd_border: rgba(0x0031_3c50, 0.95),
                accent: rgba(0x005b_8cff, 1.0),
                ok: rgba(0x003e_cf8e, 1.0),
                warn: rgba(0x00f2_b441, 1.0),
                danger: rgba(0x00ff_5a5f, 1.0),
                idle_dot: rgba(0x007c_869a, 1.0),
                badge_bg: rgba(0x005b_8cff, 0.95),
                badge_fg: rgba(0x0007_101f, 1.0),
            }
        } else {
            OsdPalette {
                bg: rgba(0x00ff_ffff, a),
                border: rgba(0x00d6_dce8, 0.98),
                text: rgba(0x001b_2130, 1.0),
                soft: rgba(0x003d_465c, 1.0),
                muted: rgba(0x0066_7089, 1.0),
                kbd_bg: rgba(0x00e6_ebf5, (a + 0.06).min(1.0)),
                kbd_border: rgba(0x00cb_d3e3, 0.98),
                accent: rgba(0x003b_6cf6, 1.0),
                ok: rgba(0x0012_a36b, 1.0),
                warn: rgba(0x00b9_7d00, 1.0),
                danger: rgba(0x00e5_484d, 1.0),
                idle_dot: rgba(0x009a_a5ba, 1.0),
                badge_bg: rgba(0x003b_6cf6, 0.96),
                badge_fg: rgba(0x00ff_ffff, 1.0),
            }
        }
    }

    struct LayeredSurface {
        screen_dc: HDC,
        mem_dc: HDC,
        bmp: HBITMAP,
        old_obj: windows::Win32::Graphics::Gdi::HGDIOBJ,
        w: i32,
        h: i32,
    }

    impl LayeredSurface {
        fn ensure(slot: &mut Option<Self>, w: i32, h: i32) -> Option<&Self> {
            let w = w.max(1);
            let h = h.max(1);
            if slot.as_ref().is_none_or(|s| s.w != w || s.h != h) {
                *slot = Self::create(w, h);
            }
            slot.as_ref()
        }

        fn create(w: i32, h: i32) -> Option<Self> {
            // SAFETY: Handles are validated and released on failure/Drop.
            unsafe {
                let screen_dc = GetDC(None);
                if screen_dc.0.is_null() {
                    return None;
                }
                let mem_dc = CreateCompatibleDC(Some(screen_dc));
                if mem_dc.0.is_null() {
                    ReleaseDC(None, screen_dc);
                    return None;
                }
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h, // top-down DIB
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits: *mut core::ffi::c_void = null_mut();
                let Ok(bmp) = CreateDIBSection(
                    Some(screen_dc),
                    &raw const bmi,
                    DIB_RGB_COLORS,
                    &raw mut bits,
                    None,
                    0,
                ) else {
                    let _ = DeleteDC(mem_dc);
                    ReleaseDC(None, screen_dc);
                    return None;
                };
                if bmp.is_invalid() || bits.is_null() {
                    if !bmp.is_invalid() {
                        let _ = DeleteObject(bmp.into());
                    }
                    let _ = DeleteDC(mem_dc);
                    ReleaseDC(None, screen_dc);
                    return None;
                }
                let old_obj = SelectObject(mem_dc, bmp.into());
                Some(Self {
                    screen_dc,
                    mem_dc,
                    bmp,
                    old_obj,
                    w,
                    h,
                })
            }
        }
    }

    impl Drop for LayeredSurface {
        fn drop(&mut self) {
            // SAFETY: All handles belong to this surface and are released once.
            unsafe {
                if !self.mem_dc.0.is_null() {
                    SelectObject(self.mem_dc, self.old_obj);
                    if !self.bmp.is_invalid() {
                        let _ = DeleteObject(self.bmp.into());
                    }
                    let _ = DeleteDC(self.mem_dc);
                }
                if !self.screen_dc.0.is_null() {
                    ReleaseDC(None, self.screen_dc);
                }
            }
        }
    }

    struct ToastState {
        title: String,
        detail: String,
        kind: OsdToastKind,
        expires_at: Instant,
        forced: bool,
    }

    struct DetectionState {
        label: String,
        score: f64,
        rect: Option<(i64, i64, i64, i64)>,
        click_point: (i64, i64),
        started_at: Instant,
    }

    struct OsdRuntime {
        hud_hwnd: WinHWND,
        det_hwnd: WinHWND,
        _d2d: ID2D1Factory,
        dwrite: IDWriteFactory,
        rt: ID2D1DCRenderTarget,
        dash_style: Option<ID2D1StrokeStyle>,
        fmt_regular: IDWriteTextFormat,
        fmt_semibold: IDWriteTextFormat,
        fmt_mono: IDWriteTextFormat,
        hud_surface: Option<LayeredSurface>,
        det_surface: Option<LayeredSurface>,

        settings: OsdSettings,
        app_tema: String,
        game_name: String,
        hotkeys: OsdHotkeys,
        on_position_saved: Arc<dyn Fn(i64, i64) + Send + Sync>,

        status: OsdStateUpdate,
        status_received_at: Instant,
        countdown_until: Option<Instant>,
        finish_hold_until: Option<Instant>,
        mouse_pos: (i64, i64),
        main_visible: bool,
        toast: Option<ToastState>,
        detection: Option<DetectionState>,

        hud_visible: bool,
        hud_win_rect: RECT,
        last_dpi: u32,
        alt_hover_unlocked: bool,
        dragging: bool,
        drag_start_cursor: POINT,
        drag_start_pos: (i64, i64),
        drag_moved: bool,
        tick_timer_on: bool,
        alt_timer_on: bool,
        det_timer_on: bool,
    }

    thread_local! {
        static OSD_RT: RefCell<Option<OsdRuntime>> = const { RefCell::new(None) };
        static OSD_INTERACTIVE: Cell<bool> = const { Cell::new(false) };
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn make_text_format(
        dwrite: &IDWriteFactory,
        family: &str,
        size: f32,
        semibold: bool,
    ) -> Option<IDWriteTextFormat> {
        let fam = wide(family);
        let locale = wide("pt-BR");
        let weight = if semibold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        // SAFETY: Valid null-terminated UTF-16 strings passed to DirectWrite.
        let fmt = unsafe {
            dwrite
                .CreateTextFormat(
                    PCWSTR(fam.as_ptr()),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    PCWSTR(locale.as_ptr()),
                )
                .ok()?
        };
        unsafe {
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
        }
        Some(fmt)
    }

    fn measure_layout(
        dwrite: &IDWriteFactory,
        fmt: &IDWriteTextFormat,
        text: &str,
        max_w: f32,
    ) -> Option<(IDWriteTextLayout, f32, f32)> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: `utf16` lives for the duration of the call; DirectWrite copies what it needs.
        let layout = unsafe { dwrite.CreateTextLayout(&utf16, fmt, max_w, 200.0).ok()? };
        let mut metrics = windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS::default();
        unsafe {
            layout.GetMetrics(&raw mut metrics).ok()?;
        }
        Some((
            layout,
            metrics.widthIncludingTrailingWhitespace,
            metrics.height,
        ))
    }

    fn push_layered(hwnd: WinHWND, surf: &LayeredSurface, x: i32, y: i32) {
        let pt_dst = POINT { x, y };
        let size = SIZE {
            cx: surf.w,
            cy: surf.h,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: `surf` owns a valid top-down 32bpp premultiplied BGRA DIB.
        unsafe {
            let _ = UpdateLayeredWindow(
                hwnd,
                Some(surf.screen_dc),
                Some(&raw const pt_dst),
                Some(&raw const size),
                Some(surf.mem_dc),
                Some(&raw const pt_src),
                COLORREF(0),
                Some(&raw const blend),
                ULW_ALPHA,
            );
        }
    }

    fn truncate_chars(s: &str, max_chars: usize) -> String {
        if s.chars().count() <= max_chars {
            s.to_string()
        } else {
            let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
            out.push('…');
            out
        }
    }

    fn state_visuals(
        st: &OsdStateUpdate,
        countdown_rem: Option<f64>,
        dark: bool,
        pal: &OsdPalette,
    ) -> (&'static str, String, D2D1_COLOR_F, bool) {
        if let Some(rem) = countdown_rem {
            let secs = rem.ceil().max(1.0) as u64;
            return (
                "contagem",
                format!("Iniciando em {secs}s"),
                pal.accent,
                true,
            );
        }
        if !st.rodando {
            return ("parado", "Parado".into(), pal.idle_dot, false);
        }
        if st.pausado {
            return ("pausado", "Pausado".into(), pal.warn, false);
        }
        match st.modo.as_str() {
            "gravar" | "gravando" => ("gravando", "Gravando".into(), pal.danger, true),
            "automatico" => ("automatico", "Automático".into(), pal.ok, true),
            "rotina" => ("rotina", "Rotina".into(), pal.ok, true),
            _ => (
                "reproduzir",
                "Reproduzindo".into(),
                if dark { pal.ok } else { rgba(0x0012_a36b, 1.0) },
                true,
            ),
        }
    }

    fn hotkey_hint(st: &OsdStateUpdate, countdown_active: bool, hk: &OsdHotkeys) -> String {
        if countdown_active {
            return format!("{} Cancelar", hk.parar);
        }
        if !st.rodando {
            return format!("{} Gravar · {} Reproduzir", hk.gravar, hk.reproduzir);
        }
        if st.pausado {
            return format!("{} Retomar · {} Parar", hk.pausar, hk.parar);
        }
        if matches!(st.modo.as_str(), "gravar" | "gravando") {
            return format!("{} Parar", hk.parar);
        }
        format!("{} Pausar · {} Parar", hk.pausar, hk.parar)
    }

    fn is_alt_drag_key_down() -> bool {
        // SAFETY: Querying global key state does not alter focus or input queues.
        unsafe {
            (GetAsyncKeyState(i32::from(VK_MENU.0)) < 0)
                && (GetAsyncKeyState(i32::from(VK_TAB.0)) >= 0)
        }
    }

    fn current_virtual_bounds() -> (i64, i64, i64, i64) {
        crate::input::virtual_screen_bounds()
    }

    fn clamp_to_virtual_screen(x: i64, y: i64, w: i64, h: i64) -> (i64, i64) {
        let (vx, vy, vw, vh) = current_virtual_bounds();
        let max_x = (vx + vw - w).max(vx);
        let max_y = (vy + vh - h).max(vy);
        (x.clamp(vx, max_x), y.clamp(vy, max_y))
    }

    impl OsdRuntime {
        fn countdown_remaining(&mut self) -> Option<f64> {
            let target = self.countdown_until?;
            let now = Instant::now();
            if now >= target {
                self.countdown_until = None;
                None
            } else {
                Some((target - now).as_secs_f64())
            }
        }

        fn prune_timers_and_state(&mut self) {
            let now = Instant::now();
            if let Some(ref t) = self.toast
                && now >= t.expires_at
            {
                self.toast = None;
            }
            if let Some(until) = self.finish_hold_until
                && now >= until
            {
                self.finish_hold_until = None;
            }
            if let Some(target) = self.countdown_until
                && now >= target
            {
                self.countdown_until = None;
            }
            if let Some(ref d) = self.detection
                && now.duration_since(d.started_at) >= DETECT_TOTAL_DURATION
            {
                self.detection = None;
            }
        }

        fn live_elapsed(&self) -> f64 {
            if self.status.rodando && !self.status.pausado {
                self.status.segundos + self.status_received_at.elapsed().as_secs_f64()
            } else {
                self.status.segundos
            }
        }

        fn should_show_hud_window(&self) -> bool {
            let has_forced_toast = self.toast.as_ref().is_some_and(|t| t.forced);
            if has_forced_toast {
                return true;
            }
            if !self.settings.ativo {
                return false;
            }
            let has_toast = self.toast.is_some() && self.settings.modo.has_toasts();
            let has_hud_cfg = self.settings.modo.has_hud();
            if !has_hud_cfg && !has_toast {
                return false;
            }
            match self.settings.visibilidade {
                OsdVisibility::Sempre => true,
                OsdVisibility::Executando => {
                    self.status.rodando
                        || self.countdown_until.is_some()
                        || self.finish_hold_until.is_some()
                        || has_toast
                        || self.settings.destravado
                }
                OsdVisibility::SegundoPlano => !self.main_visible || has_toast,
            }
        }

        fn is_interactive(&self) -> bool {
            self.settings.destravado || self.alt_hover_unlocked || self.dragging
        }

        fn sync_ex_style(&self) -> bool {
            let interactive = self.is_interactive();
            OSD_INTERACTIVE.with(|f| f.set(interactive));
            // SAFETY: Updating `WS_EX_TRANSPARENT` on our own popup window handle.
            unsafe {
                let style = GetWindowLongPtrW(self.hud_hwnd, GWL_EXSTYLE);
                let desired = if interactive {
                    style & !(WS_EX_TRANSPARENT.0 as isize)
                } else {
                    style | (WS_EX_TRANSPARENT.0 as isize)
                };
                if desired != style {
                    SetWindowLongPtrW(self.hud_hwnd, GWL_EXSTYLE, desired);
                    return true;
                }
            }
            false
        }

        fn sync_timers(&mut self) {
            let need_tick = self.hud_visible
                && (self.status.rodando
                    || self.countdown_until.is_some()
                    || self.toast.is_some()
                    || self.finish_hold_until.is_some());
            if need_tick != self.tick_timer_on {
                // SAFETY: Setting/killing timer on our own window handle.
                unsafe {
                    if need_tick {
                        SetTimer(Some(self.hud_hwnd), TIMER_TICK, 250, None);
                    } else {
                        let _ = KillTimer(Some(self.hud_hwnd), TIMER_TICK);
                    }
                }
                self.tick_timer_on = need_tick;
            }

            let need_alt = self.hud_visible && !self.settings.destravado;
            if need_alt != self.alt_timer_on {
                unsafe {
                    if need_alt {
                        SetTimer(Some(self.hud_hwnd), TIMER_ALT_POLL, 60, None);
                    } else {
                        let _ = KillTimer(Some(self.hud_hwnd), TIMER_ALT_POLL);
                    }
                }
                self.alt_timer_on = need_alt;
                if !need_alt && self.alt_hover_unlocked && !self.dragging {
                    self.alt_hover_unlocked = false;
                }
            }

            let need_det = self.detection.is_some();
            if need_det != self.det_timer_on {
                unsafe {
                    if need_det {
                        SetTimer(Some(self.det_hwnd), TIMER_DETECT_ANIM, 33, None);
                    } else {
                        let _ = KillTimer(Some(self.det_hwnd), TIMER_DETECT_ANIM);
                    }
                }
                self.det_timer_on = need_det;
            }
        }

        fn render_hud(&mut self) {
            self.prune_timers_and_state();
            if !self.should_show_hud_window() {
                if self.hud_visible {
                    // SAFETY: Hiding our own OSD window.
                    unsafe {
                        let _ = ShowWindow(self.hud_hwnd, SW_HIDE);
                    }
                    self.hud_visible = false;
                    self.alt_hover_unlocked = false;
                    OSD_INTERACTIVE.with(|f| f.set(false));
                }
                self.sync_timers();
                return;
            }

            // SAFETY: Querying DPI of our own window handle.
            let dpi = unsafe { GetDpiForWindow(self.hud_hwnd) }.max(96);
            self.last_dpi = dpi;
            let scale = dpi as f32 / 96.0;

            let dark = self.settings.resolved_dark(&self.app_tema);
            let pal = palette_for(dark, self.settings.opacidade);
            let show_hud_box = self.settings.modo.has_hud();
            let interactive = self.is_interactive();

            let countdown_rem = self.countdown_remaining();
            let toast_active = self
                .toast
                .as_ref()
                .filter(|t| t.forced || (self.settings.ativo && self.settings.modo.has_toasts()));
            let (_st_key, st_label, st_color, st_pulse) =
                state_visuals(&self.status, countdown_rem, dark, &pal);
            let pulse_alpha = if st_pulse {
                let phase = self.status_received_at.elapsed().as_secs_f32() * 4.5;
                0.65 + 0.35 * phase.sin().abs()
            } else {
                1.0
            };

            let pad_outer = 4.0_f32;
            let drag_hint_text = "✥ Arraste para mover";
            let drag_hint_layout = if interactive && show_hud_box {
                measure_layout(&self.dwrite, &self.fmt_semibold, drag_hint_text, 240.0)
            } else {
                None
            };
            let drag_hint_h = drag_hint_layout.as_ref().map_or(0.0, |(_, _, h)| *h + 8.0);
            let drag_hint_gap = if drag_hint_h > 0.0 { 4.0 } else { 0.0 };

            // Measure HUD box contents
            let (hud_w, hud_h, pilula_parts, card_data) = if show_hud_box {
                let elapsed = OsdSettings::format_elapsed(self.live_elapsed());
                let actions_str = format!(
                    "{} {}",
                    self.status.acoes,
                    if self.status.acoes == 1 {
                        "ação"
                    } else {
                        "ações"
                    }
                );
                let hk_str = hotkey_hint(&self.status, countdown_rem.is_some(), &self.hotkeys);
                let game_str = truncate_chars(
                    if self.game_name.trim().is_empty() {
                        "Geral"
                    } else {
                        &self.game_name
                    },
                    22,
                );
                let coord_str = format!("X:{} Y:{}", self.mouse_pos.0, self.mouse_pos.1);

                match self.settings.densidade {
                    OsdDensity::Pilula => {
                        #[derive(Clone)]
                        enum Seg {
                            State(String),
                            Text(String, D2D1_COLOR_F),
                            Mono(String),
                            Kbd(String),
                        }
                        let mut segs: Vec<Seg> = Vec::new();
                        if self.settings.mostrar_estado {
                            segs.push(Seg::State(st_label.clone()));
                        }
                        if self.settings.mostrar_jogo {
                            segs.push(Seg::Text(game_str, pal.soft));
                        }
                        if self.settings.mostrar_metricas {
                            segs.push(Seg::Mono(elapsed));
                            segs.push(Seg::Text(actions_str, pal.soft));
                        }
                        if self.settings.mostrar_coordenadas {
                            segs.push(Seg::Mono(coord_str));
                        }
                        if self.settings.mostrar_atalhos {
                            segs.push(Seg::Kbd(hk_str));
                        }
                        if segs.is_empty() {
                            segs.push(Seg::State("Autoclick".into()));
                        }

                        let sep_layout = measure_layout(&self.dwrite, &self.fmt_regular, "·", 24.0);
                        let sep_w = sep_layout.as_ref().map_or(5.0, |(_, w, _)| *w);
                        let mut items = Vec::with_capacity(segs.len());
                        let mut total_w = 24.0_f32; // left+right padding
                        let mut max_h = 18.0_f32;
                        for (idx, seg) in segs.into_iter().enumerate() {
                            if idx > 0 {
                                total_w += 14.0 + sep_w;
                            }
                            match seg {
                                Seg::State(txt) => {
                                    if let Some((lay, w, h)) = measure_layout(
                                        &self.dwrite,
                                        &self.fmt_semibold,
                                        &txt,
                                        260.0,
                                    ) {
                                        total_w += 14.0 + w; // dot + gap + text
                                        max_h = max_h.max(h);
                                        items.push((0u8, lay, w, h, st_color));
                                    }
                                }
                                Seg::Text(txt, col) => {
                                    if let Some((lay, w, h)) =
                                        measure_layout(&self.dwrite, &self.fmt_regular, &txt, 260.0)
                                    {
                                        total_w += w;
                                        max_h = max_h.max(h);
                                        items.push((1u8, lay, w, h, col));
                                    }
                                }
                                Seg::Mono(txt) => {
                                    if let Some((lay, w, h)) =
                                        measure_layout(&self.dwrite, &self.fmt_mono, &txt, 200.0)
                                    {
                                        total_w += w;
                                        max_h = max_h.max(h);
                                        items.push((1u8, lay, w, h, pal.text));
                                    }
                                }
                                Seg::Kbd(txt) => {
                                    if let Some((lay, w, h)) =
                                        measure_layout(&self.dwrite, &self.fmt_regular, &txt, 300.0)
                                    {
                                        total_w += w + 12.0;
                                        max_h = max_h.max(h + 4.0);
                                        items.push((2u8, lay, w, h, pal.soft));
                                    }
                                }
                            }
                        }
                        let box_h = (max_h + 12.0).max(32.0);
                        (
                            total_w.ceil(),
                            box_h.ceil(),
                            Some((items, sep_layout)),
                            None,
                        )
                    }
                    OsdDensity::Cartao => {
                        let st_lay = if self.settings.mostrar_estado {
                            measure_layout(&self.dwrite, &self.fmt_semibold, &st_label, 220.0)
                        } else {
                            None
                        };
                        let game_lay = if self.settings.mostrar_jogo {
                            measure_layout(&self.dwrite, &self.fmt_regular, &game_str, 180.0)
                        } else {
                            None
                        };
                        let time_lay = if self.settings.mostrar_metricas {
                            measure_layout(&self.dwrite, &self.fmt_mono, &elapsed, 120.0)
                        } else {
                            None
                        };
                        let coord_lay = if self.settings.mostrar_coordenadas {
                            measure_layout(
                                &self.dwrite,
                                &self.fmt_mono,
                                &format!("({}, {})", self.mouse_pos.0, self.mouse_pos.1),
                                150.0,
                            )
                        } else {
                            None
                        };

                        let mut row2_parts = Vec::new();
                        if self.settings.mostrar_metricas {
                            row2_parts.push(actions_str);
                            if self.status.partida > 0 {
                                row2_parts.push(format!("Partida #{}", self.status.partida));
                            } else if let Some(ref et) = self.status.etapa
                                && !et.trim().is_empty()
                            {
                                row2_parts.push(truncate_chars(et, 22));
                            }
                            if let Some(ref ul) = self.status.ultimo
                                && !ul.trim().is_empty()
                            {
                                row2_parts.push(truncate_chars(ul, 28));
                            }
                        }
                        let row2_str = row2_parts.join(" · ");
                        let row2_lay = if row2_str.is_empty() {
                            None
                        } else {
                            measure_layout(&self.dwrite, &self.fmt_regular, &row2_str, 400.0)
                        };

                        let hk_lbl_lay = if self.settings.mostrar_atalhos {
                            measure_layout(&self.dwrite, &self.fmt_regular, "Atalhos", 80.0)
                        } else {
                            None
                        };
                        let hk_val_lay = if self.settings.mostrar_atalhos {
                            measure_layout(&self.dwrite, &self.fmt_semibold, &hk_str, 300.0)
                        } else {
                            None
                        };

                        let left_w = st_lay.as_ref().map_or(0.0, |(_, w, _)| 14.0 + *w)
                            + game_lay.as_ref().map_or(0.0, |(_, w, _)| *w + 18.0);
                        let right_w = time_lay.as_ref().map_or(0.0, |(_, w, _)| *w + 8.0)
                            + coord_lay.as_ref().map_or(0.0, |(_, w, _)| *w + 8.0);
                        let row1_w = left_w + right_w + 16.0;
                        let row2_w = row2_lay.as_ref().map_or(0.0, |(_, w, _)| *w);
                        let row3_w = hk_lbl_lay.as_ref().map_or(0.0, |(_, w, _)| *w + 20.0)
                            + hk_val_lay.as_ref().map_or(0.0, |(_, w, _)| *w);
                        let box_w = row1_w.max(row2_w).max(row3_w).max(230.0) + 28.0;

                        let has_row1 = st_lay.is_some()
                            || game_lay.is_some()
                            || time_lay.is_some()
                            || coord_lay.is_some();
                        let mut box_h = 18.0_f32;
                        if has_row1 {
                            box_h += 20.0;
                        }
                        if row2_lay.is_some() {
                            box_h += 20.0;
                        }
                        if hk_val_lay.is_some() {
                            box_h += 26.0;
                        }
                        (
                            box_w.ceil(),
                            box_h.max(36.0).ceil(),
                            None,
                            Some((
                                st_lay, game_lay, time_lay, coord_lay, row2_lay, hk_lbl_lay,
                                hk_val_lay,
                            )),
                        )
                    }
                }
            } else {
                (0.0, 0.0, None, None)
            };

            // Measure Toast box contents
            let toast_data = toast_active.map(|t| {
                let col = match t.kind {
                    OsdToastKind::Ok => pal.ok,
                    OsdToastKind::Warn => pal.warn,
                    OsdToastKind::Danger => pal.danger,
                    OsdToastKind::Info => pal.accent,
                };
                let t_lay = measure_layout(
                    &self.dwrite,
                    &self.fmt_semibold,
                    &truncate_chars(&t.title, 44),
                    360.0,
                );
                let d_lay = if t.detail.trim().is_empty() {
                    None
                } else {
                    measure_layout(
                        &self.dwrite,
                        &self.fmt_regular,
                        &truncate_chars(&t.detail, 56),
                        380.0,
                    )
                };
                let tw = t_lay
                    .as_ref()
                    .map_or(0.0, |(_, w, _)| *w)
                    .max(d_lay.as_ref().map_or(0.0, |(_, w, _)| *w));
                let th = t_lay.as_ref().map_or(0.0, |(_, _, h)| *h)
                    + d_lay.as_ref().map_or(0.0, |(_, _, h)| *h + 2.0);
                (col, t_lay, d_lay, (tw + 38.0).ceil(), (th + 14.0).ceil())
            });

            let toast_gap = if show_hud_box && toast_data.is_some() {
                6.0
            } else {
                0.0
            };
            let toast_w = toast_data.as_ref().map_or(0.0, |d| d.3);
            let toast_h = toast_data.as_ref().map_or(0.0, |d| d.4);
            let hint_w = drag_hint_layout.as_ref().map_or(0.0, |(_, w, _)| *w + 16.0);

            let total_dip_w = hud_w.max(toast_w).max(hint_w).max(16.0) + pad_outer * 2.0;
            let total_dip_h =
                pad_outer * 2.0 + drag_hint_h + drag_hint_gap + hud_h + toast_gap + toast_h;

            let phys_w = (total_dip_w * scale).ceil() as i32;
            let phys_h = (total_dip_h * scale).ceil() as i32;

            // Keep HUD pinned even when toast flips above near the bottom screen edge.
            let (_vx, vy, _vw, vh) = current_virtual_bounds();
            let toast_above = show_hud_box
                && toast_data.is_some()
                && (self.settings.y
                    + ((pad_outer + drag_hint_h + drag_hint_gap + hud_h + toast_gap + toast_h)
                        * scale) as i64
                    > vy + vh);

            let (win_x, win_y) = clamp_to_virtual_screen(
                self.settings.x,
                if toast_above {
                    self.settings.y - ((toast_h + toast_gap) * scale) as i64
                } else {
                    self.settings.y
                },
                i64::from(phys_w),
                i64::from(phys_h),
            );
            if !self.dragging && !toast_above {
                self.settings.x = win_x;
                self.settings.y = win_y;
            }

            let Some(surf) = LayeredSurface::ensure(&mut self.hud_surface, phys_w, phys_h) else {
                return;
            };
            let bind_rc = RECT {
                left: 0,
                top: 0,
                right: phys_w,
                bottom: phys_h,
            };

            // Draw with Direct2D
            // SAFETY: Valid DC and render target scoped strictly between BeginDraw/EndDraw.
            let draw_ok = unsafe {
                self.rt.SetDpi(dpi as f32, dpi as f32);
                self.rt
                    .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                if self.rt.BindDC(surf.mem_dc, &raw const bind_rc).is_err() {
                    false
                } else {
                    self.rt.BeginDraw();
                    let clear = D2D1_COLOR_F {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.0,
                    };
                    self.rt.Clear(Some(&raw const clear));

                    let mut cur_y = pad_outer;
                    if toast_above && let Some((col, ref t_lay, ref d_lay, tw, th)) = toast_data {
                        Self::draw_toast_box(
                            &self.rt,
                            pad_outer,
                            cur_y,
                            tw,
                            th,
                            col,
                            t_lay.as_ref(),
                            d_lay.as_ref(),
                            &pal,
                        );
                        cur_y += th + toast_gap;
                    }

                    if let Some((ref lay, w, h)) = drag_hint_layout {
                        let hw = w + 14.0;
                        let hh = h + 6.0;
                        let rrect = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: pad_outer,
                                top: cur_y,
                                right: pad_outer + hw,
                                bottom: cur_y + hh,
                            },
                            radiusX: 5.0,
                            radiusY: 5.0,
                        };
                        if let Ok(bg_b) =
                            self.rt.CreateSolidColorBrush(&raw const pal.badge_bg, None)
                        {
                            self.rt.FillRoundedRectangle(&raw const rrect, &bg_b);
                        }
                        if let Ok(fg_b) =
                            self.rt.CreateSolidColorBrush(&raw const pal.badge_fg, None)
                        {
                            self.rt.DrawTextLayout(
                                d2d_pt(pad_outer + 7.0, cur_y + 3.0),
                                lay,
                                &fg_b,
                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                            );
                        }
                        cur_y += hh + drag_hint_gap;
                    }

                    if show_hud_box {
                        let hud_rect = D2D_RECT_F {
                            left: pad_outer,
                            top: cur_y,
                            right: pad_outer + hud_w,
                            bottom: cur_y + hud_h,
                        };
                        let rrect = D2D1_ROUNDED_RECT {
                            rect: hud_rect,
                            radiusX: 8.0,
                            radiusY: 8.0,
                        };
                        if let Ok(bg_b) = self.rt.CreateSolidColorBrush(&raw const pal.bg, None) {
                            self.rt.FillRoundedRectangle(&raw const rrect, &bg_b);
                        }
                        if let Ok(bd_b) = self.rt.CreateSolidColorBrush(&raw const pal.border, None)
                        {
                            self.rt
                                .DrawRoundedRectangle(&raw const rrect, &bd_b, 1.0, None);
                        }

                        if interactive {
                            let outline = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: hud_rect.left - 2.0,
                                    top: hud_rect.top - 2.0,
                                    right: hud_rect.right + 2.0,
                                    bottom: hud_rect.bottom + 2.0,
                                },
                                radiusX: 9.0,
                                radiusY: 9.0,
                            };
                            if let Ok(ac_b) =
                                self.rt.CreateSolidColorBrush(&raw const pal.accent, None)
                            {
                                self.rt.DrawRoundedRectangle(
                                    &raw const outline,
                                    &ac_b,
                                    1.5,
                                    self.dash_style.as_ref(),
                                );
                            }
                        }

                        if let Some((ref items, ref sep_opt)) = pilula_parts {
                            let mid_y = cur_y + hud_h * 0.5;
                            let mut x = pad_outer + 12.0;
                            let sep_w = sep_opt.as_ref().map_or(5.0, |(_, w, _)| *w);
                            for (idx, (kind, lay, w, h, col)) in items.iter().enumerate() {
                                if idx > 0 {
                                    x += 7.0;
                                    if let Some((sl, _, sh)) = sep_opt
                                        && let Ok(mb) = self
                                            .rt
                                            .CreateSolidColorBrush(&raw const pal.muted, None)
                                    {
                                        self.rt.DrawTextLayout(
                                            d2d_pt(x, mid_y - sh * 0.5),
                                            sl,
                                            &mb,
                                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        );
                                    }
                                    x += sep_w + 7.0;
                                }
                                match *kind {
                                    0 => {
                                        let mut dot_col = *col;
                                        dot_col.a *= pulse_alpha;
                                        if let Ok(db) =
                                            self.rt.CreateSolidColorBrush(&raw const dot_col, None)
                                        {
                                            let ellipse =
                                                windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                                                    point: d2d_pt(x + 4.5, mid_y),
                                                    radiusX: 4.2,
                                                    radiusY: 4.2,
                                                };
                                            self.rt.FillEllipse(&raw const ellipse, &db);
                                        }
                                        x += 14.0;
                                        if let Ok(tb) =
                                            self.rt.CreateSolidColorBrush(&raw const *col, None)
                                        {
                                            self.rt.DrawTextLayout(
                                                d2d_pt(x, mid_y - h * 0.5),
                                                lay,
                                                &tb,
                                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                            );
                                        }
                                        x += *w;
                                    }
                                    2 => {
                                        let kw = *w + 12.0;
                                        let kh = (*h + 4.0).max(20.0);
                                        let krr = D2D1_ROUNDED_RECT {
                                            rect: D2D_RECT_F {
                                                left: x,
                                                top: mid_y - kh * 0.5,
                                                right: x + kw,
                                                bottom: mid_y + kh * 0.5,
                                            },
                                            radiusX: 4.0,
                                            radiusY: 4.0,
                                        };
                                        if let Ok(kb) = self
                                            .rt
                                            .CreateSolidColorBrush(&raw const pal.kbd_bg, None)
                                        {
                                            self.rt.FillRoundedRectangle(&raw const krr, &kb);
                                        }
                                        if let Ok(kbd) = self
                                            .rt
                                            .CreateSolidColorBrush(&raw const pal.kbd_border, None)
                                        {
                                            self.rt.DrawRoundedRectangle(
                                                &raw const krr,
                                                &kbd,
                                                1.0,
                                                None,
                                            );
                                        }
                                        if let Ok(tb) =
                                            self.rt.CreateSolidColorBrush(&raw const *col, None)
                                        {
                                            self.rt.DrawTextLayout(
                                                d2d_pt(x + 6.0, mid_y - h * 0.5),
                                                lay,
                                                &tb,
                                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                            );
                                        }
                                        x += kw;
                                    }
                                    _ => {
                                        if let Ok(tb) =
                                            self.rt.CreateSolidColorBrush(&raw const *col, None)
                                        {
                                            self.rt.DrawTextLayout(
                                                d2d_pt(x, mid_y - h * 0.5),
                                                lay,
                                                &tb,
                                                D2D1_DRAW_TEXT_OPTIONS_NONE,
                                            );
                                        }
                                        x += *w;
                                    }
                                }
                            }
                        } else if let Some((
                            ref st_lay,
                            ref game_lay,
                            ref time_lay,
                            ref coord_lay,
                            ref row2_lay,
                            ref hk_lbl_lay,
                            ref hk_val_lay,
                        )) = card_data
                        {
                            // Left 3px status stripe
                            let stripe = D2D_RECT_F {
                                left: hud_rect.left + 1.0,
                                top: hud_rect.top + 6.0,
                                right: hud_rect.left + 4.0,
                                bottom: hud_rect.bottom - 6.0,
                            };
                            if let Ok(sb) = self.rt.CreateSolidColorBrush(&raw const st_color, None)
                            {
                                self.rt.FillRectangle(&raw const stripe, &sb);
                            }

                            let mut ry = cur_y + 9.0;
                            let mut lx = hud_rect.left + 14.0;
                            if st_lay.is_some()
                                || game_lay.is_some()
                                || time_lay.is_some()
                                || coord_lay.is_some()
                            {
                                if let Some((lay, w, h)) = st_lay {
                                    let mut dot_col = st_color;
                                    dot_col.a *= pulse_alpha;
                                    if let Ok(db) =
                                        self.rt.CreateSolidColorBrush(&raw const dot_col, None)
                                    {
                                        let ellipse =
                                            windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                                                point: d2d_pt(lx + 4.5, ry + 8.0),
                                                radiusX: 4.2,
                                                radiusY: 4.2,
                                            };
                                        self.rt.FillEllipse(&raw const ellipse, &db);
                                    }
                                    lx += 14.0;
                                    if let Ok(tb) =
                                        self.rt.CreateSolidColorBrush(&raw const st_color, None)
                                    {
                                        self.rt.DrawTextLayout(
                                            d2d_pt(lx, ry + 8.0 - h * 0.5),
                                            lay,
                                            &tb,
                                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        );
                                    }
                                    lx += *w + 8.0;
                                }
                                if let Some((lay, w, h)) = game_lay {
                                    let bw = *w + 10.0;
                                    let bh = (*h + 4.0).max(18.0);
                                    let brr = D2D1_ROUNDED_RECT {
                                        rect: D2D_RECT_F {
                                            left: lx,
                                            top: ry + 8.0 - bh * 0.5,
                                            right: lx + bw,
                                            bottom: ry + 8.0 + bh * 0.5,
                                        },
                                        radiusX: 4.0,
                                        radiusY: 4.0,
                                    };
                                    if let Ok(kb) =
                                        self.rt.CreateSolidColorBrush(&raw const pal.kbd_bg, None)
                                    {
                                        self.rt.FillRoundedRectangle(&raw const brr, &kb);
                                    }
                                    if let Ok(sb) =
                                        self.rt.CreateSolidColorBrush(&raw const pal.soft, None)
                                    {
                                        self.rt.DrawTextLayout(
                                            d2d_pt(lx + 5.0, ry + 8.0 - h * 0.5),
                                            lay,
                                            &sb,
                                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        );
                                    }
                                }
                                let mut rx = hud_rect.right - 12.0;
                                if let Some((lay, w, h)) = coord_lay {
                                    rx -= *w;
                                    if let Ok(mb) =
                                        self.rt.CreateSolidColorBrush(&raw const pal.muted, None)
                                    {
                                        self.rt.DrawTextLayout(
                                            d2d_pt(rx, ry + 8.0 - h * 0.5),
                                            lay,
                                            &mb,
                                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        );
                                    }
                                    rx -= 8.0;
                                }
                                if let Some((lay, w, h)) = time_lay {
                                    rx -= *w;
                                    if let Ok(tb) =
                                        self.rt.CreateSolidColorBrush(&raw const pal.text, None)
                                    {
                                        self.rt.DrawTextLayout(
                                            d2d_pt(rx, ry + 8.0 - h * 0.5),
                                            lay,
                                            &tb,
                                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                                        );
                                    }
                                }
                                ry += 20.0;
                            }

                            if let Some((lay, _, _)) = row2_lay {
                                if let Ok(sb) =
                                    self.rt.CreateSolidColorBrush(&raw const pal.soft, None)
                                {
                                    self.rt.DrawTextLayout(
                                        d2d_pt(hud_rect.left + 14.0, ry),
                                        lay,
                                        &sb,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                    );
                                }
                                ry += 20.0;
                            }

                            if let Some((vlay, vw, vh)) = hk_val_lay {
                                ry += 2.0;
                                if let Ok(lb) =
                                    self.rt.CreateSolidColorBrush(&raw const pal.border, None)
                                {
                                    self.rt.DrawLine(
                                        d2d_pt(hud_rect.left + 14.0, ry),
                                        d2d_pt(hud_rect.right - 12.0, ry),
                                        &lb,
                                        1.0,
                                        None,
                                    );
                                }
                                ry += 5.0;
                                if let Some((llay, _, lh)) = hk_lbl_lay
                                    && let Ok(mb) =
                                        self.rt.CreateSolidColorBrush(&raw const pal.muted, None)
                                {
                                    self.rt.DrawTextLayout(
                                        d2d_pt(hud_rect.left + 14.0, ry + (vh - lh) * 0.5),
                                        llay,
                                        &mb,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                    );
                                }
                                if let Ok(sb) =
                                    self.rt.CreateSolidColorBrush(&raw const pal.soft, None)
                                {
                                    self.rt.DrawTextLayout(
                                        d2d_pt(hud_rect.right - 12.0 - vw, ry),
                                        vlay,
                                        &sb,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                    );
                                }
                            }
                        }

                        cur_y += hud_h + toast_gap;
                    }

                    if !toast_above && let Some((col, ref t_lay, ref d_lay, tw, th)) = toast_data {
                        Self::draw_toast_box(
                            &self.rt,
                            pad_outer,
                            cur_y,
                            tw,
                            th,
                            col,
                            t_lay.as_ref(),
                            d_lay.as_ref(),
                            &pal,
                        );
                    }

                    self.rt.EndDraw(None, None).is_ok()
                }
            };

            if !draw_ok {
                return;
            }

            push_layered(self.hud_hwnd, surf, win_x as i32, win_y as i32);
            self.hud_win_rect = RECT {
                left: win_x as i32,
                top: win_y as i32,
                right: win_x as i32 + phys_w,
                bottom: win_y as i32 + phys_h,
            };
            let style_changed = self.sync_ex_style();
            let mut flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            if style_changed {
                flags |= SWP_FRAMECHANGED;
            }
            // SAFETY: Show/raise topmost without activating or stealing focus.
            unsafe {
                if !self.hud_visible {
                    let _ = ShowWindow(self.hud_hwnd, SW_SHOWNOACTIVATE);
                    self.hud_visible = true;
                }
                let _ = SetWindowPos(
                    self.hud_hwnd,
                    Some(HWND_TOPMOST),
                    win_x as i32,
                    win_y as i32,
                    0,
                    0,
                    flags,
                );
            }
            self.sync_timers();
        }

        #[allow(clippy::too_many_arguments)]
        unsafe fn draw_toast_box(
            rt: &ID2D1DCRenderTarget,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
            accent: D2D1_COLOR_F,
            t_lay: Option<&(IDWriteTextLayout, f32, f32)>,
            d_lay: Option<&(IDWriteTextLayout, f32, f32)>,
            pal: &OsdPalette,
        ) {
            unsafe {
                let rrect = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x,
                        top: y,
                        right: x + w,
                        bottom: y + h,
                    },
                    radiusX: 8.0,
                    radiusY: 8.0,
                };
                if let Ok(bg_b) = rt.CreateSolidColorBrush(&raw const pal.bg, None) {
                    rt.FillRoundedRectangle(&raw const rrect, &bg_b);
                }
                if let Ok(bd_b) = rt.CreateSolidColorBrush(&raw const accent, None) {
                    rt.DrawRoundedRectangle(&raw const rrect, &bd_b, 1.2, None);
                    let ellipse = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                        point: d2d_pt(x + 13.0, y + h * 0.5),
                        radiusX: 4.0,
                        radiusY: 4.0,
                    };
                    rt.FillEllipse(&raw const ellipse, &bd_b);
                }
                let mut ty = y + 7.0;
                if let Some((lay, _, th)) = t_lay {
                    if let Ok(tb) = rt.CreateSolidColorBrush(&raw const accent, None) {
                        rt.DrawTextLayout(
                            d2d_pt(x + 25.0, ty),
                            lay,
                            &tb,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                        );
                    }
                    ty += *th + 2.0;
                }
                if let Some((lay, _, _)) = d_lay
                    && let Ok(sb) = rt.CreateSolidColorBrush(&raw const pal.soft, None)
                {
                    rt.DrawTextLayout(d2d_pt(x + 25.0, ty), lay, &sb, D2D1_DRAW_TEXT_OPTIONS_NONE);
                }
            }
        }

        fn render_detection(&mut self) {
            let Some(ref det) = self.detection else {
                // SAFETY: Hide detection overlay when inactive.
                unsafe {
                    let _ = ShowWindow(self.det_hwnd, SW_HIDE);
                }
                self.sync_timers();
                return;
            };
            let elapsed_ms = det.started_at.elapsed().as_secs_f32() * 1000.0;
            if elapsed_ms >= DETECT_TOTAL_DURATION.as_millis() as f32 {
                self.detection = None;
                unsafe {
                    let _ = ShowWindow(self.det_hwnd, SW_HIDE);
                }
                self.sync_timers();
                return;
            }

            let (cx, cy) = det.click_point;
            let ripple_r = 32i64;
            let mut min_x = cx - ripple_r;
            let mut min_y = cy - ripple_r;
            let mut max_x = cx + ripple_r;
            let mut max_y = cy + ripple_r;
            if let Some((rx, ry, rw, rh)) = det.rect {
                min_x = min_x.min(rx - 6);
                min_y = min_y.min(ry - 28);
                max_x = max_x.max(rx + rw + 6);
                max_y = max_y.max(ry + rh + 6);
            }
            let win_x = min_x;
            let win_y = min_y;
            let phys_w = (max_x - min_x).clamp(64, 1920) as i32;
            let phys_h = (max_y - min_y).clamp(64, 1080) as i32;

            let Some(surf) = LayeredSurface::ensure(&mut self.det_surface, phys_w, phys_h) else {
                return;
            };
            let bind_rc = RECT {
                left: 0,
                top: 0,
                right: phys_w,
                bottom: phys_h,
            };

            let fade = if elapsed_ms > 1050.0 {
                (1.0 - (elapsed_ms - 1050.0) / 400.0).clamp(0.0, 1.0)
            } else {
                1.0
            };

            let green = rgba(0x003e_cf8e, fade);
            let green_fill = rgba(0x003e_cf8e, 0.14 * fade);
            let label_bg = rgba(0x0010_2a20, 0.94 * fade);
            let label_fg = rgba(0x005e_f2b3, fade);
            let badge_txt = if det.score > 0.0 {
                format!(
                    "{} · {:.0}%",
                    truncate_chars(&det.label, 28),
                    det.score * 100.0
                )
            } else {
                truncate_chars(&det.label, 28)
            };

            // SAFETY: Valid DC and render target scoped strictly between BeginDraw/EndDraw.
            let ok = unsafe {
                self.rt.SetDpi(96.0, 96.0);
                self.rt
                    .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                if self.rt.BindDC(surf.mem_dc, &raw const bind_rc).is_err() {
                    false
                } else {
                    self.rt.BeginDraw();
                    let clear = D2D1_COLOR_F {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.0,
                    };
                    self.rt.Clear(Some(&raw const clear));

                    if let Some((rx, ry, rw, rh)) = det.rect {
                        let lx = (rx - win_x) as f32;
                        let ly = (ry - win_y) as f32;
                        let rrect = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: lx,
                                top: ly,
                                right: lx + rw as f32,
                                bottom: ly + rh as f32,
                            },
                            radiusX: 4.0,
                            radiusY: 4.0,
                        };
                        if let Ok(fb) = self.rt.CreateSolidColorBrush(&raw const green_fill, None) {
                            self.rt.FillRoundedRectangle(&raw const rrect, &fb);
                        }
                        if let Ok(gb) = self.rt.CreateSolidColorBrush(&raw const green, None) {
                            self.rt
                                .DrawRoundedRectangle(&raw const rrect, &gb, 2.0, None);
                        }
                        if let Some((lay, lw, lh)) =
                            measure_layout(&self.dwrite, &self.fmt_semibold, &badge_txt, 320.0)
                        {
                            let by = (ly - lh - 8.0).max(2.0);
                            let brr = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F {
                                    left: lx,
                                    top: by,
                                    right: lx + lw + 12.0,
                                    bottom: by + lh + 4.0,
                                },
                                radiusX: 4.0,
                                radiusY: 4.0,
                            };
                            if let Ok(bb) = self.rt.CreateSolidColorBrush(&raw const label_bg, None)
                            {
                                self.rt.FillRoundedRectangle(&raw const brr, &bb);
                            }
                            if let Ok(gb) = self.rt.CreateSolidColorBrush(&raw const green, None) {
                                self.rt.DrawRoundedRectangle(&raw const brr, &gb, 1.0, None);
                            }
                            if let Ok(fg) = self.rt.CreateSolidColorBrush(&raw const label_fg, None)
                            {
                                self.rt.DrawTextLayout(
                                    d2d_pt(lx + 6.0, by + 2.0),
                                    &lay,
                                    &fg,
                                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                                );
                            }
                        }
                    }

                    // Click ripple
                    if elapsed_ms <= DETECT_RIPPLE_DURATION_MS {
                        let t = (elapsed_ms / DETECT_RIPPLE_DURATION_MS).clamp(0.0, 1.0);
                        let eased = 1.0 - (1.0 - t).powi(3);
                        let radius = 6.0 + eased * 22.0;
                        let r_alpha = (1.0 - t) * fade;
                        let rc = rgba(0x005b_8cff, r_alpha);
                        let rf = rgba(0x005b_8cff, 0.25 * r_alpha);
                        let ellipse = windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: d2d_pt((cx - win_x) as f32, (cy - win_y) as f32),
                            radiusX: radius,
                            radiusY: radius,
                        };
                        if let Ok(fb) = self.rt.CreateSolidColorBrush(&raw const rf, None) {
                            self.rt.FillEllipse(&raw const ellipse, &fb);
                        }
                        if let Ok(sb) = self.rt.CreateSolidColorBrush(&raw const rc, None) {
                            self.rt.DrawEllipse(&raw const ellipse, &sb, 2.5, None);
                        }
                    }

                    self.rt.EndDraw(None, None).is_ok()
                }
            };

            if ok {
                push_layered(self.det_hwnd, surf, win_x as i32, win_y as i32);
                unsafe {
                    let _ = ShowWindow(self.det_hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(
                        self.det_hwnd,
                        Some(HWND_TOPMOST),
                        win_x as i32,
                        win_y as i32,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            }
            self.sync_timers();
        }

        fn apply_msg(&mut self, msg: OsdMsg) {
            match msg {
                OsdMsg::SyncConfig {
                    settings,
                    app_tema,
                    game_name,
                    hotkeys,
                } => {
                    self.settings = settings;
                    self.app_tema = app_tema;
                    self.game_name = game_name;
                    self.hotkeys = hotkeys;
                    if !self.settings.modo.has_detection() {
                        self.detection = None;
                        self.render_detection();
                    }
                    self.render_hud();
                }
                OsdMsg::SetStatus(st) => {
                    let was_running = self.status.rodando;
                    self.status = st;
                    self.status_received_at = Instant::now();
                    if self.status.rodando {
                        self.finish_hold_until = None;
                        if !was_running {
                            self.countdown_until = None;
                        }
                    }
                    self.render_hud();
                }
                OsdMsg::SetFinished { modo, motivo } => {
                    self.status = OsdStateUpdate::default();
                    self.countdown_until = None;
                    self.finish_hold_until = Some(Instant::now() + FINISH_HOLD_DURATION);
                    let title = match modo.as_str() {
                        "gravar" | "gravando" => "Gravação finalizada",
                        "automatico" => "Automático finalizado",
                        "rotina" => "Rotina finalizada",
                        _ => "Reprodução finalizada",
                    };
                    if self.settings.modo.has_toasts() {
                        self.toast = Some(ToastState {
                            title: title.into(),
                            detail: motivo,
                            kind: OsdToastKind::Info,
                            expires_at: Instant::now() + TOAST_DURATION,
                            forced: false,
                        });
                    }
                    self.render_hud();
                }
                OsdMsg::SetCountdown(seconds) => {
                    if seconds > 0.0 {
                        self.countdown_until =
                            Some(Instant::now() + Duration::from_secs_f64(seconds));
                        self.render_hud();
                    }
                }
                OsdMsg::SetMouse { x, y } => {
                    if self.mouse_pos != (x, y) {
                        self.mouse_pos = (x, y);
                        if self.settings.mostrar_coordenadas && self.hud_visible {
                            self.render_hud();
                        }
                    }
                }
                OsdMsg::SetMainVisible(visible) => {
                    if self.main_visible != visible {
                        self.main_visible = visible;
                        self.render_hud();
                    }
                }
                OsdMsg::ShowToast {
                    title,
                    detail,
                    kind,
                    force,
                } => {
                    if force || (self.settings.ativo && self.settings.modo.has_toasts()) {
                        self.toast = Some(ToastState {
                            title,
                            detail,
                            kind,
                            expires_at: Instant::now() + TOAST_DURATION,
                            forced: force,
                        });
                        self.render_hud();
                    }
                }
                OsdMsg::ShowDetection {
                    label,
                    score,
                    rect,
                    click_point,
                    force,
                } => {
                    if force || (self.settings.ativo && self.settings.modo.has_detection()) {
                        self.detection = Some(DetectionState {
                            label,
                            score,
                            rect,
                            click_point,
                            started_at: Instant::now(),
                        });
                        self.render_detection();
                    }
                }
                OsdMsg::ResetPosition => {
                    self.settings.x = 16;
                    self.settings.y = 16;
                    (self.on_position_saved)(16, 16);
                    self.render_hud();
                }
            }
        }
    }

    unsafe extern "system" fn hud_wndproc(
        hwnd: WinHWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR => {
                if OSD_INTERACTIVE.with(Cell::get) {
                    // SAFETY: Standard system cursor handle.
                    unsafe {
                        if let Ok(cur) = LoadCursorW(None, IDC_SIZEALL) {
                            SetCursor(Some(cur));
                        }
                    }
                    return LRESULT(1);
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_LBUTTONDOWN => {
                let start_drag = OSD_RT.with(|cell| {
                    let Ok(mut guard) = cell.try_borrow_mut() else {
                        return false;
                    };
                    if let Some(ref mut rt) = *guard
                        && rt.is_interactive()
                    {
                        let mut pt = POINT::default();
                        unsafe {
                            let _ = GetCursorPos(&raw mut pt);
                        }
                        rt.dragging = true;
                        rt.drag_moved = false;
                        rt.drag_start_cursor = pt;
                        rt.drag_start_pos = (rt.settings.x, rt.settings.y);
                        OSD_INTERACTIVE.with(|f| f.set(true));
                        return true;
                    }
                    false
                });
                if start_drag {
                    // Call `SetCapture` strictly outside `OSD_RT` borrow to avoid re-entrancy.
                    unsafe {
                        SetCapture(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let move_to = OSD_RT.with(|cell| {
                    let Ok(mut guard) = cell.try_borrow_mut() else {
                        return None;
                    };
                    if let Some(ref mut rt) = *guard
                        && rt.dragging
                    {
                        let mut pt = POINT::default();
                        unsafe {
                            let _ = GetCursorPos(&raw mut pt);
                        }
                        let dx = i64::from(pt.x - rt.drag_start_cursor.x);
                        let dy = i64::from(pt.y - rt.drag_start_cursor.y);
                        let w = i64::from(rt.hud_win_rect.right - rt.hud_win_rect.left);
                        let h = i64::from(rt.hud_win_rect.bottom - rt.hud_win_rect.top);
                        let (nx, ny) = clamp_to_virtual_screen(
                            rt.drag_start_pos.0 + dx,
                            rt.drag_start_pos.1 + dy,
                            w,
                            h,
                        );
                        if (nx, ny) != (rt.settings.x, rt.settings.y) {
                            rt.settings.x = nx;
                            rt.settings.y = ny;
                            rt.drag_moved = true;
                            rt.hud_win_rect = RECT {
                                left: nx as i32,
                                top: ny as i32,
                                right: nx as i32 + w as i32,
                                bottom: ny as i32 + h as i32,
                            };
                            return Some((nx as i32, ny as i32));
                        }
                    }
                    None
                });
                if let Some((nx, ny)) = move_to {
                    // `SetWindowPos` can synchronously dispatch `WM_SETCURSOR`.
                    unsafe {
                        let _ = SetWindowPos(
                            hwnd,
                            Some(HWND_TOPMOST),
                            nx,
                            ny,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                let (need_release, save_pos, need_relock) = OSD_RT.with(|cell| {
                    let Ok(mut guard) = cell.try_borrow_mut() else {
                        return (false, None, false);
                    };
                    if let Some(ref mut rt) = *guard
                        && rt.dragging
                    {
                        rt.dragging = false;
                        let release = msg == WM_LBUTTONUP;
                        let saved = if rt.drag_moved {
                            rt.drag_moved = false;
                            Some((rt.settings.x, rt.settings.y, rt.on_position_saved.clone()))
                        } else {
                            None
                        };
                        let relock = !rt.settings.destravado && !is_alt_drag_key_down();
                        return (release, saved, relock);
                    }
                    (false, None, false)
                });
                if need_release {
                    // `ReleaseCapture` synchronously dispatches `WM_CAPTURECHANGED`.
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                }
                if need_relock {
                    OSD_RT.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut()
                            && let Some(ref mut rt) = *guard
                        {
                            rt.alt_hover_unlocked = false;
                            rt.render_hud();
                        }
                    });
                }
                if let Some((x, y, cb)) = save_pos {
                    cb(x, y);
                }
                LRESULT(0)
            }
            WM_TIMER => {
                let id = wparam.0;
                if id == TIMER_TICK {
                    OSD_RT.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut()
                            && let Some(ref mut rt) = *guard
                        {
                            rt.render_hud();
                        }
                    });
                } else if id == TIMER_ALT_POLL {
                    OSD_RT.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut()
                            && let Some(ref mut rt) = *guard
                        {
                            let alt = is_alt_drag_key_down();
                            let mut pt = POINT::default();
                            unsafe {
                                let _ = GetCursorPos(&raw mut pt);
                            }
                            let near = pt.x >= rt.hud_win_rect.left - ALT_HIT_MARGIN_PX
                                && pt.x <= rt.hud_win_rect.right + ALT_HIT_MARGIN_PX
                                && pt.y >= rt.hud_win_rect.top - ALT_HIT_MARGIN_PX
                                && pt.y <= rt.hud_win_rect.bottom + ALT_HIT_MARGIN_PX;
                            let next = (alt && near) || rt.dragging;
                            if next != rt.alt_hover_unlocked {
                                rt.alt_hover_unlocked = next;
                                rt.render_hud();
                            }
                        }
                    });
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }))
        .unwrap_or(LRESULT(0))
    }

    unsafe extern "system" fn det_wndproc(
        hwnd: WinHWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_TIMER if wparam.0 == TIMER_DETECT_ANIM => {
                OSD_RT.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut()
                        && let Some(ref mut rt) = *guard
                    {
                        rt.render_detection();
                    }
                });
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }))
        .unwrap_or(LRESULT(0))
    }

    #[allow(clippy::too_many_arguments)]
    fn run_osd_thread(
        initial_settings: OsdSettings,
        app_tema: String,
        game_name: String,
        hotkeys: OsdHotkeys,
        on_position_saved: Arc<dyn Fn(i64, i64) + Send + Sync>,
        rx: &mpsc::Receiver<OsdMsg>,
        tid_out: &Arc<AtomicU32>,
        ready_tx: &mpsc::Sender<()>,
    ) {
        // SAFETY: Setting up Direct2D/DirectWrite factories and thread-local Win32 windows.
        unsafe {
            tid_out.store(GetCurrentThreadId(), Ordering::SeqCst);

            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let hud_cls = wide("AutoclickOsdHudClass");
            let det_cls = wide("AutoclickOsdDetClass");

            let wc_hud = WNDCLASSW {
                lpfnWndProc: Some(hud_wndproc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(hud_cls.as_ptr()),
                ..Default::default()
            };
            let wc_det = WNDCLASSW {
                lpfnWndProc: Some(det_wndproc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(det_cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&raw const wc_hud);
            RegisterClassW(&raw const wc_det);

            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE;

            let Ok(hud_hwnd) = CreateWindowExW(
                ex_style,
                PCWSTR(hud_cls.as_ptr()),
                PCWSTR(null()),
                WS_POPUP,
                initial_settings.x as i32,
                initial_settings.y as i32,
                10,
                10,
                None,
                None,
                Some(hinst.into()),
                None,
            ) else {
                let _ = ready_tx.send(());
                return;
            };
            let Ok(det_hwnd) = CreateWindowExW(
                ex_style,
                PCWSTR(det_cls.as_ptr()),
                PCWSTR(null()),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                Some(hinst.into()),
                None,
            ) else {
                let _ = DestroyWindow(hud_hwnd);
                let _ = ready_tx.send(());
                return;
            };

            // Exclude both windows from WGC & GDI screen capture (`WDA_EXCLUDEFROMCAPTURE` = 0x11).
            if SetWindowDisplayAffinity(hud_hwnd, WDA_EXCLUDEFROMCAPTURE).is_err() {
                tracing::debug!("WDA_EXCLUDEFROMCAPTURE unavailable for OSD HUD window");
            }
            if SetWindowDisplayAffinity(det_hwnd, WDA_EXCLUDEFROMCAPTURE).is_err() {
                tracing::debug!("WDA_EXCLUDEFROMCAPTURE unavailable for OSD detection window");
            }

            let Ok(d2d) =
                D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
            else {
                let _ = DestroyWindow(hud_hwnd);
                let _ = DestroyWindow(det_hwnd);
                let _ = ready_tx.send(());
                return;
            };
            let Ok(dwrite) = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)
            else {
                let _ = DestroyWindow(hud_hwnd);
                let _ = DestroyWindow(det_hwnd);
                let _ = ready_tx.send(());
                return;
            };

            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                ..Default::default()
            };
            let Ok(rt) = d2d.CreateDCRenderTarget(&raw const props) else {
                let _ = DestroyWindow(hud_hwnd);
                let _ = DestroyWindow(det_hwnd);
                let _ = ready_tx.send(());
                return;
            };

            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                dashStyle: D2D1_DASH_STYLE_DASH,
                ..Default::default()
            };
            let dash_style = d2d.CreateStrokeStyle(&raw const stroke_props, None).ok();

            let (Some(fmt_regular), Some(fmt_semibold), Some(fmt_mono)) = (
                make_text_format(&dwrite, "Segoe UI", 12.0, false),
                make_text_format(&dwrite, "Segoe UI", 12.0, true),
                make_text_format(&dwrite, "Consolas", 12.0, false),
            ) else {
                let _ = DestroyWindow(hud_hwnd);
                let _ = DestroyWindow(det_hwnd);
                let _ = ready_tx.send(());
                return;
            };

            OSD_RT.with(|cell| {
                *cell.borrow_mut() = Some(OsdRuntime {
                    hud_hwnd,
                    det_hwnd,
                    _d2d: d2d,
                    dwrite,
                    rt,
                    dash_style,
                    fmt_regular,
                    fmt_semibold,
                    fmt_mono,
                    hud_surface: None,
                    det_surface: None,
                    settings: initial_settings,
                    app_tema,
                    game_name,
                    hotkeys,
                    on_position_saved,
                    status: OsdStateUpdate::default(),
                    status_received_at: Instant::now(),
                    countdown_until: None,
                    finish_hold_until: None,
                    mouse_pos: (0, 0),
                    main_visible: true,
                    toast: None,
                    detection: None,
                    hud_visible: false,
                    hud_win_rect: RECT::default(),
                    last_dpi: 96,
                    alt_hover_unlocked: false,
                    dragging: false,
                    drag_start_cursor: POINT::default(),
                    drag_start_pos: (16, 16),
                    drag_moved: false,
                    tick_timer_on: false,
                    alt_timer_on: false,
                    det_timer_on: false,
                });
            });

            OSD_RT.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut()
                    && let Some(ref mut rt) = *guard
                {
                    rt.render_hud();
                }
            });

            let _ = ready_tx.send(());

            let mut msg = MSG::default();
            while GetMessageW(&raw mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_APP {
                    while let Ok(m) = rx.try_recv() {
                        OSD_RT.with(|cell| {
                            if let Ok(mut guard) = cell.try_borrow_mut()
                                && let Some(ref mut rt) = *guard
                            {
                                rt.apply_msg(m);
                            }
                        });
                    }
                    continue;
                }
                let _ = TranslateMessage(&raw const msg);
                DispatchMessageW(&raw const msg);
            }

            let rt_opt = OSD_RT.with(|cell| cell.try_borrow_mut().ok().and_then(|mut g| g.take()));
            OSD_INTERACTIVE.with(|f| f.set(false));
            if let Some(rt) = rt_opt {
                let _ = DestroyWindow(rt.hud_hwnd);
                let _ = DestroyWindow(rt.det_hwnd);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{OsdHotkeys, OsdStateUpdate, OsdToastKind};
    use autoclick_domain::osd::OsdSettings;
    use std::sync::Arc;

    pub struct OsdController;

    impl OsdController {
        pub fn spawn(
            _initial_settings: OsdSettings,
            _app_tema: String,
            _game_name: String,
            _hotkeys: OsdHotkeys,
            _on_position_saved: Arc<dyn Fn(i64, i64) + Send + Sync>,
        ) -> Arc<Self> {
            Arc::new(Self)
        }

        pub fn sync_config(
            &self,
            _settings: OsdSettings,
            _app_tema: String,
            _game_name: String,
            _hotkeys: OsdHotkeys,
        ) {
        }

        pub fn set_status(&self, _st: OsdStateUpdate) {}
        pub fn set_finished(&self, _modo: String, _motivo: String) {}
        pub fn set_countdown(&self, _seconds: f64) {}
        pub fn set_mouse(&self, _x: i64, _y: i64) {}
        pub fn set_main_window_visible(&self, _visible: bool) {}
        pub fn show_toast(&self, _title: String, _detail: String, _kind: OsdToastKind) {}
        pub fn test_toast(&self, _title: String, _detail: String, _kind: OsdToastKind) {}
        pub fn show_detection(
            &self,
            _label: String,
            _score: f64,
            _rect: Option<(i64, i64, i64, i64)>,
            _click_point: (i64, i64),
        ) {
        }
        pub fn test_detection(
            &self,
            _label: String,
            _score: f64,
            _rect: Option<(i64, i64, i64, i64)>,
            _click_point: (i64, i64),
        ) {
        }
        pub fn reset_position(&self) {}
        pub fn shutdown(&self) {}
    }
}

pub use imp::OsdController;
