//! Native Windows system tray icon on a dedicated Win32 message-loop thread.

use autoclick_application::playback_service::{PlaybackStartArgs, start_playback};
use autoclick_application::recording_service::{RecordStartArgs, start_recording};
use autoclick_application::state::AppContext;
use autoclick_domain::config::{get_bool, get_hotkey};
use autoclick_storage::config_store::update_many;
use muda::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use serde_json::Value;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use tray_icon::menu::MenuId;
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    Show,
    Quit,
    ConfigChanged,
}

#[must_use]
pub fn status_color(state: &str) -> [u8; 3] {
    match state {
        "reproduzindo" | "automatico" | "rotina" => [0x3e, 0xcf, 0x8e],
        "pausado" => [0xf2, 0xb4, 0x41],
        "gravando" | "gravar" => [0xff, 0x5a, 0x5f],
        _ => [0x8e, 0x98, 0xab],
    }
}

#[must_use]
pub fn status_label(state: &str) -> &'static str {
    match state {
        "reproduzindo" | "reproduzir" | "automatico" | "rotina" => "Reproduzindo",
        "pausado" => "Pausado",
        "gravando" | "gravar" => "Gravando",
        _ => "Parado",
    }
}

#[must_use]
pub fn build_icon_rgba(state: &str) -> Vec<u8> {
    const N: i32 = 32;
    let [r, g, b] = status_color(state);
    let mut px = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 + 0.5 - 16.0, y as f32 + 0.5 - 16.0);
            let d = (dx * dx + dy * dy).sqrt();
            let cov = (15.0 - d).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let (cr, cg, cb) = if d > 12.5 {
                (0x10, 0x14, 0x1c)
            } else {
                let k = ((-dx - dy) / 40.0).clamp(0.0, 0.25);
                let lift = |c: u8| (f32::from(c) + (255.0 - f32::from(c)) * k) as u8;
                (lift(r), lift(g), lift(b))
            };
            let i = ((y * N + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[cr, cg, cb, (cov * 255.0) as u8]);
        }
    }
    px
}

fn make_icon(state: &str) -> Option<Icon> {
    Icon::from_rgba(build_icon_rgba(state), 32, 32).ok()
}

#[must_use]
pub fn is_tray_enabled(ctx: &AppContext) -> bool {
    let cfg = ctx.load_config();
    get_bool(&cfg, "icone_bandeja", true)
}

enum TrayMsg {
    SetState(String),
    SyncConfig,
}

pub struct TrayController {
    tid: AtomicU32,
    tx: Mutex<Option<mpsc::Sender<TrayMsg>>>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

impl TrayController {
    pub fn spawn(ctx: Arc<AppContext>, cmd_tx: async_channel::Sender<TrayCommand>) -> Arc<Self> {
        let (msg_tx, msg_rx) = mpsc::channel::<TrayMsg>();
        let tid = Arc::new(AtomicU32::new(0));
        let tid_bg = tid.clone();

        let (ready_tx, ready_rx) = mpsc::channel::<()>();
        let ctx_bg = ctx.clone();

        let handle = std::thread::Builder::new()
            .name("autoclick-tray".into())
            .spawn(move || {
                run_tray_thread(ctx_bg, cmd_tx, msg_rx, tid_bg, ready_tx);
            })
            .ok();

        let _ = ready_rx.recv();

        Arc::new(Self {
            tid: AtomicU32::new(tid.load(Ordering::SeqCst)),
            tx: Mutex::new(Some(msg_tx)),
            handle: Mutex::new(handle),
        })
    }

    pub fn set_state(&self, state: &str) {
        if let Ok(g) = self.tx.lock()
            && let Some(tx) = g.as_ref()
        {
            let _ = tx.send(TrayMsg::SetState(state.to_string()));
        }
        self.wake_loop();
    }

    pub fn sync_config(&self) {
        if let Ok(g) = self.tx.lock()
            && let Some(tx) = g.as_ref()
        {
            let _ = tx.send(TrayMsg::SyncConfig);
        }
        self.wake_loop();
    }

    #[cfg(windows)]
    fn wake_loop(&self) {
        let tid = self.tid.load(Ordering::SeqCst);
        if tid != 0 {
            // SAFETY: `WM_APP` (0x8000) wakes `GetMessageW` on the tray thread.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                    tid,
                    windows_sys::Win32::UI::WindowsAndMessaging::WM_APP,
                    0,
                    0,
                );
            }
        }
    }

    #[cfg(not(windows))]
    fn wake_loop(&self) {}

    pub fn shutdown(&self) {
        if let Ok(mut g) = self.tx.lock() {
            *g = None;
        }
        #[cfg(windows)]
        {
            let tid = self.tid.load(Ordering::SeqCst);
            if tid != 0 {
                // SAFETY: `WM_QUIT` cleanly terminates the tray Win32 message loop.
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                        tid,
                        windows_sys::Win32::UI::WindowsAndMessaging::WM_QUIT,
                        0,
                        0,
                    );
                }
            }
        }
        if let Ok(mut g) = self.handle.lock()
            && let Some(h) = g.take()
        {
            let _ = h.join();
        }
    }
}

impl Drop for TrayController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_tray_thread(
    ctx: Arc<AppContext>,
    cmd_tx: async_channel::Sender<TrayCommand>,
    msg_rx: mpsc::Receiver<TrayMsg>,
    tid_out: Arc<AtomicU32>,
    ready_tx: mpsc::Sender<()>,
) {
    #[cfg(windows)]
    {
        // SAFETY: `GetCurrentThreadId` returns this thread's Win32 ID.
        tid_out.store(
            unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() },
            Ordering::SeqCst,
        );
    }

    let cfg = ctx.load_config();
    let hk = |q| get_hotkey(&cfg, q).to_string();

    let mostrar = MenuItem::with_id("mostrar", "Mostrar Autoclick", true, None);
    let pausar = MenuItem::with_id(
        "pausar",
        format!("Pausar / continuar\t{}", hk("pausar")),
        true,
        None,
    );
    let reproduzir = MenuItem::with_id(
        "reproduzir",
        format!("Reproduzir\t{}", hk("reproduzir")),
        true,
        None,
    );
    let gravar = MenuItem::with_id("gravar", format!("Gravar\t{}", hk("gravar")), true, None);
    let parar = MenuItem::with_id("parar", format!("Parar tudo\t{}", hk("parar")), true, None);
    let som_volta = CheckMenuItem::with_id(
        "som_volta",
        "Som por volta",
        true,
        get_bool(&cfg, "som_volta", false),
        None,
    );
    let osd_ativo = CheckMenuItem::with_id(
        "osd_ativo",
        "Mostrar OSD",
        true,
        get_bool(&cfg, "osd_ativo", true),
        None,
    );
    let osd_destravado = CheckMenuItem::with_id(
        "osd_destravado",
        "Destravar posição do OSD",
        true,
        get_bool(&cfg, "osd_destravado", false),
        None,
    );
    let sair = MenuItem::with_id("sair", "Sair", true, None);

    let menu = Menu::new();
    let _ = menu.append_items(&[
        &mostrar,
        &PredefinedMenuItem::separator(),
        &pausar,
        &reproduzir,
        &gravar,
        &parar,
        &PredefinedMenuItem::separator(),
        &som_volta,
        &osd_ativo,
        &osd_destravado,
        &PredefinedMenuItem::separator(),
        &sair,
    ]);

    let icon_parado = make_icon("parado");
    let icon_repro = make_icon("reproduzindo");
    let icon_pausado = make_icon("pausado");
    let icon_gravando = make_icon("gravando");
    let mut builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Autoclick · Parado")
        .with_menu_on_left_click(false);
    if let Some(ref ic) = icon_parado {
        builder = builder.with_icon(ic.clone());
    }
    let tray: Option<TrayIcon> = builder.build().ok();
    if let Some(ref t) = tray {
        let _ = t.set_visible(get_bool(&cfg, "icone_bandeja", true));
    }

    let _ = ready_tx.send(());

    let mut last_st = String::from("parado");
    let drain_tray_msgs = |tray: &Option<TrayIcon>, last_st: &mut String| {
        while let Ok(m) = msg_rx.try_recv() {
            match m {
                TrayMsg::SetState(st) => {
                    if *last_st == st {
                        continue;
                    }
                    *last_st = st.clone();
                    if let Some(t) = tray {
                        let ic_opt = match st.as_str() {
                            "reproduzindo" | "automatico" | "rotina" => &icon_repro,
                            "pausado" => &icon_pausado,
                            "gravando" | "gravar" => &icon_gravando,
                            _ => &icon_parado,
                        };
                        if let Some(ic) = ic_opt {
                            let _ = t.set_icon(Some(ic.clone()));
                        }
                        let _ = t.set_tooltip(Some(format!("Autoclick · {}", status_label(&st))));
                    }
                }
                TrayMsg::SyncConfig => {
                    let c = ctx.load_config();
                    if let Some(t) = tray {
                        let _ = t.set_visible(get_bool(&c, "icone_bandeja", true));
                    }
                    som_volta.set_checked(get_bool(&c, "som_volta", false));
                    osd_ativo.set_checked(get_bool(&c, "osd_ativo", true));
                    osd_destravado.set_checked(get_bool(&c, "osd_destravado", false));
                    let h = |q| get_hotkey(&c, q).to_string();
                    pausar.set_text(format!("Pausar / continuar\t{}", h("pausar")));
                    reproduzir.set_text(format!("Reproduzir\t{}", h("reproduzir")));
                    gravar.set_text(format!("Gravar\t{}", h("gravar")));
                    parar.set_text(format!("Parar tudo\t{}", h("parar")));
                }
            }
        }
    };

    let handle_menu_id = |id: &MenuId| match id.as_ref() {
        "mostrar" => {
            let _ = cmd_tx.send_blocking(TrayCommand::Show);
        }
        "pausar" => {
            let _ = ctx.toggle_pause_and_notify();
        }
        "reproduzir" => {
            if ctx.run.running.load(Ordering::SeqCst) {
                if ctx.active_mode().as_deref() != Some("gravar") {
                    ctx.run.request_stop();
                }
            } else {
                let sel = ctx.get_selection();
                if sel.script.is_none() {
                    ctx.emit_log(
                        "tray",
                        "⚠ Escolha um script na página Gravar antes de usar o atalho.",
                    );
                } else {
                    let loop_count = match sel.loop_mode.as_str() {
                        "loop" => 0,
                        "n" => sel.repeat_count.max(1),
                        _ => 1,
                    };
                    if let Err(e) = start_playback(
                        &ctx,
                        PlaybackStartArgs {
                            script: sel.script,
                            velocidade: None,
                            atraso: None,
                            loop_count: Some(loop_count),
                            pausa_loop: None,
                            janela: None,
                            checar_janela: None,
                            teclas: None,
                            auto_detect: Some(false),
                        },
                    ) {
                        ctx.emit_log("tray", format!("⚠ {e}"));
                    }
                }
            }
        }
        "gravar" => {
            if ctx.run.running.load(Ordering::SeqCst) {
                if ctx.active_mode().as_deref() == Some("gravar") {
                    ctx.run.request_stop();
                }
            } else {
                let sel = ctx.get_selection();
                if sel.script.is_none() {
                    ctx.emit_log(
                        "tray",
                        "⚠ Escolha um script na página Gravar antes de usar o atalho.",
                    );
                } else if let Err(e) = start_recording(
                    &ctx,
                    RecordStartArgs {
                        script: sel.script,
                        duracao: None,
                        atraso: None,
                        janela: None,
                        teclado: None,
                        roda: None,
                    },
                ) {
                    ctx.emit_log("tray", format!("⚠ {e}"));
                }
            }
        }
        "parar" => ctx.run.request_stop(),
        "som_volta" => {
            let cur = get_bool(&ctx.load_config(), "som_volta", false);
            let _ = update_many(
                &ctx.config_path(),
                vec![("som_volta".into(), Value::Bool(!cur))],
            );
            ctx.invalidate_config_cache();
            som_volta.set_checked(!cur);
            let _ = cmd_tx.send_blocking(TrayCommand::ConfigChanged);
        }
        "osd_ativo" => {
            let cur = get_bool(&ctx.load_config(), "osd_ativo", true);
            let _ = update_many(
                &ctx.config_path(),
                vec![("osd_ativo".into(), Value::Bool(!cur))],
            );
            ctx.invalidate_config_cache();
            ctx.sync_osd_flags();
            osd_ativo.set_checked(!cur);
            let _ = cmd_tx.send_blocking(TrayCommand::ConfigChanged);
        }
        "osd_destravado" => {
            let cur = get_bool(&ctx.load_config(), "osd_destravado", false);
            let _ = update_many(
                &ctx.config_path(),
                vec![("osd_destravado".into(), Value::Bool(!cur))],
            );
            ctx.invalidate_config_cache();
            osd_destravado.set_checked(!cur);
            let _ = cmd_tx.send_blocking(TrayCommand::ConfigChanged);
        }
        "sair" => {
            ctx.run.request_stop();
            let _ = cmd_tx.send_blocking(TrayCommand::Quit);
        }
        _ => {}
    };

    let mut poll_events = || {
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                let _ = cmd_tx.send_blocking(TrayCommand::Show);
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            handle_menu_id(ev.id());
        }
        drain_tray_msgs(&tray, &mut last_st);
    };

    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, MSG, TranslateMessage,
        };
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        // SAFETY: Standard Win32 message loop for tray window + `WM_APP`/`WM_QUIT` wakeups.
        while unsafe { GetMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
            unsafe {
                TranslateMessage(&raw const msg);
                DispatchMessageW(&raw const msg);
            }
            poll_events();
        }
    }
    let _ = tray;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_labels_and_colors_cover_all_states() {
        assert_eq!(status_label("parado"), "Parado");
        assert_eq!(status_label("gravando"), "Gravando");
        assert_eq!(status_label("reproduzindo"), "Reproduzindo");
        assert_eq!(status_label("automatico"), "Reproduzindo");
        assert_eq!(status_label("rotina"), "Reproduzindo");
        assert_eq!(status_label("pausado"), "Pausado");
        assert_ne!(status_color("parado"), status_color("gravando"));
        assert_ne!(status_color("reproduzindo"), status_color("pausado"));
    }

    #[test]
    fn build_icon_rgba_produces_valid_non_empty_pixels() {
        let rgba = build_icon_rgba("automatico");
        assert!(!rgba.is_empty());
        assert_eq!(rgba.len() % 4, 0);
        assert!(rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
    }
}
