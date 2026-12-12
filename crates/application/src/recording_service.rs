//! Recording service (100% passive, zero vision overhead) and script/editor management.

use crate::ports::AppEvent;
use crate::state::AppContext;
use autoclick_domain::config::{get_bool, get_free_text, get_hotkey, get_number};
use autoclick_domain::history::SessionRecord;
use autoclick_domain::hotkey::parse_combo;
use autoclick_domain::py::{as_f64, round_n};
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
    ScriptInfo, create_script, delete_script, duplicate_script, import_script, list_scripts,
    load_recording, rename_script, save_recording, script_path,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use specta::Type;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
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
        let prev_keys = (1..255)
            .map(|vk| (vk, ctx.ports.input.key_down(vk)))
            .collect();
        Self {
            ctx,
            t_epoch: Instant::now(),
            stop_mods,
            prev_keys,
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
        let mut changed = Vec::new();
        for (vk, was_down) in &mut self.prev_keys {
            let down = self.ctx.ports.input.key_down(*vk);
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
        self.ctx.events.emit(AppEvent::LiveEvent {
            line: line.to_string(),
        });
    }

    fn sound(&mut self, event: &str) {
        self.ctx.play_cue(event, false);
    }

    fn mouse_hook_start(&mut self) -> bool {
        self.ctx.ports.input.start_mouse_hook()
    }

    fn exact_click(&mut self, right: bool, down: bool) -> Option<(i64, i64)> {
        self.ctx.ports.input.take_exact_click(right, down)
    }

    fn poll_wheel(&mut self) -> Vec<(i64, i64, i64)> {
        self.ctx.ports.input.drain_wheel()
    }

    fn mouse_hook_stop(&mut self) {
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

pub fn load_editor_view(ctx: &AppContext, script: &str) -> Result<Value, String> {
    let slug = ctx.active_game_slug();
    let path = script_path(&ctx.routine_path(&slug), script);
    let (data, events) = load_recording(&path)?;
    let mut view = editor_view(&events);
    if let Some(o) = view.as_object_mut() {
        o.insert(
            "cauda".into(),
            json!(data.get("cauda").and_then(as_f64).unwrap_or(0.0)),
        );
        o.insert("script".into(), json!(script));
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
    let new_events = match op {
        EditorOp::Noop => events.to_vec(),
        EditorOp::Delete { indices } => delete_events(events, &indices),
        EditorOp::Duplicate { indices } => duplicate_events(events, &indices),
        EditorOp::Shift { index, delta } => shift_events_wrap(events, index, delta),
        EditorOp::SetTime { index, t } => set_event_time(events, index, t),
        EditorOp::SetWait { index, gap, shift } => set_wait_before(events, index, gap, shift)?.0,
        EditorOp::ShortenWaits { above, to } => shorten_waits(events, above, to).0,
        EditorOp::TrimBefore { index } => autoclick_domain::recording::trim_before(events, index),
        EditorOp::TrimAfter { index } => autoclick_domain::recording::trim_after(events, index),
        EditorOp::InsertMarker {
            index,
            botao,
            timeout,
            ate,
            ao_estourar,
        } => insert_marker(events, index, &botao, timeout, &ate, &ao_estourar)?,
        EditorOp::Insert { after, payload } => insert_events(events, after, &payload)?.0,
        EditorOp::Edit { index, payload } => edit_event(events, index, &payload)?.0,
    };
    let mut view = editor_view(&new_events);
    if let Some(o) = view.as_object_mut() {
        let cfg = ctx.load_config();
        let opp_txt = get_free_text(&cfg, "teclas_opostas");
        let _ = parse_opposites(opp_txt);
        o.insert("stop_key".into(), json!(get_hotkey(&cfg, "parar")));
    }
    Ok(view)
}

fn shift_events_wrap(events: &[Value], index: usize, delta: f64) -> Vec<Value> {
    autoclick_domain::recording::shift_events(events, index, delta).0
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
    let pairs = parse_opposites(if raw.is_empty() {
        autoclick_domain::recording::DEFAULT_OPPOSITES
    } else {
        raw
    });
    inverse_event(events, index, &|vk| {
        let name = ctx.ports.input.key_name(vk).to_lowercase();
        for (a, b) in &pairs {
            if a.to_lowercase() == name {
                if let Some(ovk) = autoclick_domain::hotkey::parse_vk(b) {
                    return Some((i64::from(ovk), b.clone()));
                }
            } else if b.to_lowercase() == name
                && let Some(ovk) = autoclick_domain::hotkey::parse_vk(a)
            {
                return Some((i64::from(ovk), a.clone()));
            }
        }
        None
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
