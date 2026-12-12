#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod tray;

use autoclick_application::ports::{AppEvent, EventSink};
use autoclick_application::settings_service::apply_hotkeys;
use autoclick_application::state::AppContext;
use autoclick_platform_win::build_platform_ports;
use commands::DesktopState;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tauri::http::Response;
use tauri::{AppHandle, Emitter, WindowEvent};
use tracing_subscriber::EnvFilter;

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const PUBLIC_KEY: &str = env!("AC_CHAVE_PUBLICA");
const SERVER_URL: &str = env!("AC_SERVIDOR_URL");
static ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");

struct TauriEventSink {
    app: OnceLock<AppHandle>,
}

impl TauriEventSink {
    fn new() -> Self {
        Self {
            app: OnceLock::new(),
        }
    }

    fn bind(&self, handle: AppHandle) {
        let _ = self.app.set(handle);
    }
}

impl EventSink for TauriEventSink {
    fn emit(&self, event: AppEvent) {
        if let Some(app) = self.app.get() {
            if let AppEvent::Status {
                modo,
                pausado,
                rodando,
                ..
            } = &event
            {
                let tray_st = if !*rodando {
                    "parado"
                } else if *pausado {
                    "pausado"
                } else {
                    modo.as_str()
                };
                tray::set_tray_state(app, tray_st);
            } else if matches!(event, AppEvent::Finished { .. }) {
                tray::set_tray_state(app, "parado");
            }
            let _ = app.emit("app-event", event);
        }
    }
}

fn resolve_base_dir(exe_path: &Path) -> PathBuf {
    exe_path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new().commands(tauri_specta::collect_commands![
        commands::get_config_json,
        commands::save_config_json,
        commands::get_system_diagnostics,
        commands::list_open_windows,
        commands::play_test_sound,
        commands::list_hotkey_conflicts,
        commands::get_app_version,
        commands::get_run_status,
        commands::toggle_pause,
        commands::stop_run,
        commands::cmd_list_games,
        commands::cmd_switch_game,
        commands::cmd_create_game,
        commands::cmd_update_game,
        commands::cmd_delete_game,
        commands::cmd_detect_roblox_game,
        commands::cmd_roblox_clues,
        commands::cmd_get_game_statistics_json,
        commands::cmd_export_game_statistics_csv,
        commands::cmd_start_recording,
        commands::cmd_list_scripts,
        commands::cmd_create_script,
        commands::cmd_duplicate_script,
        commands::cmd_rename_script,
        commands::cmd_delete_script,
        commands::cmd_import_script,
        commands::cmd_load_editor_view_json,
        commands::cmd_apply_editor_op_json,
        commands::cmd_save_editor_events,
        commands::cmd_generate_rules_from_script,
        commands::cmd_compute_inverse,
        commands::cmd_recording_adjustments_json,
        commands::cmd_start_playback,
        commands::cmd_play_editor_slice,
        commands::cmd_get_routine_overview,
        commands::cmd_save_routine,
        commands::cmd_start_routine,
        commands::cmd_start_auto,
        commands::cmd_get_buttons_overview,
        commands::cmd_get_button_fields,
        commands::cmd_save_button_fields,
        commands::cmd_delete_button_rule,
        commands::cmd_save_stages,
        commands::cmd_undo_buttons_edit,
        commands::cmd_capture_reference_screen,
        commands::cmd_analyze_and_save_crop,
        commands::cmd_test_vision_on_reference,
        commands::cmd_calibrate_saturation,
        commands::cmd_save_drag_target,
        commands::cmd_test_ocr_on_reference,
        commands::cmd_get_history,
        commands::cmd_export_history_csv,
        commands::cmd_clear_history,
        commands::cmd_get_update_info,
        commands::cmd_check_updates,
        commands::cmd_install_update,
        commands::cmd_app_ready,
        commands::cmd_get_novidades,
    ])
}

fn handle_preview_protocol(ctx: &AppContext, uri_path: &str) -> Response<Vec<u8>> {
    let trimmed = uri_path.trim_start_matches('/');
    if trimmed.starts_with("live/") {
        if let Ok(g) = ctx.last_preview_png.lock()
            && let Some(bytes) = g.as_ref()
        {
            return Response::builder()
                .status(200)
                .header("Content-Type", "image/png")
                .header("Cache-Control", "no-store")
                .body(bytes.clone())
                .unwrap_or_default();
        }
        return Response::builder()
            .status(404)
            .body(vec![])
            .unwrap_or_default();
    }

    if let Some(rel) = trimmed.strip_prefix("file/") {
        let Ok(base_canon) = std::fs::canonicalize(&ctx.base_dir) else {
            return Response::builder()
                .status(404)
                .body(vec![])
                .unwrap_or_default();
        };
        let candidate = base_canon.join(rel);
        if let Ok(canon) = std::fs::canonicalize(&candidate)
            && canon.starts_with(&base_canon)
            && canon
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png"))
            && let Ok(bytes) = std::fs::read(&canon)
        {
            return Response::builder()
                .status(200)
                .header("Content-Type", "image/png")
                .body(bytes)
                .unwrap_or_default();
        }
        return Response::builder()
            .status(403)
            .body(vec![])
            .unwrap_or_default();
    }

    Response::builder()
        .status(404)
        .body(vec![])
        .unwrap_or_default()
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    commands::init_confirm_path_from_args();

    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("autoclick.exe"));
    let base_dir = resolve_base_dir(&exe_path);
    let sink = Arc::new(TauriEventSink::new());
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
                    let _ = ctx.run.toggle_pause();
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

    let builder = specta_builder();
    let ctx_proto = ctx.clone();
    let ctx_setup = ctx.clone();
    let ctx_close = ctx.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(DesktopState { ctx: ctx.clone() })
        .invoke_handler(builder.invoke_handler())
        .register_uri_scheme_protocol("preview", move |_ctx, req| {
            handle_preview_protocol(&ctx_proto, req.uri().path())
        })
        .setup(move |app| {
            sink.bind(app.handle().clone());
            let _ = apply_hotkeys(&ctx_setup);
            tray::create_tray(app.handle(), &ctx_setup)?;
            Ok(())
        })
        .on_window_event(move |win, ev| {
            if let WindowEvent::CloseRequested { api, .. } = ev
                && tray::is_tray_enabled(&ctx_close)
            {
                api.prevent_close();
                let _ = win.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("erro ao iniciar aplicação Tauri");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_ts_bindings() {
        let out_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/src/lib/bindings.ts");
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        specta_builder()
            .dangerously_cast_bigints_to_number()
            .export(specta_typescript::Typescript::default(), &out_path)
            .expect("failed to export TypeScript bindings");
        assert!(out_path.is_file());
    }
}
