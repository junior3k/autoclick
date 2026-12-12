//! Routine CRUD, validation, simulation, and execution with real vision `wait_button`.

use crate::playback_service::LivePlaybackWorld;
use crate::ports::AppEvent;
use crate::state::AppContext;
use crate::tools_service::load_active_templates;
use autoclick_domain::config::{get_bool, get_free_text, get_hotkey, get_number};
use autoclick_domain::history::SessionRecord;
use autoclick_domain::playback::{PlaybackOptions, RunOutcome, play_recording};
use autoclick_domain::routine::{
    RoutineEnv, RoutineMap, RoutineRunOptions, RoutineStage, run_routine, simulate_routine,
    validate_routine,
};
use autoclick_storage::history_store::{append_session, history_file_path};
use autoclick_storage::scripts_store::{
    list_script_paths, list_scripts, load_recording, load_routine, save_routine,
};
use autoclick_vision::matcher::{ScaleConfig, detect_with_pool};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct RoutineOverview {
    #[specta(skip)]
    pub rotina: RoutineMap,
    pub problemas: Vec<String>,
    pub previa: Vec<(f64, String)>,
}

#[must_use]
pub fn get_routine_overview(ctx: &AppContext) -> RoutineOverview {
    let slug = ctx.active_game_slug();
    let path = ctx.routine_path(&slug);
    let rot = load_routine(&path);
    let scripts = list_scripts(&path);
    let names: HashSet<String> = scripts.iter().map(|s| s.nome.clone()).collect();
    let durations: BTreeMap<String, f64> = scripts
        .into_iter()
        .map(|s| (s.nome, s.segundos as f64))
        .collect();
    let problemas = validate_routine(&rot, Some(&names));
    let previa = simulate_routine(&rot, &durations, 300.0, 60);
    RoutineOverview {
        rotina: rot,
        problemas,
        previa,
    }
}

pub fn save_active_routine(ctx: &AppContext, rot: &RoutineMap) -> Result<RoutineOverview, String> {
    let slug = ctx.active_game_slug();
    let path = ctx.routine_path(&slug);
    save_routine(&path, rot).map_err(|e| e.to_string())?;
    Ok(get_routine_overview(ctx))
}

struct LiveRoutineStage {
    ctx: Arc<AppContext>,
    slug: String,
    t_epoch: Instant,
    scale_cfg: ScaleConfig,
    confidence: f64,
    total_clicks: BTreeMap<String, i64>,
    total_drags: BTreeMap<String, i64>,
    rounds: i64,
    paused_sec: f64,
    stop_key: String,
}

impl RoutineEnv for LiveRoutineStage {
    fn run_script(&mut self, _name: &str) -> RunOutcome {
        RunOutcome::Completed
    }

    fn wait_button(&mut self, button: &str, timeout: f64, until: &str) -> Option<bool> {
        let start = Instant::now();
        let wait_disappear = until.eq_ignore_ascii_case("sumir");
        let max_wait = timeout.max(0.5);
        loop {
            if self.aborted() {
                return None;
            }
            let all_tpls = load_active_templates(&self.ctx);
            let tpls: Vec<_> = all_tpls
                .iter()
                .filter(|(n, _)| n == button)
                .cloned()
                .collect();
            if tpls.is_empty() {
                return Some(false);
            }
            if let Ok((img, _)) = self
                .ctx
                .ports
                .capture
                .capture(None, self.ctx.capture_mode())
            {
                let now = self.now();
                let hits = detect_with_pool(
                    &self.ctx.vision_pool,
                    img,
                    &tpls,
                    self.confidence,
                    &mut self.scale_cfg,
                    now,
                );
                let ok = if wait_disappear {
                    hits.is_empty()
                } else {
                    !hits.is_empty()
                };
                if ok {
                    return Some(true);
                }
            }
            if start.elapsed().as_secs_f64() >= max_wait {
                return Some(false);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn aborted(&mut self) -> bool {
        self.ctx.run.stop_requested.load(Ordering::SeqCst)
    }

    fn alert(&mut self, title: &str, text: &str) {
        self.ctx.ports.notifier.notify(title, text);
    }

    fn now(&mut self) -> f64 {
        self.t_epoch.elapsed().as_secs_f64()
    }

    fn sleep(&mut self, seconds: f64) {
        if seconds > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(seconds));
        }
    }

    fn round_start(&mut self, round: u32) {
        self.rounds = i64::from(round);
    }

    fn log(&mut self, text: &str) {
        self.ctx.emit_log("rotina", text);
    }
}

impl RoutineStage for LiveRoutineStage {
    fn script_window_title(&mut self, path: &Path) -> Option<String> {
        let (data, _) = load_recording(path).ok()?;
        data.get("janela")
            .and_then(|j| j.get("titulo").or(Some(j)))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    fn ensure_window(&mut self, title: &str, wait_sec: f64) -> bool {
        let start = Instant::now();
        while !self.aborted() {
            if self.ctx.ports.window.is_window_active(title) {
                return true;
            }
            if self.ctx.ports.window.find_window(title)
                && self.ctx.ports.window.focus_window(title)
                && self.ctx.ports.window.is_window_active(title)
            {
                return true;
            }
            if wait_sec > 0.0 && start.elapsed().as_secs_f64() >= wait_sec {
                return false;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        false
    }

    fn play_script(&mut self, path: &Path, window: Option<&str>) -> Result<RunOutcome, String> {
        let (data, _) = load_recording(path)?;
        let cfg = self.ctx.load_config();
        let botoes_dir = self.ctx.game_dir(&self.slug).join("botoes");
        let op = PlaybackOptions {
            velocidade: get_number(&cfg, "velocidade", 1.0),
            atraso: 0.0,
            loop_: None,
            pausa_loop: 0.0,
            janela: window.map(str::to_string),
            checar_janela: get_bool(&cfg, "checar_janela", true),
            espera_janela: 60.0,
            teclas: get_bool(&cfg, "teclado", true),
            pasta: botoes_dir.display().to_string(),
            auto_detect: true,
            som: false,
            nome_parar: self.stop_key.clone(),
            manter_teclas: false,
        };
        let mut world = LivePlaybackWorld::new(self.ctx.clone(), &self.slug);
        let res = play_recording(&data, &op, &mut world)?;
        for (k, v) in world.clicks {
            *self.total_clicks.entry(k).or_insert(0) += v;
        }
        for (k, v) in world.drags {
            *self.total_drags.entry(k).or_insert(0) += v;
        }
        self.paused_sec += world.paused_sec;
        Ok(res)
    }

    fn sound(&mut self, event: &str) {
        self.ctx.play_cue(event, false);
    }

    fn stop_key_name(&self) -> String {
        self.stop_key.clone()
    }
}

pub fn start_routine(ctx: &Arc<AppContext>) -> Result<(), String> {
    let slug = ctx.active_game_slug();
    let routine_p = ctx.routine_path(&slug);
    let rot = load_routine(&routine_p);
    let scripts = list_script_paths(&routine_p);
    let cfg = ctx.load_config();

    ctx.run.try_start("rotina")?;
    ctx.emit_run_state("rotina", true, false);
    let op = RoutineRunOptions {
        atraso: get_number(&cfg, "atraso", 3.0),
        janela: {
            let j = get_free_text(&cfg, "janela");
            (!j.is_empty()).then(|| j.to_string())
        },
        checar_janela: get_bool(&cfg, "checar_janela", true),
        espera_janela: 60.0,
    };
    let stop_key = get_hotkey(&cfg, "parar").to_string();
    let confidence = get_number(&cfg, "confianca", 0.8);

    let ctx_bg = ctx.clone();
    std::thread::Builder::new()
        .name("autoclick-routine".into())
        .spawn(move || {
            let t0 = Instant::now();
            let mut stage = LiveRoutineStage {
                ctx: ctx_bg.clone(),
                slug: slug.clone(),
                t_epoch: Instant::now(),
                scale_cfg: ScaleConfig::default(),
                confidence,
                total_clicks: BTreeMap::new(),
                total_drags: BTreeMap::new(),
                rounds: 0,
                paused_sec: 0.0,
                stop_key,
            };
            let motivo = match run_routine(&rot, scripts, &op, &mut stage) {
                Ok(r) => r.as_str().to_string(),
                Err(e) => {
                    ctx_bg.emit_log("rotina", format!("Erro: {e}"));
                    format!("erro: {e}")
                }
            };
            let acoes =
                stage.total_clicks.values().sum::<i64>() + stage.total_drags.values().sum::<i64>();
            if let Err(e) = append_session(
                &history_file_path(&ctx_bg.base_dir),
                &SessionRecord {
                    modo: "rotina".into(),
                    motivo: motivo.clone(),
                    jogo: slug,
                    segundos: t0.elapsed().as_secs_f64(),
                    pausado_seg: stage.paused_sec,
                    acoes,
                    partidas: stage.rounds,
                    cliques: stage.total_clicks,
                    arrastos: stage.total_drags,
                    falhas: BTreeMap::default(),
                },
            ) {
                ctx_bg.emit_log("rotina", format!("⚠ Não consegui gravar o histórico: {e}"));
            }
            ctx_bg.run.finish();
            ctx_bg.events.emit(AppEvent::Finished {
                modo: "rotina".into(),
                motivo,
            });
        })
        .map_err(|e| {
            ctx.run.finish();
            format!("Falha ao iniciar thread de rotina: {e}")
        })?;
    Ok(())
}
