//! Typed Tauri-Specta commands delegating cleanly to `autoclick-application`.

#![allow(clippy::needless_pass_by_value)]

use crate::tray::sync_tray;
use autoclick_application::auto_service::{AutoStartArgs, start_auto};
use autoclick_application::button_service::{
    ButtonsOverview, delete_button_rule, get_button_fields, get_buttons_overview,
    save_button_fields, save_stages, undo_buttons_edit,
};
use autoclick_application::game_service::{
    DetectGameResult, create_game, delete_game, detect_roblox_game, export_game_statistics_csv,
    get_game_statistics, list_all_games, roblox_clues, switch_game, update_game,
};
use autoclick_application::history_service::{clear_all, export_csv, get_history};
use autoclick_application::playback_service::{
    PlaybackStartArgs, play_editor_slice_sync, start_playback,
};
use autoclick_application::ports::{AppEvent, HotkeyConflict, SystemDiagnostics, WindowInfo};
use autoclick_application::recording_service::{
    EditorOp, RecordStartArgs, apply_editor_op, compute_inverse_for_event, create_game_script,
    delete_game_script, duplicate_game_script, generate_rules_from_script, import_game_script,
    list_game_scripts, load_editor_view, recording_adjustments, rename_game_script,
    save_editor_events, start_recording,
};
use autoclick_application::routine_service::{
    get_routine_overview, save_active_routine, start_routine,
};
use autoclick_application::settings_service::{
    SaveConfigResult, get_config, get_diagnostics, list_windows, save_config_batch, test_sound,
};
use autoclick_application::state::AppContext;
use autoclick_application::tools_service::{
    CropResultDto, analyze_and_save_crop, calibrate_saturation, capture_reference_screen,
    save_drag_target_from_point, test_ocr_on_reference, test_vision_on_reference,
};
use autoclick_application::update_service::{UpdateCheckDto, check_updates, install_update};
use autoclick_domain::games::GameProfile;
use autoclick_domain::routine::RoutineMap;
use autoclick_domain::vision_types::LabeledHit;
use autoclick_platform_win::install;
use autoclick_storage::scripts_store::ScriptInfo;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

pub struct DesktopState {
    pub ctx: Arc<AppContext>,
}

static CONFIRM_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();

pub fn init_confirm_path_from_args() {
    let _ = CONFIRM_PATH.get_or_init(|| {
        let mut args = std::env::args().skip(1);
        while let Some(a) = args.next() {
            if a == "--confirmar" {
                return args.next().map(PathBuf::from);
            }
        }
        None
    });
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct RunStatusDto {
    pub running: bool,
    pub paused: bool,
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct RoutineOverviewDto {
    pub rotina_json: String,
    pub problemas: Vec<String>,
    pub previa: Vec<(f64, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct UpdateInfoDto {
    pub versao: String,
    pub servidor: bool,
    pub chave: bool,
    pub reverter: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SaturationResultDto {
    pub limit: Option<f64>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct InverseResultDto {
    pub events_json: String,
    pub message: Option<String>,
}

fn parse_json<T: for<'de> Deserialize<'de>>(raw: &str, ctx_name: &str) -> Result<T, String> {
    serde_json::from_str(raw).map_err(|e| format!("{ctx_name}: JSON inválido ({e})"))
}

// --------------------------------------------------------------------------- //
// Config, hotkeys, diagnostics, windows, sound
// --------------------------------------------------------------------------- //

#[tauri::command]
pub fn get_config_json(state: State<'_, DesktopState>) -> Result<String, String> {
    serde_json::to_string(&get_config(&state.ctx)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_config_json(
    app: AppHandle,
    state: State<'_, DesktopState>,
    updates_json: String,
) -> Result<SaveConfigResult, String> {
    let map: Map<String, Value> = parse_json(&updates_json, "save_config")?;
    let updates: Vec<(String, Value)> = map.into_iter().collect();
    let res = save_config_batch(&state.ctx, updates)?;
    sync_tray(&app, &state.ctx);
    Ok(res)
}

#[tauri::command]
pub fn get_system_diagnostics(state: State<'_, DesktopState>) -> SystemDiagnostics {
    get_diagnostics(&state.ctx)
}

#[tauri::command]
pub fn list_open_windows(state: State<'_, DesktopState>) -> Vec<WindowInfo> {
    list_windows(&state.ctx)
}

#[tauri::command]
pub fn play_test_sound(state: State<'_, DesktopState>, event: String) {
    test_sound(&state.ctx, &event);
}

#[tauri::command]
pub fn list_hotkey_conflicts(state: State<'_, DesktopState>) -> Vec<HotkeyConflict> {
    state
        .ctx
        .hotkey_conflicts
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

// --------------------------------------------------------------------------- //
// Run control
// --------------------------------------------------------------------------- //

#[tauri::command]
pub fn get_app_version(state: State<'_, DesktopState>) -> String {
    state.ctx.app_version.clone()
}

#[tauri::command]
pub fn get_run_status(state: State<'_, DesktopState>) -> RunStatusDto {
    RunStatusDto {
        running: state.ctx.run.running.load(Ordering::SeqCst),
        paused: state.ctx.run.paused.load(Ordering::SeqCst),
        mode: state
            .ctx
            .run
            .active_mode
            .lock()
            .ok()
            .and_then(|g| g.clone()),
    }
}

#[tauri::command]
pub fn toggle_pause(state: State<'_, DesktopState>) -> bool {
    state.ctx.toggle_pause_and_notify()
}

#[tauri::command]
pub fn stop_run(state: State<'_, DesktopState>) {
    state.ctx.run.request_stop();
}

// --------------------------------------------------------------------------- //
// Games
// --------------------------------------------------------------------------- //

#[tauri::command]
pub fn cmd_list_games(state: State<'_, DesktopState>) -> Vec<GameProfile> {
    list_all_games(&state.ctx)
}

#[tauri::command]
pub fn cmd_switch_game(
    state: State<'_, DesktopState>,
    slug: String,
) -> Result<GameProfile, String> {
    switch_game(&state.ctx, &slug)
}

#[tauri::command]
pub fn cmd_create_game(
    state: State<'_, DesktopState>,
    nome: String,
    ids_csv: String,
) -> Result<GameProfile, String> {
    create_game(&state.ctx, &nome, &ids_csv)
}

#[tauri::command]
pub fn cmd_update_game(
    state: State<'_, DesktopState>,
    slug: String,
    nome: String,
    ids_csv: String,
    assinatura_csv: String,
    opcoes_json: Option<String>,
) -> Result<GameProfile, String> {
    let opcoes: Option<Map<String, Value>> = match opcoes_json {
        Some(s) if !s.trim().is_empty() => Some(parse_json(&s, "update_game.opcoes")?),
        _ => None,
    };
    update_game(&state.ctx, &slug, &nome, &ids_csv, &assinatura_csv, opcoes)
}

#[tauri::command]
pub fn cmd_delete_game(state: State<'_, DesktopState>, slug: String) -> Result<bool, String> {
    delete_game(&state.ctx, &slug)
}

#[tauri::command]
pub fn cmd_detect_roblox_game(state: State<'_, DesktopState>) -> DetectGameResult {
    detect_roblox_game(&state.ctx, None)
}

#[tauri::command]
pub fn cmd_roblox_clues() -> String {
    roblox_clues(None)
}

#[tauri::command]
pub fn cmd_get_game_statistics_json(state: State<'_, DesktopState>) -> Result<String, String> {
    serde_json::to_string(&get_game_statistics(&state.ctx)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cmd_export_game_statistics_csv(
    state: State<'_, DesktopState>,
    dest_path: String,
) -> Result<(), String> {
    export_game_statistics_csv(&state.ctx, PathBuf::from(dest_path).as_path())
}

// --------------------------------------------------------------------------- //
// Recording, scripts, editor, playback
// --------------------------------------------------------------------------- //

#[tauri::command]
pub fn cmd_start_recording(
    state: State<'_, DesktopState>,
    args: RecordStartArgs,
) -> Result<(), String> {
    start_recording(&state.ctx, args)
}

#[tauri::command]
pub fn cmd_list_scripts(state: State<'_, DesktopState>) -> Vec<ScriptInfo> {
    list_game_scripts(&state.ctx)
}

#[tauri::command]
pub fn cmd_create_script(state: State<'_, DesktopState>, nome: String) -> Result<String, String> {
    create_game_script(&state.ctx, &nome)
}

#[tauri::command]
pub fn cmd_duplicate_script(
    state: State<'_, DesktopState>,
    nome: String,
) -> Result<Option<String>, String> {
    duplicate_game_script(&state.ctx, &nome)
}

#[tauri::command]
pub fn cmd_rename_script(
    state: State<'_, DesktopState>,
    nome: String,
    novo: String,
) -> Result<String, String> {
    rename_game_script(&state.ctx, &nome, &novo)
}

#[tauri::command]
pub fn cmd_delete_script(state: State<'_, DesktopState>, nome: String) -> Result<bool, String> {
    delete_game_script(&state.ctx, &nome)
}

#[tauri::command]
pub fn cmd_import_script(
    state: State<'_, DesktopState>,
    src_path: String,
) -> Result<String, String> {
    import_game_script(&state.ctx, PathBuf::from(src_path).as_path())
}

#[tauri::command]
pub fn cmd_load_editor_view_json(
    state: State<'_, DesktopState>,
    script: String,
) -> Result<String, String> {
    let view = load_editor_view(&state.ctx, &script)?;
    serde_json::to_string(&view).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cmd_apply_editor_op_json(
    state: State<'_, DesktopState>,
    events_json: String,
    op_json: String,
) -> Result<String, String> {
    let events: Vec<Value> = parse_json(&events_json, "editor_op.events")?;
    let op: EditorOp = parse_json(&op_json, "editor_op.op")?;
    let view = apply_editor_op(&state.ctx, &events, op)?;
    serde_json::to_string(&view).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cmd_save_editor_events(
    state: State<'_, DesktopState>,
    script: String,
    events_json: String,
    cauda: Option<f64>,
) -> Result<Option<String>, String> {
    let events: Vec<Value> = parse_json(&events_json, "save_editor_events")?;
    save_editor_events(&state.ctx, &script, &events, cauda)
}

#[tauri::command]
pub fn cmd_generate_rules_from_script(
    state: State<'_, DesktopState>,
    script: String,
    overwrite: bool,
) -> Result<Vec<String>, String> {
    generate_rules_from_script(&state.ctx, &script, overwrite)
}

#[tauri::command]
pub fn cmd_compute_inverse(
    state: State<'_, DesktopState>,
    events_json: String,
    index: usize,
) -> Result<InverseResultDto, String> {
    let events: Vec<Value> = parse_json(&events_json, "compute_inverse")?;
    let (out, message) = compute_inverse_for_event(&state.ctx, &events, index)?;
    let out_json = serde_json::to_string(&out).map_err(|e| e.to_string())?;
    Ok(InverseResultDto {
        events_json: out_json,
        message,
    })
}

#[tauri::command]
pub fn cmd_recording_adjustments_json(state: State<'_, DesktopState>) -> Result<String, String> {
    serde_json::to_string(&recording_adjustments(&state.ctx)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cmd_start_playback(
    state: State<'_, DesktopState>,
    args: PlaybackStartArgs,
) -> Result<(), String> {
    start_playback(&state.ctx, args)
}

#[tauri::command]
pub async fn cmd_play_editor_slice(
    state: State<'_, DesktopState>,
    events_json: String,
    from: usize,
    to: usize,
) -> Result<(), String> {
    let events: Vec<Value> = parse_json(&events_json, "play_editor_slice")?;
    let ctx = state.ctx.clone();
    tauri::async_runtime::spawn_blocking(move || play_editor_slice_sync(ctx, &events, from, to))
        .await
        .map_err(|e| e.to_string())?
}

// --------------------------------------------------------------------------- //
// Routines & Auto
// --------------------------------------------------------------------------- //

#[tauri::command]
pub fn cmd_get_routine_overview(
    state: State<'_, DesktopState>,
) -> Result<RoutineOverviewDto, String> {
    let ov = get_routine_overview(&state.ctx);
    let rotina_json = serde_json::to_string(&ov.rotina).map_err(|e| e.to_string())?;
    Ok(RoutineOverviewDto {
        rotina_json,
        problemas: ov.problemas,
        previa: ov.previa,
    })
}

#[tauri::command]
pub fn cmd_save_routine(
    state: State<'_, DesktopState>,
    rotina_json: String,
) -> Result<RoutineOverviewDto, String> {
    let rot: RoutineMap = parse_json(&rotina_json, "save_routine")?;
    let ov = save_active_routine(&state.ctx, &rot)?;
    let out_json = serde_json::to_string(&ov.rotina).map_err(|e| e.to_string())?;
    Ok(RoutineOverviewDto {
        rotina_json: out_json,
        problemas: ov.problemas,
        previa: ov.previa,
    })
}

#[tauri::command]
pub fn cmd_start_routine(state: State<'_, DesktopState>) -> Result<(), String> {
    start_routine(&state.ctx)
}

#[tauri::command]
pub fn cmd_start_auto(state: State<'_, DesktopState>, args: AutoStartArgs) -> Result<(), String> {
    start_auto(&state.ctx, args)
}

// --------------------------------------------------------------------------- //
// Buttons
// --------------------------------------------------------------------------- //

#[tauri::command]
pub fn cmd_get_buttons_overview(state: State<'_, DesktopState>) -> ButtonsOverview {
    get_buttons_overview(&state.ctx)
}

#[tauri::command]
pub fn cmd_get_button_fields(
    state: State<'_, DesktopState>,
    name: String,
) -> BTreeMap<String, String> {
    get_button_fields(&state.ctx, &name)
}

#[tauri::command]
pub fn cmd_save_button_fields(
    state: State<'_, DesktopState>,
    name: String,
    fields: BTreeMap<String, String>,
) -> Result<Vec<String>, String> {
    save_button_fields(&state.ctx, &name, &fields)
}

#[tauri::command]
pub fn cmd_delete_button_rule(state: State<'_, DesktopState>, name: String) -> Result<(), String> {
    delete_button_rule(&state.ctx, &name)
}

#[tauri::command]
pub fn cmd_save_stages(
    state: State<'_, DesktopState>,
    stages: Vec<BTreeMap<String, String>>,
) -> Result<Vec<String>, String> {
    save_stages(&state.ctx, &stages)
}

#[tauri::command]
pub fn cmd_undo_buttons_edit(state: State<'_, DesktopState>) -> Result<bool, String> {
    undo_buttons_edit(&state.ctx)
}

// --------------------------------------------------------------------------- //
// Tools (capture preview, crop, vision test, saturation, drag target, OCR)
// --------------------------------------------------------------------------- //

#[tauri::command]
pub fn cmd_capture_reference_screen(
    state: State<'_, DesktopState>,
    window: Option<String>,
) -> Result<String, String> {
    capture_reference_screen(&state.ctx, window.as_deref())
}

#[tauri::command]
pub fn cmd_analyze_and_save_crop(
    state: State<'_, DesktopState>,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
    save_as_button: Option<String>,
) -> Result<CropResultDto, String> {
    analyze_and_save_crop(&state.ctx, (x, y, w, h), save_as_button.as_deref())
}

#[tauri::command]
pub fn cmd_test_vision_on_reference(
    state: State<'_, DesktopState>,
    confidence: f64,
) -> Result<Vec<LabeledHit>, String> {
    test_vision_on_reference(&state.ctx, confidence)
}

#[tauri::command]
pub fn cmd_calibrate_saturation(
    state: State<'_, DesktopState>,
    normal: f64,
    gray: f64,
    hover: Option<f64>,
    button_name: Option<String>,
) -> Result<SaturationResultDto, String> {
    let save_arg = button_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|n| (&*state.ctx, n));
    let (limit, warnings) = calibrate_saturation(normal, gray, hover, save_arg)?;
    Ok(SaturationResultDto { limit, warnings })
}

#[tauri::command]
pub fn cmd_save_drag_target(
    state: State<'_, DesktopState>,
    button_name: String,
    px: i64,
    py: i64,
    ox: i64,
    oy: i64,
) -> Result<String, String> {
    let v = save_drag_target_from_point(&state.ctx, &button_name, (px, py), (ox, oy))?;
    serde_json::to_string(&v).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cmd_test_ocr_on_reference(
    state: State<'_, DesktopState>,
    words_csv: String,
) -> Result<Vec<LabeledHit>, String> {
    test_ocr_on_reference(&state.ctx, &words_csv)
}

// --------------------------------------------------------------------------- //
// History
// --------------------------------------------------------------------------- //

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct HistoryOverviewDto {
    pub agregado: autoclick_domain::history::HistoryAggregate,
    pub sessoes_json: String,
}

#[tauri::command]
pub fn cmd_get_history(
    state: State<'_, DesktopState>,
    days: i64,
) -> Result<HistoryOverviewDto, String> {
    let ov = get_history(&state.ctx, days);
    let sessoes_json = serde_json::to_string(&ov.sessoes).map_err(|e| e.to_string())?;
    Ok(HistoryOverviewDto {
        agregado: ov.agregado,
        sessoes_json,
    })
}

#[tauri::command]
pub fn cmd_export_history_csv(
    state: State<'_, DesktopState>,
    dest_path: String,
) -> Result<usize, String> {
    export_csv(&state.ctx, PathBuf::from(dest_path).as_path())
}

#[tauri::command]
pub fn cmd_clear_history(state: State<'_, DesktopState>) -> Result<(), String> {
    clear_all(&state.ctx)
}

// --------------------------------------------------------------------------- //
// Updates & startup confirmation
// --------------------------------------------------------------------------- //

#[tauri::command]
pub fn cmd_get_update_info(state: State<'_, DesktopState>) -> UpdateInfoDto {
    let reverter = install::arquivo_antigo(&state.ctx.exe_path).exists();
    UpdateInfoDto {
        versao: state.ctx.app_version.clone(),
        servidor: !state.ctx.update_server_url.is_empty(),
        chave: !state.ctx.update_public_key.is_empty(),
        reverter,
    }
}

#[tauri::command]
pub async fn cmd_check_updates(state: State<'_, DesktopState>) -> Result<UpdateCheckDto, String> {
    let ctx = state.ctx.clone();
    tauri::async_runtime::spawn_blocking(move || check_updates(&ctx))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cmd_install_update(
    state: State<'_, DesktopState>,
    offer: UpdateCheckDto,
) -> Result<(), String> {
    let ctx = state.ctx.clone();
    tauri::async_runtime::spawn_blocking(move || install_update(&ctx, &offer))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn cmd_revert_update(state: State<'_, DesktopState>) -> Result<(), String> {
    let antigo = install::arquivo_antigo(&state.ctx.exe_path);
    install::desfazer(&state.ctx.exe_path, &antigo)
}

#[tauri::command]
pub async fn cmd_pick_import_script(
    app: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<Option<String>, String> {
    let picked = app
        .dialog()
        .file()
        .add_filter("Gravação (.json)", &["json"])
        .blocking_pick_file();
    let Some(fp) = picked else {
        return Ok(None);
    };
    let path = fp.into_path().map_err(|e| e.to_string())?;
    let name = import_game_script(&state.ctx, &path)?;
    state
        .ctx
        .emit_log("gravar", format!("✔ Importado: {name}."));
    Ok(Some(name))
}

#[tauri::command]
pub async fn cmd_pick_sound_file(app: AppHandle) -> Option<String> {
    app.dialog()
        .file()
        .add_filter("Som (.wav)", &["wav"])
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok())
        .map(|p| p.display().to_string())
}

#[tauri::command]
pub async fn cmd_export_history_csv_dialog(
    app: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<Option<String>, String> {
    let picked = app
        .dialog()
        .file()
        .add_filter("Planilha (.csv)", &["csv"])
        .set_file_name("historico.csv")
        .blocking_save_file();
    let Some(fp) = picked else {
        return Ok(None);
    };
    let path = fp.into_path().map_err(|e| e.to_string())?;
    export_csv(&state.ctx, &path)?;
    if let Ok(raw) = std::fs::read(&path)
        && !raw.starts_with(&[0xEF, 0xBB, 0xBF])
    {
        let mut with_bom = Vec::with_capacity(3 + raw.len());
        with_bom.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        with_bom.extend_from_slice(&raw);
        let _ = std::fs::write(&path, with_bom);
    }
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub async fn cmd_export_game_statistics_csv_dialog(
    app: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<Option<String>, String> {
    let picked = app
        .dialog()
        .file()
        .add_filter("Planilha (.csv)", &["csv"])
        .set_file_name("estatisticas_jogos.csv")
        .blocking_save_file();
    let Some(fp) = picked else {
        return Ok(None);
    };
    let path = fp.into_path().map_err(|e| e.to_string())?;
    export_game_statistics_csv(&state.ctx, &path)?;
    state.ctx.emit_log(
        "jogos",
        format!("✔ Estatísticas salvas em {}", path.display()),
    );
    if let Ok(raw) = std::fs::read(&path)
        && !raw.starts_with(&[0xEF, 0xBB, 0xBF])
    {
        let mut with_bom = Vec::with_capacity(3 + raw.len());
        with_bom.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        with_bom.extend_from_slice(&raw);
        let _ = std::fs::write(&path, with_bom);
    }
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
pub fn cmd_open_buttons_folder(state: State<'_, DesktopState>) -> Result<(), String> {
    let slug = state.ctx.active_game_slug();
    let dir = state.ctx.game_dir(&slug).join("botoes");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("Não consegui abrir a pasta: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn cmd_test_auto_alert(state: State<'_, DesktopState>) -> String {
    use autoclick_domain::config::{get_bool, get_free_text};
    use autoclick_domain::robustness::{build_webhook_request, redact_secret};
    let cfg = state.ctx.load_config();
    let mut parts = Vec::new();
    if get_bool(&cfg, "notificar_windows", true) {
        state
            .ctx
            .ports
            .notifier
            .notify("Autoclick", "Teste de aviso do modo Automático.");
        parts.push("Windows: ok".to_string());
    }
    let webhook = get_free_text(&cfg, "webhook");
    if !webhook.is_empty() {
        match build_webhook_request(webhook, "Autoclick", "Teste de aviso do modo Automático.")
            .and_then(|req| state.ctx.ports.http.post_json(&req.url, &req.body))
        {
            Ok(_) => parts.push("Webhook: ok".to_string()),
            Err(e) => parts.push(format!("Webhook: falhou ({})", redact_secret(&e, webhook))),
        }
    }
    if parts.is_empty() {
        "Nenhum aviso ligado (Windows ou Webhook).".into()
    } else {
        parts.join(" · ")
    }
}

#[tauri::command]
pub fn cmd_app_ready(state: State<'_, DesktopState>) {
    if let Some(Some(path)) = CONFIRM_PATH.get() {
        let _ = std::fs::write(path, "ok");
    }
    if state.ctx.mouse_coord_enabled.load(Ordering::SeqCst) {
        let pos = state.ctx.ports.input.cursor_pos();
        state
            .ctx
            .events
            .emit(AppEvent::Mouse { x: pos.0, y: pos.1 });
    }
}

#[tauri::command]
pub fn cmd_get_novidades(state: State<'_, DesktopState>) -> Option<String> {
    let p = state.ctx.base_dir.join("config").join("novidades.json");
    let raw = std::fs::read_to_string(&p).ok()?;
    let _ = std::fs::remove_file(&p);
    let v: Value = serde_json::from_str(&raw).ok()?;
    (v.get("versao").and_then(Value::as_str) == Some(state.ctx.app_version.as_str())).then_some(raw)
}
