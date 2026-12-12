//! System tray icon with live status color, quick menu, and close-to-tray support.

use autoclick_application::playback_service::{PlaybackStartArgs, start_playback};
use autoclick_application::recording_service::{RecordStartArgs, start_recording};
use autoclick_application::state::AppContext;
use autoclick_domain::config::{get_bool, get_hotkey};
use autoclick_storage::config_store::update_many;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

const TRAY_ID: &str = "autoclick";

struct TrayItems {
    som_volta: CheckMenuItem<Wry>,
}

static TRAY_ITEMS: Mutex<Option<TrayItems>> = Mutex::new(None);

fn status_color(state: &str) -> [u8; 3] {
    match state {
        "reproduzindo" | "automatico" | "rotina" => [0x3e, 0xcf, 0x8e],
        "pausado" => [0xf2, 0xb4, 0x41],
        "gravando" | "gravar" => [0xff, 0x5a, 0x5f],
        _ => [0x8e, 0x98, 0xab],
    }
}

fn status_label(state: &str) -> &'static str {
    match state {
        "reproduzindo" => "Reproduzindo",
        "automatico" => "Automático",
        "rotina" => "Rotina",
        "pausado" => "Pausado",
        "gravando" | "gravar" => "Gravando",
        _ => "Parado",
    }
}

fn build_icon(state: &str) -> Image<'static> {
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
    Image::new_owned(px, N as u32, N as u32)
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

#[must_use]
pub fn is_tray_enabled(ctx: &AppContext) -> bool {
    let cfg = ctx.load_config();
    get_bool(&cfg, "icone_bandeja", true)
}

pub fn create_tray(app: &AppHandle, ctx: &Arc<AppContext>) -> tauri::Result<()> {
    let cfg = ctx.load_config();
    let hk = |q| get_hotkey(&cfg, q).to_string();
    let mostrar = MenuItem::with_id(app, "mostrar", "Mostrar Autoclick", true, None::<&str>)?;
    let pausar = MenuItem::with_id(
        app,
        "pausar",
        format!("Pausar / continuar\t{}", hk("pausar")),
        true,
        None::<&str>,
    )?;
    let reproduzir = MenuItem::with_id(
        app,
        "reproduzir",
        format!("Reproduzir\t{}", hk("reproduzir")),
        true,
        None::<&str>,
    )?;
    let gravar = MenuItem::with_id(
        app,
        "gravar",
        format!("Gravar\t{}", hk("gravar")),
        true,
        None::<&str>,
    )?;
    let parar = MenuItem::with_id(
        app,
        "parar",
        format!("Parar tudo\t{}", hk("parar")),
        true,
        None::<&str>,
    )?;
    let som = CheckMenuItem::with_id(
        app,
        "som_volta",
        "Som por volta",
        true,
        get_bool(&cfg, "som_volta", false),
        None::<&str>,
    )?;
    let sair = MenuItem::with_id(app, "sair", "Sair", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &mostrar,
            &PredefinedMenuItem::separator(app)?,
            &pausar,
            &reproduzir,
            &gravar,
            &parar,
            &PredefinedMenuItem::separator(app)?,
            &som,
            &PredefinedMenuItem::separator(app)?,
            &sair,
        ],
    )?;
    if let Ok(mut g) = TRAY_ITEMS.lock() {
        *g = Some(TrayItems { som_volta: som });
    }

    let ctx_menu = ctx.clone();
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(build_icon("parado"))
        .tooltip("Autoclick · Parado")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, ev| match ev.id().as_ref() {
            "mostrar" => show_main_window(app),
            "pausar" => {
                let _ = ctx_menu.toggle_pause_and_notify();
            }
            "reproduzir" => {
                if ctx_menu
                    .run
                    .running
                    .load(std::sync::atomic::Ordering::SeqCst)
                {
                    ctx_menu.run.request_stop();
                } else if let Err(e) = start_playback(
                    &ctx_menu,
                    PlaybackStartArgs {
                        script: None,
                        velocidade: None,
                        atraso: None,
                        loop_count: None,
                        pausa_loop: None,
                        janela: None,
                        checar_janela: None,
                        teclas: None,
                        auto_detect: None,
                    },
                ) {
                    ctx_menu.emit_log("tray", format!("⚠ {e}"));
                }
            }
            "gravar" => {
                if ctx_menu
                    .run
                    .running
                    .load(std::sync::atomic::Ordering::SeqCst)
                {
                    ctx_menu.run.request_stop();
                } else if let Err(e) = start_recording(
                    &ctx_menu,
                    RecordStartArgs {
                        script: None,
                        duracao: None,
                        atraso: None,
                        janela: None,
                        teclado: None,
                        roda: None,
                    },
                ) {
                    ctx_menu.emit_log("tray", format!("⚠ {e}"));
                }
            }
            "parar" => ctx_menu.run.request_stop(),
            "som_volta" => {
                let cur = get_bool(&ctx_menu.load_config(), "som_volta", false);
                let _ = update_many(
                    &ctx_menu.config_path(),
                    vec![("som_volta".into(), Value::Bool(!cur))],
                );
                sync_tray(app, &ctx_menu);
            }
            "sair" => {
                ctx_menu.run.request_stop();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    sync_tray(app, ctx);
    Ok(())
}

pub fn sync_tray(app: &AppHandle, ctx: &AppContext) {
    let cfg = ctx.load_config();
    if let Some(t) = app.tray_by_id(TRAY_ID) {
        let _ = t.set_visible(get_bool(&cfg, "icone_bandeja", true));
    }
    if let Ok(g) = TRAY_ITEMS.lock()
        && let Some(items) = g.as_ref()
    {
        let _ = items
            .som_volta
            .set_checked(get_bool(&cfg, "som_volta", false));
    }
}

pub fn set_tray_state(app: &AppHandle, state: &str) {
    if let Some(t) = app.tray_by_id(TRAY_ID) {
        let _ = t.set_icon(Some(build_icon(state)));
        let _ = t.set_tooltip(Some(format!("Autoclick · {}", status_label(state))));
    }
}
