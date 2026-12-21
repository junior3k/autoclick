#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(
    clippy::large_types_passed_by_value,
    clippy::unreadable_literal,
    clippy::assigning_clones,
    clippy::unused_self,
    clippy::type_complexity,
    clippy::needless_pass_by_value
)]

mod assets;
mod dialogs;
mod state;
mod theme;
mod tray;
mod ui;

use assets::AppAssets;
use autoclick_application::ports::{AppEvent, EventSink};
use autoclick_application::settings_service::apply_hotkeys;
use autoclick_application::state::AppContext;
use autoclick_application::update_service::check_updates;
use autoclick_domain::config::{get_bool, get_hotkey, get_text};
use autoclick_domain::osd::OsdSettings;
use autoclick_platform_win::build_platform_ports;
use autoclick_platform_win::osd::{OsdController, OsdHotkeys, OsdStateUpdate, OsdToastKind};
use gpui_kit::{
    App, AppContext as _, Bounds, QuitMode, Size, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use state::{AppModel, GlobalAppModel, GlobalMouseCoord, MouseCoordState};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;
use theme::apply_theme;
use tracing_subscriber::EnvFilter;
use tray::{TrayCommand, TrayController, is_tray_enabled};
use ui::shell::AppShell;

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const PUBLIC_KEY: &str = env!("AC_CHAVE_PUBLICA");
const SERVER_URL: &str = env!("AC_SERVIDOR_URL");
static ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");

struct GpuiEventSink {
    tray: OnceLock<Arc<TrayController>>,
    osd: OnceLock<Arc<OsdController>>,
    ctx: OnceLock<Arc<AppContext>>,
    tx: async_channel::Sender<AppEvent>,
    last_tray_state: AtomicU8,
    last_osd_paused: AtomicBool,
    last_osd_running: AtomicBool,
}

fn tray_state_code(state: &str) -> u8 {
    match state {
        "reproduzindo" | "automatico" | "rotina" => 1,
        "pausado" => 2,
        "gravando" | "gravar" => 3,
        _ => 0,
    }
}

impl GpuiEventSink {
    fn new(tx: async_channel::Sender<AppEvent>) -> Self {
        Self {
            tray: OnceLock::new(),
            osd: OnceLock::new(),
            ctx: OnceLock::new(),
            tx,
            last_tray_state: AtomicU8::new(u8::MAX),
            last_osd_paused: AtomicBool::new(false),
            last_osd_running: AtomicBool::new(false),
        }
    }

    fn bind_tray(&self, tray: Arc<TrayController>) {
        let _ = self.tray.set(tray);
    }

    fn bind_osd(&self, osd: Arc<OsdController>, ctx: Arc<AppContext>) {
        let _ = self.ctx.set(ctx);
        let _ = self.osd.set(osd);
    }
}

impl EventSink for GpuiEventSink {
    fn emit(&self, event: AppEvent) {
        if let Some(osd) = self.osd.get() {
            match &event {
                AppEvent::Status {
                    modo,
                    rodando,
                    pausado,
                    segundos,
                    partida,
                    acoes,
                    ultimo,
                    etapa,
                    avisos,
                    ..
                } => {
                    let prev_paused = self.last_osd_paused.swap(*pausado, Ordering::Relaxed);
                    let prev_running = self.last_osd_running.swap(*rodando, Ordering::Relaxed);
                    osd.set_status(OsdStateUpdate {
                        modo: modo.clone(),
                        rodando: *rodando,
                        pausado: *pausado,
                        segundos: *segundos,
                        partida: *partida,
                        acoes: *acoes,
                        ultimo: ultimo.clone(),
                        etapa: etapa.clone(),
                        avisos: *avisos,
                    });
                    if *rodando && prev_running && prev_paused != *pausado {
                        if *pausado {
                            osd.show_toast(
                                "Execução pausada".into(),
                                "Pressione o atalho de pausa para retomar".into(),
                                OsdToastKind::Warn,
                            );
                        } else {
                            osd.show_toast(
                                "Execução retomada".into(),
                                modo.clone(),
                                OsdToastKind::Ok,
                            );
                        }
                    } else if *rodando && !prev_running {
                        let label = match modo.as_str() {
                            "gravar" | "gravando" => "Gravação iniciada",
                            "automatico" => "Automático iniciado",
                            "rotina" => "Rotina iniciada",
                            _ => "Reprodução iniciada",
                        };
                        osd.show_toast(
                            label.into(),
                            String::new(),
                            if matches!(modo.as_str(), "gravar" | "gravando") {
                                OsdToastKind::Danger
                            } else {
                                OsdToastKind::Ok
                            },
                        );
                    }
                }
                AppEvent::Finished { modo, motivo } => {
                    self.last_osd_running.store(false, Ordering::Relaxed);
                    self.last_osd_paused.store(false, Ordering::Relaxed);
                    osd.set_finished(modo.clone(), motivo.clone());
                }
                AppEvent::HotkeyTriggered { action } => {
                    if let Some(ctx) = self.ctx.get() {
                        let cfg = ctx.load_config();
                        let hk = get_hotkey(&cfg, action);
                        let (title, kind) = match action.as_str() {
                            "parar" => (format!("{hk} — Parando…"), OsdToastKind::Danger),
                            "pausar" => (format!("{hk} — Pausar / Retomar"), OsdToastKind::Warn),
                            "gravar" => (format!("{hk} — Gravar"), OsdToastKind::Danger),
                            "reproduzir" => (format!("{hk} — Reproduzir"), OsdToastKind::Ok),
                            _ => (format!("{hk} — {action}"), OsdToastKind::Info),
                        };
                        osd.show_toast(title, String::new(), kind);
                    }
                }
                AppEvent::GameChanged { nome, .. } => {
                    if let Some(ctx) = self.ctx.get() {
                        let cfg = ctx.load_config();
                        let osd_cfg = OsdSettings::from_config(&cfg);
                        let app_tema = get_text(&cfg, "tema", "escuro").to_string();
                        let hotkeys = OsdHotkeys {
                            pausar: get_hotkey(&cfg, "pausar").to_string(),
                            parar: get_hotkey(&cfg, "parar").to_string(),
                            gravar: get_hotkey(&cfg, "gravar").to_string(),
                            reproduzir: get_hotkey(&cfg, "reproduzir").to_string(),
                        };
                        osd.sync_config(osd_cfg, app_tema, nome.clone(), hotkeys);
                    }
                    osd.show_toast(
                        format!("Jogo ativo: {nome}"),
                        "Perfil carregado".into(),
                        OsdToastKind::Info,
                    );
                }
                AppEvent::Mouse { x, y } => {
                    if self
                        .ctx
                        .get()
                        .is_some_and(|c| c.osd_coords_enabled.load(Ordering::Relaxed))
                    {
                        osd.set_mouse(*x, *y);
                    }
                }
                AppEvent::Log { line, .. } => {
                    if let Some(secs) = state::parse_wait_seconds(line) {
                        osd.set_countdown(secs);
                    }
                }
                AppEvent::DetectionVisual {
                    label,
                    score,
                    rect,
                    click_point,
                } => {
                    osd.show_detection(label.clone(), *score, *rect, *click_point);
                }
                _ => {}
            }
        }
        if let Some(tray) = self.tray.get() {
            let next_st = match &event {
                AppEvent::Status {
                    modo,
                    pausado,
                    rodando,
                    ..
                } => Some(if !*rodando {
                    "parado"
                } else if *pausado {
                    "pausado"
                } else {
                    modo.as_str()
                }),
                AppEvent::Finished { .. } => Some("parado"),
                _ => None,
            };
            if let Some(tray_st) = next_st {
                let code = tray_state_code(tray_st);
                if self.last_tray_state.swap(code, Ordering::Relaxed) != code {
                    tray.set_state(tray_st);
                }
            }
        }
        let _ = self.tx.send_blocking(event);
    }
}

fn spawn_mouse_watcher(
    ctx: Arc<AppContext>,
    window_visible: Arc<AtomicBool>,
    wake: Arc<(Mutex<bool>, Condvar)>,
) {
    let _ = std::thread::Builder::new()
        .name("autoclick-mouse-coord".into())
        .spawn(move || {
            let mut last = (i64::MIN, i64::MIN);
            loop {
                let active = (window_visible.load(Ordering::Relaxed)
                    && ctx.mouse_coord_enabled.load(Ordering::Relaxed))
                    || ctx.osd_coords_enabled.load(Ordering::Relaxed);
                if !active {
                    let guard = wake
                        .0
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let _ = wake.1.wait_timeout(guard, Duration::from_secs(60));
                    continue;
                }
                let pos = ctx.ports.input.cursor_pos();
                if pos != last {
                    last = pos;
                    ctx.events.emit(AppEvent::Mouse { x: pos.0, y: pos.1 });
                }
                std::thread::sleep(Duration::from_millis(66));
            }
        });
}

fn resolve_base_dir(exe_path: &Path) -> PathBuf {
    exe_path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn parse_confirm_arg() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--confirmar" {
            return args.next().map(PathBuf::from);
        }
    }
    None
}

#[cfg(windows)]
fn extract_native_hwnd(window: &gpui_kit::Window) -> isize {
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(win32) = handle.as_raw()
    {
        return win32.hwnd.get();
    }
    0
}

#[cfg(not(windows))]
fn extract_native_hwnd(_window: &gpui_kit::Window) -> isize {
    0
}

#[cfg(windows)]
pub fn hide_native_hwnd(hwnd_raw: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
    if hwnd_raw != 0 {
        let hwnd = hwnd_raw as windows_sys::Win32::Foundation::HWND;
        // SAFETY: `hwnd` is the live Win32 handle owned by GPUI's window.
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
pub fn hide_native_hwnd(_hwnd_raw: isize) {}

#[cfg(windows)]
pub fn show_native_hwnd(hwnd_raw: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    };
    if hwnd_raw != 0 {
        let hwnd = hwnd_raw as windows_sys::Win32::Foundation::HWND;
        // SAFETY: `hwnd` is the live Win32 handle owned by GPUI's window.
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
pub fn show_native_hwnd(_hwnd_raw: isize) {}

#[cfg(windows)]
fn focus_native_hwnd(window: &gpui_kit::Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(win32) = handle.as_raw()
    {
        let hwnd = win32.hwnd.get() as windows_sys::Win32::Foundation::HWND;
        // SAFETY: `hwnd` is the live Win32 handle owned by GPUI's window.
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
fn focus_native_hwnd(_window: &gpui_kit::Window) {}

fn open_main_window(
    cx: &mut App,
    model_entity: gpui_kit::Entity<AppModel>,
    confirm_path: Option<PathBuf>,
) {
    let bounds = Bounds::centered(None, size(px(960.0), px(640.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(Size {
            width: px(960.0),
            height: px(640.0),
        }),
        is_resizable: true,
        titlebar: Some(TitlebarOptions {
            title: Some("Autoclick inteligente".into()),
            ..Default::default()
        }),
        ..Default::default()
    };

    let model_for_build = model_entity.clone();
    let task = gpui_kit::open_window(options, cx, move |window, cx| {
        let hwnd_raw = extract_native_hwnd(window);
        model_for_build.update(cx, |m, cx| {
            m.main_hwnd.store(hwnd_raw, Ordering::SeqCst);
            m.set_window_visible(true);
            cx.notify();
        });

        let model_close = model_for_build.clone();
        window.on_window_should_close(cx, move |_window, cx| {
            let (tray_on, explicit, ctx_clone, hwnd) = {
                let m = model_close.read(cx);
                (
                    is_tray_enabled(&m.ctx),
                    m.explicit_quit,
                    m.ctx.clone(),
                    m.main_hwnd.load(Ordering::SeqCst),
                )
            };
            if explicit || !tray_on {
                ctx_clone.run.request_stop();
                model_close.update(cx, |m, _| {
                    m.set_window_visible(false);
                    m.osd.shutdown();
                    m.active_window = None;
                    m.main_hwnd.store(0, Ordering::SeqCst);
                });
                cx.quit();
                true
            } else {
                hide_native_hwnd(hwnd);
                model_close.update(cx, |m, cx| {
                    m.set_window_visible(false);
                    cx.notify();
                });
                std::thread::spawn(move || {
                    ctx_clone.ports.notifier.notify(
                        "Enviado para a bandeja",
                        "Para abrir de novo, clique no ícone perto do relógio.",
                    );
                });
                false
            }
        });

        let model_shell = model_for_build.clone();
        cx.new(move |cx| AppShell::new(model_shell, window, cx))
    });

    cx.spawn(async move |cx| {
        if let Ok((handle, _)) = task.await {
            let () = cx.update(|cx| {
                model_entity.update(cx, |m, _| {
                    m.active_window = Some(handle);
                });
                let _ = handle.update(cx, |_, window, _| {
                    window.activate_window();
                    focus_native_hwnd(window);
                });
                if let Some(ref p) = confirm_path {
                    let _ = std::fs::write(p, "ok");
                }
            });
        }
    })
    .detach();
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let confirm_path = parse_confirm_arg();
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("autoclick.exe"));
    let base_dir = resolve_base_dir(&exe_path);
    let _ = autoclick_storage::paths::migrate_legacy_layout(&base_dir);

    let (ev_tx, ev_rx) = async_channel::unbounded::<AppEvent>();
    let (tray_tx, tray_rx) = async_channel::unbounded::<TrayCommand>();

    let sink = Arc::new(GpuiEventSink::new(ev_tx));
    let ctx_slot: Arc<OnceLock<Arc<AppContext>>> = Arc::new(OnceLock::new());
    let ctx_hotkey = ctx_slot.clone();

    let ports = build_platform_ports(
        ICON_PNG,
        Arc::new(move |action: String| {
            let Some(ctx) = ctx_hotkey.get() else {
                return;
            };
            match action.as_str() {
                "parar" => ctx.run.request_stop(),
                "pausar" => {
                    let _ = ctx.toggle_pause_and_notify();
                }
                _ => {}
            }
            ctx.events.emit(AppEvent::HotkeyTriggered { action });
        }),
    );

    let ctx = Arc::new(AppContext::new(
        base_dir,
        exe_path,
        APP_VERSION.to_string(),
        PUBLIC_KEY.to_string(),
        SERVER_URL.to_string(),
        ports,
        sink.clone(),
    ));
    let _ = ctx_slot.set(ctx.clone());

    #[cfg(windows)]
    ctx.vision_pool.set_thread_init(Arc::new(
        autoclick_platform_win::lower_current_thread_priority,
    ));

    let tray = TrayController::spawn(ctx.clone(), tray_tx);
    sink.bind_tray(tray.clone());

    let cfg_osd_init = ctx.load_config();
    let initial_osd = OsdSettings::from_config(&cfg_osd_init);
    let initial_tema_str = get_text(&cfg_osd_init, "tema", "escuro").to_string();
    let initial_game_name = ctx.active_game().nome;
    let initial_hotkeys = OsdHotkeys {
        pausar: get_hotkey(&cfg_osd_init, "pausar").to_string(),
        parar: get_hotkey(&cfg_osd_init, "parar").to_string(),
        gravar: get_hotkey(&cfg_osd_init, "gravar").to_string(),
        reproduzir: get_hotkey(&cfg_osd_init, "reproduzir").to_string(),
    };
    let ctx_osd_pos = ctx.clone();
    let osd = OsdController::spawn(
        initial_osd,
        initial_tema_str,
        initial_game_name,
        initial_hotkeys,
        Arc::new(move |x, y| {
            let _ = autoclick_storage::config_store::update_many(
                &ctx_osd_pos.config_path(),
                vec![
                    ("osd_x".into(), serde_json::json!(x)),
                    ("osd_y".into(), serde_json::json!(y)),
                ],
            );
            ctx_osd_pos.invalidate_config_cache();
        }),
    );
    sink.bind_osd(osd.clone(), ctx.clone());

    let window_visible = Arc::new(AtomicBool::new(true));
    let mouse_wake = Arc::new((Mutex::new(true), Condvar::new()));

    let _ = apply_hotkeys(&ctx);
    spawn_mouse_watcher(ctx.clone(), window_visible.clone(), mouse_wake.clone());
    autoclick_application::game_service::spawn_roblox_watcher(ctx.clone());

    let ctx_app = ctx.clone();
    let tray_app = tray.clone();
    let osd_app = osd.clone();

    gpui_kit::application()
        .with_assets(AppAssets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            gpui_kit::init(cx);
            let _ = cx.text_system().add_fonts(
                assets::INTER_FONTS
                    .iter()
                    .map(|bytes| std::borrow::Cow::Borrowed(*bytes))
                    .collect(),
            );

            let model_entity = cx.new(|_| {
                AppModel::new(
                    ctx_app.clone(),
                    tray_app.clone(),
                    osd_app.clone(),
                    window_visible.clone(),
                    mouse_wake.clone(),
                )
            });
            cx.set_global(GlobalAppModel(model_entity.clone()));
            let mouse_entity = cx.new(|_| MouseCoordState::default());
            cx.set_global(GlobalMouseCoord(mouse_entity.clone()));

            let initial_tema = model_entity.read(cx).tema();
            apply_theme(cx, initial_tema);

            open_main_window(cx, model_entity.clone(), confirm_path.clone());

            if ctx_app.mouse_coord_enabled.load(Ordering::SeqCst) {
                let pos = ctx_app.ports.input.cursor_pos();
                ctx_app.events.emit(AppEvent::Mouse { x: pos.0, y: pos.1 });
            }

            // Optional startup update check (silent unless update found)
            let cfg_start = ctx_app.load_config();
            if get_bool(&cfg_start, "atualizar_ao_abrir", true) {
                let ctx_upd = ctx_app.clone();
                std::thread::spawn(move || {
                    if let Ok(offer) = check_updates(&ctx_upd)
                        && offer.has_update
                    {
                        ctx_upd.emit_log(
                            "atualizador",
                            format!(
                                "⬆ Versão {} disponível (Configurações › Manutenção).",
                                offer.version
                            ),
                        );
                    }
                });
            }

            // Event loop bridge: coalesced backend AppEvent -> AppModel (0 repaints when hidden in tray)
            let model_ev = model_entity.clone();
            let mouse_ev = mouse_entity.clone();
            cx.spawn(async move |cx| {
                while let Ok(first_ev) = ev_rx.recv().await {
                    let mut batch = vec![first_ev];
                    while let Ok(more) = ev_rx.try_recv() {
                        batch.push(more);
                    }
                    let () = cx.update(|cx| {
                        let mut latest_mouse = None;
                        let mut notify_model = false;
                        model_ev.update(cx, |m, cx| {
                            for ev in batch {
                                if let AppEvent::Mouse { x, y } = ev {
                                    latest_mouse = Some((x, y));
                                    m.mouse_coord = Some((x, y));
                                } else if m.handle_app_event(ev, cx) {
                                    notify_model = true;
                                }
                            }
                            if notify_model && m.window_visible.load(Ordering::Relaxed) {
                                cx.notify();
                            }
                        });
                        if let Some(pos) = latest_mouse
                            && window_visible.load(Ordering::Relaxed)
                        {
                            mouse_ev.update(cx, |ms, cx| {
                                if ms.coord != Some(pos) {
                                    ms.coord = Some(pos);
                                    cx.notify();
                                }
                            });
                        }
                    });
                }
            })
            .detach();

            // Tray command bridge
            let model_tray = model_entity.clone();
            cx.spawn(async move |cx| {
                while let Ok(cmd) = tray_rx.recv().await {
                    let () = cx.update(|cx| match cmd {
                        TrayCommand::Show => {
                            let (existing, hwnd) = {
                                let m = model_tray.read(cx);
                                (m.active_window, m.main_hwnd.load(Ordering::SeqCst))
                            };
                            if let Some(handle) = existing {
                                show_native_hwnd(hwnd);
                                model_tray.update(cx, |m, cx| {
                                    m.set_window_visible(true);
                                    cx.notify();
                                });
                                let _ = handle.update(cx, |_, window, _| {
                                    window.activate_window();
                                    focus_native_hwnd(window);
                                });
                            } else {
                                open_main_window(cx, model_tray.clone(), None);
                            }
                        }
                        TrayCommand::ConfigChanged => {
                            model_tray.update(cx, |m, cx| {
                                m.refresh_core(cx);
                                if m.window_visible.load(Ordering::Relaxed) {
                                    cx.notify();
                                }
                            });
                        }
                        TrayCommand::Quit => {
                            model_tray.update(cx, |m, _| {
                                m.explicit_quit = true;
                                m.ctx.run.request_stop();
                                m.osd.shutdown();
                                m.tray.shutdown();
                            });
                            cx.quit();
                        }
                    });
                }
            })
            .detach();

            // Conditional countdown ticker (250ms while waiting, 1000ms idle)
            let model_tick = model_entity;
            cx.spawn(async move |cx| {
                let mut sleep_ms = 1000u64;
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(sleep_ms))
                        .await;
                    let next_ms = cx.update(|cx| {
                        let (visible, has_wait) = {
                            let m = model_tick.read(cx);
                            (
                                m.window_visible.load(Ordering::Relaxed),
                                m.wait_until.is_some(),
                            )
                        };
                        if visible && has_wait {
                            model_tick.update(cx, |m, cx| {
                                if m.wait_remaining_sec().is_none() {
                                    m.wait_until = None;
                                }
                                cx.notify();
                            });
                            250u64
                        } else {
                            1000u64
                        }
                    });
                    sleep_ms = next_ms;
                }
            })
            .detach();
        });
}
