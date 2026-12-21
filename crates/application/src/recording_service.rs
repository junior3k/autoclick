//! Recording service (100% passive, zero vision overhead) and script/editor management.

use crate::ports::AppEvent;
use crate::state::AppContext;
use autoclick_domain::config::{get_bool, get_free_text, get_hotkey, get_number};
use autoclick_domain::history::SessionRecord;
use autoclick_domain::hotkey::parse_combo;
use autoclick_domain::py::{as_f64, fmt_g, round_n};
use autoclick_domain::recording::{
    RecordParams, RecordingInput, delete_events, duplicate_events, edit_event, editor_view,
    insert_events, insert_marker, inverse_event, merge_rules_from_events, parse_opposites,
    set_event_time, set_wait_before, shorten_waits,
};
use autoclick_domain::rules::Anchor;
use autoclick_domain::vision_types::Region;
use autoclick_storage::atomic::write_atomic_json;
use autoclick_storage::buttons_store::{list_png_names, load_buttons_raw, save_buttons_raw};
use autoclick_storage::history_store::{append_session, history_file_path};
use autoclick_storage::scripts_store::{
    ScriptInfo, create_backup, create_script, delete_script, duplicate_script, import_script,
    import_scripts, list_scripts, load_recording, rename_script, save_recording, script_path,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use specta::Type;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct RecordStartArgs {
    pub script: Option<String>,
    pub duracao: Option<f64>,
    pub atraso: Option<f64>,
    pub janela: Option<String>,
    pub teclado: Option<bool>,
    pub roda: Option<bool>,
}

struct PassiveRecordingInput {
    ctx: Arc<AppContext>,
    t_epoch: Instant,
    stop_mods: BTreeSet<i64>,
    prev_keys: Vec<(i64, bool)>,
    event_count: i64,
    last_status_at: Instant,
}

impl PassiveRecordingInput {
    fn new(ctx: Arc<AppContext>) -> Self {
        let cfg = ctx.load_config();
        let stop_key = get_hotkey(&cfg, "parar");
        let mut stop_mods = BTreeSet::new();
        if let Some(combo) = parse_combo(stop_key) {
            if combo.ctrl {
                stop_mods.insert(0x11);
                stop_mods.insert(0xA2);
                stop_mods.insert(0xA3);
            }
            if combo.alt {
                stop_mods.insert(0x12);
                stop_mods.insert(0xA4);
                stop_mods.insert(0xA5);
            }
            if combo.shift {
                stop_mods.insert(0x10);
                stop_mods.insert(0xA0);
                stop_mods.insert(0xA1);
            }
        }
        let mut vks: Vec<i64> = Vec::with_capacity(120);
        vks.extend([0x08, 0x09, 0x0D, 0x13, 0x14, 0x1B]);
        vks.extend(0x20..0x29);
        vks.extend([0x2C, 0x2D, 0x2E]);
        vks.extend(0x30..0x3A);
        vks.extend(0x41..0x5B);
        vks.extend([0x5B, 0x5C]);
        vks.extend(0x60..0x88);
        vks.extend([0x90, 0x91]);
        vks.extend(0xA0..0xA6);
        vks.extend(0xBA..0xC1);
        vks.extend(0xDB..0xE0);
        vks.push(0xE2);
        let mut states = vec![false; vks.len()];
        ctx.ports.input.poll_key_states(&vks, &mut states);
        let prev_keys = vks.into_iter().zip(states).collect();
        Self {
            ctx,
            t_epoch: Instant::now(),
            stop_mods,
            prev_keys,
            event_count: 0,
            last_status_at: Instant::now(),
        }
    }
}

impl RecordingInput for PassiveRecordingInput {
    fn now(&mut self) -> f64 {
        self.t_epoch.elapsed().as_secs_f64()
    }

    fn sleep(&mut self, seconds: f64) {
        if seconds > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(seconds));
        }
    }

    fn stop_requested(&mut self) -> bool {
        self.ctx
            .run
            .stop_requested
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    fn mouse_button_down(&mut self, right: bool) -> bool {
        self.ctx.ports.input.mouse_button_down(right)
    }

    fn cursor_pos(&mut self) -> (i64, i64) {
        self.ctx.ports.input.cursor_pos()
    }

    fn window_title_at(&mut self, x: i64, y: i64) -> Option<String> {
        self.ctx.ports.window.window_title_at(x, y)
    }

    fn active_window_title(&mut self) -> Option<String> {
        self.ctx.ports.window.active_window_title()
    }

    fn window_rect(&mut self, title: Option<&str>) -> Option<Region> {
        self.ctx.ports.window.window_rect(title)
    }

    fn poll_keys(&mut self, _now: f64) -> Vec<(bool, i64)> {
        let mut vks_buf: Vec<i64> = Vec::with_capacity(self.prev_keys.len());
        vks_buf.extend(self.prev_keys.iter().map(|(vk, _)| *vk));
        let mut states = vec![false; vks_buf.len()];
        self.ctx.ports.input.poll_key_states(&vks_buf, &mut states);
        let mut changed = Vec::new();
        for ((vk, was_down), down) in self.prev_keys.iter_mut().zip(states) {
            if down != *was_down {
                *was_down = down;
                changed.push((down, *vk));
            }
        }
        changed
    }

    fn pressed_keys(&mut self) -> Vec<i64> {
        self.ctx.ports.input.pressed_keys()
    }

    fn key_name(&mut self, vk: i64) -> String {
        self.ctx.ports.input.key_name(vk)
    }

    // Recording stays 100% passive (zero vision calls) so game FPS is unaffected.
    fn identify_button(&mut self, _x: i64, _y: i64) -> Option<String> {
        None
    }

    fn anchor(&mut self, _name: &str) -> Option<Anchor> {
        None
    }

    fn stop_modifiers(&mut self) -> BTreeSet<i64> {
        self.stop_mods.clone()
    }

    fn screen_size(&mut self) -> Value {
        let r = self.ctx.ports.capture.virtual_screen_rect();
        json!([r.2, r.3])
    }

    fn created_iso(&mut self) -> String {
        chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
    }

    fn log(&mut self, text: &str) {
        self.ctx.emit_log("gravar", text);
    }

    fn live_event(&mut self, line: &str) {
        self.event_count += 1;
        self.ctx.events.emit(AppEvent::LiveEvent {
            line: line.to_string(),
        });
        if self.event_count == 1 || self.last_status_at.elapsed() >= Duration::from_millis(250) {
            self.last_status_at = Instant::now();
            self.ctx.events.emit(AppEvent::Status {
                modo: "gravar".into(),
                rodando: true,
                pausado: false,
                segundos: self.t_epoch.elapsed().as_secs_f64(),
                partida: 0,
                acoes: self.event_count,
                ultimo: Some(line.to_string()),
                etapa: None,
                escala: None,
                avisos: 0,
            });
        }
    }

    fn sound(&mut self, event: &str) {
        self.ctx.play_cue(event, false);
    }

    fn mouse_hook_start(&mut self) -> bool {
        let _ = self.ctx.ports.input.start_key_hook();
        self.ctx.ports.input.start_mouse_hook()
    }

    fn exact_click(&mut self, right: bool, down: bool) -> Option<(i64, i64)> {
        self.ctx.ports.input.take_exact_click(right, down)
    }

    fn poll_wheel(&mut self) -> Vec<(i64, i64, i64)> {
        self.ctx.ports.input.drain_wheel()
    }

    fn mouse_hook_stop(&mut self) {
        self.ctx.ports.input.stop_key_hook();
        self.ctx.ports.input.stop_mouse_hook();
    }
}

pub fn start_recording(ctx: &Arc<AppContext>, args: RecordStartArgs) -> Result<(), String> {
    ctx.run.try_start("gravar")?;
    ctx.emit_run_state("gravar", true, false);
    let slug = ctx.active_game_slug();
    let cfg = ctx.load_config();
    let routine_p = ctx.routine_path(&slug);
    let script_name = args
        .script
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("principal")
        .to_string();
    let dest_path = script_path(&routine_p, &script_name);
    if let Some(parent) = dest_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let buttons_dir = ctx.game_dir(&slug).join("botoes");
    let n_pngs = list_png_names(&buttons_dir).len();

    let params = RecordParams {
        arquivo: dest_path.display().to_string(),
        pasta: buttons_dir.display().to_string(),
        n_pngs,
        ancora: None,
        ancora_existe: false,
        monitor: 1,
        duracao: args.duracao.unwrap_or(0.0),
        atraso: args
            .atraso
            .unwrap_or_else(|| get_number(&cfg, "atraso", 3.0)),
        limiar_arrasto: 12,
        janela: args.janela.or_else(|| {
            let j = get_free_text(&cfg, "janela");
            (!j.is_empty()).then(|| j.to_string())
        }),
        teclado: args
            .teclado
            .unwrap_or_else(|| get_bool(&cfg, "teclado", true)),
        roda: args
            .roda
            .unwrap_or_else(|| get_bool(&cfg, "gravar_roda", true)),
        nome_parar: get_hotkey(&cfg, "parar").to_string(),
    };

    let ctx_bg = ctx.clone();
    std::thread::Builder::new()
        .name("autoclick-record".into())
        .spawn(move || {
            let t0 = Instant::now();
            create_backup(&dest_path);
            let mut input = PassiveRecordingInput::new(ctx_bg.clone());
            let data = autoclick_domain::recording::record_session(&params, &mut input);
            let n_events = data
                .get("eventos")
                .and_then(Value::as_array)
                .map_or(0, Vec::len) as i64;
            if let Err(e) = write_atomic_json(&dest_path, &Value::Object(data)) {
                ctx_bg.emit_log("gravar", format!("✖ Não consegui salvar a gravação: {e}"));
            }
            if let Err(e) = append_session(
                &history_file_path(&ctx_bg.base_dir),
                &SessionRecord {
                    modo: "gravar".into(),
                    motivo: "parado".into(),
                    jogo: slug,
                    segundos: t0.elapsed().as_secs_f64(),
                    pausado_seg: 0.0,
                    acoes: n_events,
                    partidas: 0,
                    cliques: BTreeMap::default(),
                    arrastos: BTreeMap::default(),
                    falhas: BTreeMap::default(),
                },
            ) {
                ctx_bg.emit_log("gravar", format!("⚠ Não consegui gravar o histórico: {e}"));
            }
            ctx_bg.run.finish();
            ctx_bg.events.emit(AppEvent::Finished {
                modo: "gravar".into(),
                motivo: "parado".into(),
            });
        })
        .map_err(|e| {
            ctx.run.finish();
            format!("Falha ao iniciar thread de gravação: {e}")
        })?;
    Ok(())
}

#[must_use]
pub fn list_game_scripts(ctx: &AppContext) -> Vec<ScriptInfo> {
    let slug = ctx.active_game_slug();
    list_scripts(&ctx.routine_path(&slug))
}

pub fn create_game_script(ctx: &AppContext, nome: &str) -> Result<String, String> {
    let slug = ctx.active_game_slug();
    let rot = ctx.routine_path(&slug);
    let (clean, path) = create_script(&rot, nome)?;
    write_atomic_json(&path, &json!({"versao": 2, "cauda": 0.0, "eventos": []}))
        .map_err(|e| e.to_string())?;
    Ok(clean)
}

pub fn duplicate_game_script(ctx: &AppContext, nome: &str) -> Result<Option<String>, String> {
    let slug = ctx.active_game_slug();
    duplicate_script(&ctx.routine_path(&slug), nome)
}

pub fn rename_game_script(ctx: &AppContext, nome: &str, novo: &str) -> Result<String, String> {
    let slug = ctx.active_game_slug();
    rename_script(&ctx.routine_path(&slug), nome, novo)
}

pub fn delete_game_script(ctx: &AppContext, nome: &str) -> Result<bool, String> {
    let slug = ctx.active_game_slug();
    delete_script(&ctx.routine_path(&slug), nome)
}

pub fn import_game_script(ctx: &AppContext, src: &Path) -> Result<String, String> {
    let slug = ctx.active_game_slug();
    import_script(&ctx.routine_path(&slug), src)
}

#[must_use]
pub fn import_game_scripts(ctx: &AppContext, files: &[PathBuf]) -> (Vec<String>, Vec<String>) {
    let slug = ctx.active_game_slug();
    import_scripts(&ctx.routine_path(&slug), files)
}

#[must_use]
pub fn game_script_path(ctx: &AppContext, script: &str) -> PathBuf {
    let slug = ctx.active_game_slug();
    script_path(&ctx.routine_path(&slug), script)
}

#[must_use]
pub fn resolve_key_vk(ctx: &AppContext, name: &str) -> Option<i64> {
    let n = name.trim();
    if n.is_empty() {
        return None;
    }
    if let Some(h) = n.strip_prefix("VK_").or_else(|| n.strip_prefix("vk_")) {
        return i64::from_str_radix(h, 16)
            .ok()
            .filter(|v| (1..=254).contains(v));
    }
    for vk in 0x08..=0xFE_i64 {
        if matches!(vk, 0x10..=0x12) {
            continue;
        }
        let kn = ctx.ports.input.key_name(vk);
        if !kn.is_empty() && !kn.starts_with("VK_") && kn.eq_ignore_ascii_case(n) {
            return Some(vk);
        }
    }
    if let Some(vk) = autoclick_domain::hotkey::parse_vk(n) {
        return Some(i64::from(vk));
    }
    let lower = n.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("num")
        && rest.len() == 1
        && let Some(d) = rest.chars().next().and_then(|c| c.to_digit(10))
    {
        return Some(0x60 + i64::from(d));
    }
    match lower.as_str() {
        "shift" => Some(0xA0),
        "ctrl" | "control" => Some(0xA2),
        "alt" => Some(0xA4),
        "win" | "meta" | "super" => Some(0x5B),
        "capslock" => Some(0x14),
        "printscreen" => Some(0x2C),
        "numlock" => Some(0x90),
        "scrolllock" => Some(0x91),
        "num." => Some(0x6E),
        _ => None,
    }
}

fn resolve_key_payload(ctx: &AppContext, mut p: Value) -> Result<Value, String> {
    let Some(o) = p.as_object_mut() else {
        return Ok(p);
    };
    let nome = o
        .get("tecla")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(String::from);
    let vk = o.get("vk").and_then(as_f64).map(|v| v as i64);
    match (vk, nome) {
        (Some(vk), existing_name) => {
            let kn = ctx.ports.input.key_name(vk);
            let final_name = if kn.is_empty() {
                existing_name.unwrap_or_else(|| format!("VK_{vk:02X}"))
            } else {
                kn
            };
            o.insert("tecla".into(), json!(final_name));
        }
        (None, Some(n)) => {
            let vk = resolve_key_vk(ctx, &n).ok_or_else(|| {
                format!(
                    "Não conheço a tecla “{n}”. Use o botão Capturar ou um nome como A, 5, F3, Espaço, Shift."
                )
            })?;
            let kn = ctx.ports.input.key_name(vk);
            let final_name = if kn.is_empty() { n } else { kn };
            o.insert("vk".into(), json!(vk));
            o.insert("tecla".into(), json!(final_name));
        }
        (None, None) => {}
    }
    Ok(p)
}

pub fn load_editor_view(ctx: &AppContext, script: &str) -> Result<Value, String> {
    let slug = ctx.active_game_slug();
    let path = script_path(&ctx.routine_path(&slug), script);
    let (data, events) = load_recording(&path)?;
    let cfg = ctx.load_config();
    let botoes = list_png_names(&ctx.game_dir(&slug).join("botoes"));
    let mut view = editor_view(&events);
    if let Some(o) = view.as_object_mut() {
        o.insert("nome".into(), json!(script));
        o.insert("script".into(), json!(script));
        o.insert("caminho".into(), json!(path.display().to_string()));
        o.insert(
            "cauda".into(),
            json!(data.get("cauda").and_then(as_f64).unwrap_or(0.0)),
        );
        o.insert(
            "janela".into(),
            data.get("janela").cloned().unwrap_or(Value::Null),
        );
        o.insert(
            "contagem".into(),
            json!(get_number(&cfg, "passo_contagem", 3.0) as i64),
        );
        o.insert(
            "esconder_passo".into(),
            json!(get_bool(&cfg, "passo_esconder", true)),
        );
        o.insert(
            "esconder_voltar".into(),
            json!(get_bool(&cfg, "voltar_esconder", true)),
        );
        o.insert("botoes".into(), json!(botoes));
    }
    Ok(view)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditorOp {
    Noop,
    Delete {
        indices: Vec<usize>,
    },
    Duplicate {
        indices: Vec<usize>,
    },
    Shift {
        index: usize,
        delta: f64,
    },
    SetTime {
        index: usize,
        t: f64,
    },
    SetWait {
        index: usize,
        gap: f64,
        shift: bool,
    },
    ShortenWaits {
        above: f64,
        to: f64,
    },
    TrimBefore {
        index: usize,
    },
    TrimAfter {
        index: usize,
    },
    InsertMarker {
        index: usize,
        botao: String,
        timeout: f64,
        ate: String,
        ao_estourar: String,
    },
    Insert {
        after: Option<usize>,
        payload: Value,
    },
    Edit {
        index: usize,
        payload: Value,
    },
}

pub fn apply_editor_op(ctx: &AppContext, events: &[Value], op: EditorOp) -> Result<Value, String> {
    let (new_events, selecao, aviso): (Vec<Value>, Vec<usize>, Option<String>) = match op {
        EditorOp::Noop => (events.to_vec(), vec![], None),
        EditorOp::Delete { indices } => {
            let mut idx: Vec<usize> = indices.into_iter().filter(|&i| i < events.len()).collect();
            idx.sort_unstable();
            idx.dedup();
            let first = *idx.first().ok_or("Marque os eventos a apagar.")?;
            (delete_events(events, &idx), vec![first], None)
        }
        EditorOp::Duplicate { indices } => {
            let mut idx: Vec<usize> = indices.into_iter().filter(|&i| i < events.len()).collect();
            idx.sort_unstable();
            idx.dedup();
            if idx.is_empty() {
                return Err("Marque os eventos a duplicar.".into());
            }
            (duplicate_events(events, &idx), vec![], None)
        }
        EditorOp::Shift { index, delta } => {
            if index >= events.len() {
                return Err("Selecione o evento ANTES do qual a espera entra.".into());
            }
            let (novos, ap) = autoclick_domain::recording::shift_events(events, index, delta);
            let aviso = ((ap - delta).abs() > 1e-6).then(|| {
                format!(
                    "Encurtei só {}s (não dá para passar do evento anterior).",
                    fmt_g(ap.abs())
                )
            });
            (novos, vec![index], aviso)
        }
        EditorOp::SetTime { index, t } => {
            if index >= events.len() {
                return Err("Selecione o evento a ajustar.".into());
            }
            (set_event_time(events, index, t), vec![index], None)
        }
        EditorOp::SetWait { index, gap, shift } => {
            let (novos, onde) = set_wait_before(events, index, gap, shift)?;
            (novos, vec![onde], None)
        }
        EditorOp::ShortenWaits { above, to } => {
            let above = above.max(0.0);
            let to = to.max(0.0);
            if to >= above {
                return Err("O novo valor precisa ser menor que o limite.".into());
            }
            let (novos, n, ganho) = shorten_waits(events, above, to);
            if n == 0 {
                return Err(format!("Não há esperas acima de {} s.", fmt_g(above)));
            }
            let aviso = Some(format!(
                "{n} espera(s) encurtada(s); o script ficou {} s mais curto.",
                fmt_g(round_n(ganho, 2))
            ));
            (novos, vec![], aviso)
        }
        EditorOp::TrimBefore { index } => {
            if index == 0 || index >= events.len() {
                return Err("Selecione um evento que não seja o primeiro.".into());
            }
            (
                autoclick_domain::recording::trim_before(events, index),
                vec![0],
                None,
            )
        }
        EditorOp::TrimAfter { index } => {
            if index + 1 >= events.len() {
                return Err("Selecione um evento que não seja o último.".into());
            }
            (
                autoclick_domain::recording::trim_after(events, index),
                vec![],
                None,
            )
        }
        EditorOp::InsertMarker {
            index,
            botao,
            timeout,
            ate,
            ao_estourar,
        } => {
            let b = botao.trim();
            if b.is_empty() {
                return Err("Escolha o botão a verificar.".into());
            }
            let pos = index.min(events.len());
            let novos = insert_marker(events, pos, b, timeout.max(1.0), &ate, &ao_estourar)?;
            (novos, vec![pos], None)
        }
        EditorOp::Insert { after, payload } => {
            let resolved = if payload.get("tipo").and_then(Value::as_str) == Some("tecla") {
                resolve_key_payload(ctx, payload)?
            } else {
                payload
            };
            let (novos, criados) = insert_events(events, after, &resolved)?;
            (novos, criados, None)
        }
        EditorOp::Edit { index, payload } => {
            let ev_kind = events
                .get(index)
                .and_then(|e| e.get("tipo"))
                .and_then(Value::as_str);
            let resolved = if ev_kind == Some("tecla") {
                resolve_key_payload(ctx, payload)?
            } else {
                payload
            };
            let (novos, onde) = edit_event(events, index, &resolved)?;
            (novos, vec![onde], None)
        }
    };
    let mut view = editor_view(&new_events);
    if let Some(o) = view.as_object_mut() {
        let cfg = ctx.load_config();
        let opp_txt = get_free_text(&cfg, "teclas_opostas");
        let _ = parse_opposites(opp_txt);
        o.insert("stop_key".into(), json!(get_hotkey(&cfg, "parar")));
        o.insert("selecao".into(), json!(selecao));
        o.insert("aviso".into(), json!(aviso));
    }
    Ok(view)
}

pub fn save_editor_events(
    ctx: &AppContext,
    script: &str,
    events: &[Value],
    cauda: Option<f64>,
) -> Result<Option<String>, String> {
    let slug = ctx.active_game_slug();
    let path = script_path(&ctx.routine_path(&slug), script);
    save_recording(&path, events, cauda)
}

pub fn generate_rules_from_script(
    ctx: &AppContext,
    script: &str,
    overwrite: bool,
) -> Result<Vec<String>, String> {
    let slug = ctx.active_game_slug();
    let rec_path = script_path(&ctx.routine_path(&slug), script);
    let (data, events) = load_recording(&rec_path)?;
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let existing = load_buttons_raw(&cfg_path).unwrap_or_default();
    let cfg = ctx.load_config();
    let win = data
        .get("janela")
        .and_then(|j| j.get("titulo").or(Some(j)))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            let w = get_free_text(&cfg, "janela");
            (!w.is_empty()).then(|| w.to_string())
        });
    let (updated, summary) = merge_rules_from_events(
        &events,
        existing,
        &cfg_path.display().to_string(),
        overwrite,
        win.as_deref(),
    );
    save_buttons_raw(&cfg_path, &updated)?;
    Ok(summary)
}

pub fn compute_inverse_for_event(
    ctx: &AppContext,
    events: &[Value],
    index: usize,
) -> Result<(Vec<Value>, Option<String>), String> {
    let cfg = ctx.load_config();
    let raw = get_free_text(&cfg, "teclas_opostas");
    let pairs: Vec<(i64, String, i64, String)> = parse_opposites(if raw.is_empty() {
        autoclick_domain::recording::DEFAULT_OPPOSITES
    } else {
        raw
    })
    .into_iter()
    .filter_map(|(a, b)| Some((resolve_key_vk(ctx, &a)?, a, resolve_key_vk(ctx, &b)?, b)))
    .collect();
    inverse_event(events, index, &|vk| {
        pairs.iter().find_map(|(va, na, vb, nb)| {
            if vk == *va {
                Some((*vb, nb.clone()))
            } else if vk == *vb {
                Some((*va, na.clone()))
            } else {
                None
            }
        })
    })
}

pub fn recording_adjustments(ctx: &AppContext) -> Map<String, Value> {
    let slug = ctx.active_game_slug();
    let cfg = ctx.load_config();
    let botoes_dir = ctx.game_dir(&slug).join("botoes");
    let mut m = Map::new();
    m.insert("pasta".into(), json!(botoes_dir.display().to_string()));
    m.insert("nome_parar".into(), json!(get_hotkey(&cfg, "parar")));
    m.insert("n_pngs".into(), json!(list_png_names(&botoes_dir).len()));
    m.insert(
        "cauda_padrao".into(),
        json!(round_n(get_number(&cfg, "pausa_loop", 1.0), 2)),
    );
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{
        EventSink, HotkeyConflict, HotkeyPort, HttpPort, HttpResponse, InputPort, NotifierPort,
        OcrPort, PlatformPorts, ScreenCapturePort, SoundPort, SystemDiagnostics, SystemInfoPort,
        WindowInfo, WindowPort,
    };
    use autoclick_domain::hotkey::Combo;
    use autoclick_domain::text::OcrWord;
    use autoclick_domain::update::UpdateOffer;
    use autoclick_domain::vision_types::CaptureMode;
    use autoclick_vision::image_io::BgrImage;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct DummyCapture;
    impl ScreenCapturePort for DummyCapture {
        fn capture(
            &self,
            _: Option<Region>,
            _: CaptureMode,
        ) -> Result<(BgrImage, (i64, i64)), String> {
            Err("noop".into())
        }
        fn virtual_screen_rect(&self) -> Region {
            (0, 0, 1920, 1080)
        }
    }
    struct DummyInput;
    impl InputPort for DummyInput {
        fn cursor_pos(&self) -> (i64, i64) {
            (0, 0)
        }
        fn mouse_button_down(&self, _: bool) -> bool {
            false
        }
        fn key_down(&self, _: i64) -> bool {
            false
        }
        fn pressed_keys(&self) -> Vec<i64> {
            Vec::new()
        }
        fn key_name(&self, vk: i64) -> String {
            match vk {
                0x20 => "Espaço".into(),
                0x45 => "E".into(),
                0xA0 => "Shift".into(),
                _ => String::new(),
            }
        }
        fn move_smooth(&self, _: i64, _: i64, _: f64, _: i64) {}
        fn mouse(&self, _: bool, _: bool) {}
        fn key(&self, _: i64, _: bool) {}
        fn wheel(&self, _: i64) {}
        fn start_mouse_hook(&self) -> bool {
            false
        }
        fn stop_mouse_hook(&self) {}
        fn take_exact_click(&self, _: bool, _: bool) -> Option<(i64, i64)> {
            None
        }
        fn drain_wheel(&self) -> Vec<(i64, i64, i64)> {
            Vec::new()
        }
    }
    struct DummyWindow;
    impl WindowPort for DummyWindow {
        fn list_windows(&self) -> Vec<WindowInfo> {
            Vec::new()
        }
        fn active_window_title(&self) -> Option<String> {
            None
        }
        fn window_title_at(&self, _: i64, _: i64) -> Option<String> {
            None
        }
        fn is_window_active(&self, _: &str) -> bool {
            true
        }
        fn find_window(&self, _: &str) -> bool {
            false
        }
        fn focus_window(&self, _: &str) -> bool {
            false
        }
        fn window_rect(&self, _: Option<&str>) -> Option<Region> {
            None
        }
    }
    struct DummyOcr;
    impl OcrPort for DummyOcr {
        fn read_lines(&self, _: &BgrImage) -> Result<Vec<Vec<OcrWord>>, String> {
            Ok(Vec::new())
        }
    }
    struct DummyHttp;
    impl HttpPort for DummyHttp {
        fn get(&self, _: &str) -> Result<HttpResponse, String> {
            Err("noop".into())
        }
        fn post_json(&self, _: &str, _: &str) -> Result<HttpResponse, String> {
            Err("noop".into())
        }
    }
    struct DummySound;
    impl SoundPort for DummySound {
        fn play_wav(&self, _: &[u8]) {}
    }
    struct DummyHotkeys;
    impl HotkeyPort for DummyHotkeys {
        fn register_hotkeys(&self, _: Vec<(String, Combo)>) -> Vec<HotkeyConflict> {
            Vec::new()
        }
        fn unregister_all(&self) {}
    }
    struct DummyNotifier;
    impl NotifierPort for DummyNotifier {
        fn notify(&self, _: &str, _: &str) {}
    }
    struct DummySysInfo;
    impl SystemInfoPort for DummySysInfo {
        fn diagnostics(&self) -> SystemDiagnostics {
            SystemDiagnostics {
                windows_version: "11".into(),
                build_number: 22631,
                wgc_supported: true,
                webview2_version: None,
            }
        }
        fn install_update(&self, _: &Path, _: &[u8], _: &UpdateOffer) -> Result<(), String> {
            Ok(())
        }
    }
    struct DummySink;
    impl EventSink for DummySink {
        fn emit(&self, _: AppEvent) {}
    }

    fn make_ctx(tag: &str) -> (Arc<AppContext>, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("ac_rec_{tag}_{nanos}"));
        let _ = std::fs::create_dir_all(&dir);
        let ports = PlatformPorts {
            capture: Arc::new(DummyCapture),
            input: Arc::new(DummyInput),
            window: Arc::new(DummyWindow),
            ocr: Arc::new(DummyOcr),
            http: Arc::new(DummyHttp),
            sound: Arc::new(DummySound),
            hotkeys: Arc::new(DummyHotkeys),
            notifier: Arc::new(DummyNotifier),
            sysinfo: Arc::new(DummySysInfo),
        };
        let ctx = Arc::new(AppContext::new(
            dir.clone(),
            dir.join("autoclick.exe"),
            "0.43.2".into(),
            String::new(),
            String::new(),
            ports,
            Arc::new(DummySink),
        ));
        (ctx, dir)
    }

    #[test]
    fn editor_view_and_ops_return_v042_3_fields_and_resolve_keys() {
        let (ctx, dir) = make_ctx("ed_ops");
        create_game_script(&ctx, "demo").unwrap();
        let evs = vec![
            json!({"t": 0.5, "tipo": "clique", "x": 10, "y": 20}),
            json!({"t": 8.0, "tipo": "clique", "x": 30, "y": 40}),
        ];
        save_editor_events(&ctx, "demo", &evs, Some(1.25)).unwrap();

        let view = load_editor_view(&ctx, "demo").unwrap();
        assert_eq!(view["nome"], json!("demo"));
        assert_eq!(view["cauda"], json!(1.25));
        assert_eq!(view["contagem"], json!(3));
        assert_eq!(view["esconder_passo"], json!(true));
        assert_eq!(view["esconder_voltar"], json!(true));
        assert_eq!(view["longas"], json!(1));
        assert_eq!(view["linhas"][1]["longa"], json!(true));
        assert_eq!(view["linhas"][1]["espera"], json!("7.50"));

        // Insert key by typed name ("Espaço") resolves vk + canonical name
        let ins = apply_editor_op(
            &ctx,
            &evs,
            EditorOp::Insert {
                after: Some(0),
                payload: json!({"tipo": "tecla", "tecla": "Espaço", "modo": "apertar_soltar", "intervalo": 0.1, "t": 1.0}),
            },
        )
        .unwrap();
        assert_eq!(ins["eventos"].as_array().unwrap().len(), 4);
        assert_eq!(ins["eventos"][1]["vk"], json!(0x20));
        assert_eq!(ins["selecao"], json!([1, 2]));

        // Insert marker validates ao_estourar values
        assert!(
            apply_editor_op(
                &ctx,
                &evs,
                EditorOp::InsertMarker {
                    index: 0,
                    botao: "jogar".into(),
                    timeout: 30.0,
                    ate: "aparecer".into(),
                    ao_estourar: "avisar".into(),
                },
            )
            .is_ok()
        );
        assert!(
            apply_editor_op(
                &ctx,
                &evs,
                EditorOp::InsertMarker {
                    index: 0,
                    botao: "jogar".into(),
                    timeout: 30.0,
                    ate: "aparecer".into(),
                    ao_estourar: "continuar".into(),
                },
            )
            .is_err()
        );

        // Shorten waits emits aviso
        let sh = apply_editor_op(
            &ctx,
            &evs,
            EditorOp::ShortenWaits {
                above: 5.0,
                to: 1.0,
            },
        )
        .unwrap();
        assert!(
            sh["aviso"]
                .as_str()
                .is_some_and(|s| s.contains("1 espera(s) encurtada(s)"))
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
