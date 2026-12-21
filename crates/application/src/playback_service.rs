//! Playback service with real vision wired into `wait_marker` and `auto_detect` watcher.

use crate::ports::AppEvent;
use crate::state::AppContext;
use crate::tools_service::load_active_templates;
use autoclick_domain::config::{get_bool, get_free_text, get_hotkey, get_number};
use autoclick_domain::history::SessionRecord;
use autoclick_domain::playback::{
    PlaybackOptions, PlaybackWorld, RunOutcome, event_point, play_recording, play_slice,
};
use autoclick_domain::py::{as_f64, py_str, truthy};
use autoclick_domain::vision_types::{LabeledHit, Region};
use autoclick_storage::buttons_store::load_merged_rules;
use autoclick_storage::history_store::{append_session, history_file_path};
use autoclick_storage::scripts_store::{load_recording, script_path};
use autoclick_vision::matcher::{ScaleConfig, detect_with_pool};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Keys held down by step-by-step editor playback (released on stop, failure, or closing the editor).
static EDITOR_HELD_KEYS: Mutex<BTreeSet<i64>> = Mutex::new(BTreeSet::new());

/// Releases all keys that step-by-step editor playback left pressed.
pub fn release_editor_held_keys(ctx: &AppContext) {
    let vks: Vec<i64> = EDITOR_HELD_KEYS
        .lock()
        .map_or_default(|mut p| std::mem::take(&mut *p).into_iter().collect());
    for vk in vks {
        ctx.ports.input.key(vk, false);
    }
}

#[derive(Debug, Clone)]
pub struct EditorStepResult {
    pub ok: bool,
    pub motivo: String,
    pub de: usize,
    pub ate: usize,
    pub esperado: Option<(i64, i64)>,
    pub cursor: (i64, i64),
    pub janela_ativa: bool,
    pub voltar: bool,
    pub aviso: Option<String>,
    pub sem_acao: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct PlaybackStartArgs {
    pub script: Option<String>,
    pub velocidade: Option<f64>,
    pub atraso: Option<f64>,
    pub loop_count: Option<i64>,
    pub pausa_loop: Option<f64>,
    pub janela: Option<String>,
    pub checar_janela: Option<bool>,
    pub teclas: Option<bool>,
    pub auto_detect: Option<bool>,
}

struct WatcherShared {
    busy: AtomicBool,
    stop: AtomicBool,
    clicks: std::sync::atomic::AtomicI64,
    restart: std::sync::Mutex<Option<String>>,
    wake: (std::sync::Mutex<bool>, std::sync::Condvar),
}

impl Default for WatcherShared {
    fn default() -> Self {
        Self {
            busy: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            clicks: std::sync::atomic::AtomicI64::new(0),
            restart: std::sync::Mutex::new(None),
            wake: (std::sync::Mutex::new(false), std::sync::Condvar::new()),
        }
    }
}

pub struct LivePlaybackWorld {
    pub ctx: Arc<AppContext>,
    pub t_epoch: Instant,
    pub scale_cfg: ScaleConfig,
    pub watcher_labels: Vec<String>,
    pub restart_labels: Vec<String>,
    pub watcher_clicks: i64,
    pub clicks: BTreeMap<String, i64>,
    pub drags: BTreeMap<String, i64>,
    pub matches: i64,
    pub paused_sec: f64,
    pub confidence: f64,
    pub script_label: String,
    pub last_action: Option<String>,
    last_status_at: Instant,
    watcher_shared: Option<Arc<WatcherShared>>,
    watcher_thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for LivePlaybackWorld {
    fn drop(&mut self) {
        self.stop_watcher_thread();
    }
}

impl LivePlaybackWorld {
    fn stop_watcher_thread(&mut self) {
        if let Some(ref s) = self.watcher_shared {
            s.stop.store(true, Ordering::SeqCst);
            if let Ok(mut g) = s.wake.0.lock() {
                *g = true;
                s.wake.1.notify_all();
            }
        }
        if let Some(h) = self.watcher_thread.take() {
            let _ = h.join();
        }
        self.watcher_shared = None;
    }

    pub fn new(ctx: Arc<AppContext>, slug: &str) -> Self {
        let cfg = ctx.load_config();
        let (cfg_path, gen_path) = ctx.buttons_config_paths(slug);
        let rules = load_merged_rules(&cfg_path, gen_path.as_deref()).unwrap_or_default();
        let mut watcher_labels = Vec::new();
        let mut restart_labels = Vec::new();
        for (name, rule) in &rules {
            if rule.auto_detect == Some(true) {
                watcher_labels.push(name.clone());
                if rule.reiniciar_loop {
                    restart_labels.push(name.clone());
                }
            }
        }
        Self {
            confidence: get_number(&cfg, "confianca", 0.8),
            ctx,
            t_epoch: Instant::now(),
            scale_cfg: ScaleConfig::default(),
            watcher_labels,
            restart_labels,
            watcher_clicks: 0,
            clicks: BTreeMap::new(),
            drags: BTreeMap::new(),
            matches: 1,
            paused_sec: 0.0,
            script_label: String::new(),
            last_action: None,
            last_status_at: Instant::now(),
            watcher_shared: None,
            watcher_thread: None,
        }
    }

    fn emit_status_throttled(&mut self, force: bool) {
        if !force && self.last_status_at.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.last_status_at = Instant::now();
        let acoes = self.clicks.values().sum::<i64>()
            + self.drags.values().sum::<i64>()
            + self.watcher_clicks();
        let etapa = (!self.script_label.is_empty()).then(|| self.script_label.clone());
        self.ctx.events.emit(AppEvent::Status {
            modo: "reproduzir".into(),
            rodando: true,
            pausado: self.ctx.run.paused.load(Ordering::SeqCst),
            segundos: self.t_epoch.elapsed().as_secs_f64(),
            partida: self.matches,
            acoes,
            ultimo: self.last_action.clone(),
            etapa,
            escala: None,
            avisos: 0,
        });
    }

    fn detect_buttons(
        &mut self,
        region: Option<Region>,
        filter: &[String],
    ) -> Vec<(LabeledHit, (i64, i64))> {
        let Ok((img, origin)) = self
            .ctx
            .ports
            .capture
            .capture(region, self.ctx.capture_mode())
        else {
            return vec![];
        };
        let all_tpls = load_active_templates(&self.ctx);
        let filtered: Vec<_>;
        let tpls = if filter.is_empty() {
            all_tpls.as_ref()
        } else {
            filtered = all_tpls
                .iter()
                .filter(|(n, _)| filter.contains(n))
                .cloned()
                .collect();
            filtered.as_slice()
        };
        if tpls.is_empty() {
            return vec![];
        }
        let now = self.t_epoch.elapsed().as_secs_f64();
        let hits = detect_with_pool(
            &self.ctx.vision_pool,
            img,
            tpls,
            self.confidence,
            &mut self.scale_cfg,
            now,
        );
        hits.into_iter().map(|h| (h, origin)).collect()
    }
}

impl PlaybackWorld for LivePlaybackWorld {
    fn now(&mut self) -> f64 {
        self.t_epoch.elapsed().as_secs_f64()
    }

    fn sleep(&mut self, seconds: f64) {
        if seconds > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(seconds));
        }
    }

    fn abort(&mut self) -> bool {
        self.ctx.run.stop_requested.load(Ordering::SeqCst)
    }

    fn paused(&mut self) -> bool {
        self.ctx.run.paused.load(Ordering::SeqCst)
    }

    fn wait_pause(&mut self) -> Option<f64> {
        if !self.paused() {
            return Some(0.0);
        }
        let p0 = Instant::now();
        while self.paused() {
            if self.abort() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let dt = p0.elapsed().as_secs_f64();
        self.paused_sec += dt;
        Some(dt)
    }

    fn is_window_active(&mut self, title: &str) -> bool {
        self.ctx.ports.window.is_window_active(title)
    }

    fn find_window(&mut self, title: &str) -> bool {
        self.ctx.ports.window.find_window(title)
    }

    fn focus_window(&mut self, title: &str) {
        let _ = self.ctx.ports.window.focus_window(title);
    }

    fn window_rect(&mut self, title: Option<&str>) -> Option<Region> {
        self.ctx.ports.window.window_rect(title)
    }

    fn move_smooth(&mut self, x: i64, y: i64, duration: f64, steps: i64) {
        self.ctx.ports.input.move_smooth(x, y, duration, steps);
    }

    fn mouse(&mut self, right: bool, down: bool) {
        if down && self.ctx.osd_visual_enabled.load(Ordering::Relaxed) {
            let click_point = self.ctx.ports.input.cursor_pos();
            self.ctx.events.emit(AppEvent::DetectionVisual {
                label: if right {
                    "Clique direito".into()
                } else {
                    "Clique".into()
                },
                score: 0.0,
                rect: None,
                click_point,
            });
        }
        self.ctx.ports.input.mouse(right, down);
    }

    fn key(&mut self, vk: i64, down: bool) {
        self.ctx.ports.input.key(vk, down);
    }

    fn wheel(&mut self, steps: i64) {
        self.ctx.ports.input.wheel(steps);
    }

    fn wait_marker(&mut self, ev: &Value, title: Option<&str>) -> (Option<bool>, f64) {
        let start = Instant::now();
        let button = py_str(ev.get("botao").or(Some(&Value::String(String::new()))));
        let wait_disappear = py_str(ev.get("ate").or(Some(&Value::String("aparecer".into()))))
            .eq_ignore_ascii_case("sumir");
        let timeout = ev.get("timeout").and_then(as_f64).unwrap_or(30.0).max(0.5);
        let filter = vec![button];

        loop {
            if self.abort() {
                return (None, start.elapsed().as_secs_f64());
            }
            let region = title.and_then(|t| self.window_rect(Some(t)));
            let hits = self.detect_buttons(region, &filter);
            let matched = if wait_disappear {
                hits.is_empty()
            } else {
                !hits.is_empty()
            };
            if matched {
                return (Some(true), start.elapsed().as_secs_f64());
            }
            if start.elapsed().as_secs_f64() >= timeout {
                return (Some(false), start.elapsed().as_secs_f64());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn alert(&mut self, title: &str, detail: &str) {
        self.ctx.ports.notifier.notify(title, detail);
    }

    fn check_resolution(&mut self, data: &Map<String, Value>, _title: Option<&str>) -> Vec<String> {
        let Some(arr) = data.get("tela").and_then(Value::as_array) else {
            return vec![];
        };
        if arr.len() != 2 {
            return vec![];
        }
        let cur = self.ctx.ports.capture.virtual_screen_rect();
        let rec_w = arr[0].as_i64().unwrap_or(cur.2);
        let rec_h = arr[1].as_i64().unwrap_or(cur.3);
        if (rec_w, rec_h) == (cur.2, cur.3) {
            vec![]
        } else {
            vec![format!(
                "gravado em {rec_w}x{rec_h}, tela atual {}x{}",
                cur.2, cur.3
            )]
        }
    }

    fn sound(&mut self, event: &str) {
        self.ctx.play_cue(event, false);
    }

    fn log(&mut self, text: &str) {
        self.ctx.emit_log("reproduzir", text);
    }

    fn click_done(&mut self, button: &str, is_drag: bool) {
        let map = if is_drag {
            &mut self.drags
        } else {
            &mut self.clicks
        };
        *map.entry(button.to_string()).or_insert(0) += 1;
        self.last_action = Some(if is_drag {
            format!("Arrasto: {button}")
        } else {
            button.to_string()
        });
        self.emit_status_throttled(false);
    }

    fn new_match(&mut self) {
        self.matches += 1;
        self.emit_status_throttled(true);
    }

    fn watcher_names(&mut self) -> Vec<String> {
        self.watcher_labels.clone()
    }

    fn watcher_start(&mut self) {
        self.stop_watcher_thread();
        if self.watcher_labels.is_empty() {
            return;
        }
        let shared = Arc::new(WatcherShared::default());
        let s_bg = Arc::clone(&shared);
        let ctx_bg = self.ctx.clone();
        let filter = self.watcher_labels.clone();
        let restart_labels = self.restart_labels.clone();
        let confidence = self.confidence;
        let capture_mode = self.ctx.capture_mode();
        let t_epoch = self.t_epoch;

        let handle = std::thread::Builder::new()
            .name("autoclick-watcher".into())
            .spawn(move || {
                let mut scale_cfg = ScaleConfig::default();
                while !s_bg.stop.load(Ordering::Relaxed)
                    && !ctx_bg.run.stop_requested.load(Ordering::Relaxed)
                {
                    let all_tpls = load_active_templates(&ctx_bg);
                    let tpls: Vec<_> = all_tpls
                        .iter()
                        .filter(|(n, _)| filter.contains(n))
                        .cloned()
                        .collect();
                    if !tpls.is_empty()
                        && let Ok((img, origin)) = ctx_bg.ports.capture.capture(None, capture_mode)
                    {
                        let hits = detect_with_pool(
                            &ctx_bg.vision_pool,
                            img,
                            &tpls,
                            confidence,
                            &mut scale_cfg,
                            t_epoch.elapsed().as_secs_f64(),
                        );
                        if let Some(hit) = hits.into_iter().next() {
                            s_bg.busy.store(true, Ordering::SeqCst);
                            let (cx, cy) = hit.center();
                            if ctx_bg.osd_visual_enabled.load(Ordering::Relaxed) {
                                ctx_bg.events.emit(AppEvent::DetectionVisual {
                                    label: hit.label.clone(),
                                    score: hit.score,
                                    rect: Some((origin.0 + hit.x, origin.1 + hit.y, hit.w, hit.h)),
                                    click_point: (origin.0 + cx, origin.1 + cy),
                                });
                            }
                            ctx_bg
                                .ports
                                .input
                                .move_smooth(origin.0 + cx, origin.1 + cy, 0.12, 8);
                            ctx_bg.ports.input.mouse(false, true);
                            std::thread::sleep(Duration::from_millis(60));
                            ctx_bg.ports.input.mouse(false, false);
                            s_bg.clicks.fetch_add(1, Ordering::Relaxed);
                            if restart_labels.contains(&hit.label)
                                && let Ok(mut rg) = s_bg.restart.lock()
                            {
                                *rg = Some(hit.label);
                            }
                            s_bg.busy.store(false, Ordering::SeqCst);
                            s_bg.wake.1.notify_all();
                        }
                    }
                    if let Ok(g) = s_bg.wake.0.lock() {
                        if !*g {
                            let _ = s_bg.wake.1.wait_timeout(g, Duration::from_millis(350));
                        }
                    } else {
                        std::thread::sleep(Duration::from_millis(350));
                    }
                }
                s_bg.busy.store(false, Ordering::SeqCst);
                s_bg.wake.1.notify_all();
            })
            .ok();
        self.watcher_shared = Some(shared);
        self.watcher_thread = handle;
    }

    fn watcher_stop(&mut self) {
        self.stop_watcher_thread();
    }

    fn watcher_wait_free(&mut self) -> Option<f64> {
        let Some(shared) = self.watcher_shared.clone() else {
            return Some(0.0);
        };
        if !shared.busy.load(Ordering::Relaxed) {
            return Some(0.0);
        }
        let start = Instant::now();
        while shared.busy.load(Ordering::Relaxed) {
            if self.abort() {
                return None;
            }
            if let Ok(g) = shared.wake.0.lock() {
                let _ = shared.wake.1.wait_timeout(g, Duration::from_millis(50));
            } else {
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        Some(start.elapsed().as_secs_f64())
    }

    fn watcher_take_restart(&mut self) -> Option<String> {
        let shared = self.watcher_shared.as_ref()?;
        shared.restart.lock().ok().and_then(|mut g| g.take())
    }

    fn watcher_clicks(&mut self) -> i64 {
        let bg = self
            .watcher_shared
            .as_ref()
            .map_or(0, |s| s.clicks.load(Ordering::Relaxed));
        self.watcher_clicks + bg
    }
}

pub fn start_playback(ctx: &Arc<AppContext>, args: PlaybackStartArgs) -> Result<(), String> {
    let slug = ctx.active_game_slug();
    let cfg = ctx.load_config();
    let script_name = args
        .script
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("principal");
    let script_name_owned = script_name.to_string();
    let rec_path = script_path(&ctx.routine_path(&slug), script_name);
    let (data, _) = load_recording(&rec_path)?;

    ctx.run.try_start("reproduzir")?;
    ctx.emit_run_state("reproduzir", true, false);
    let botoes_dir = ctx.game_dir(&slug).join("botoes");
    let op = PlaybackOptions {
        velocidade: args
            .velocidade
            .unwrap_or_else(|| get_number(&cfg, "velocidade", 1.0)),
        atraso: args
            .atraso
            .unwrap_or_else(|| get_number(&cfg, "atraso", 3.0)),
        loop_: args.loop_count,
        pausa_loop: args
            .pausa_loop
            .unwrap_or_else(|| get_number(&cfg, "pausa_loop", 1.0)),
        janela: args.janela.or_else(|| {
            let j = get_free_text(&cfg, "janela");
            (!j.is_empty()).then(|| j.to_string())
        }),
        checar_janela: args
            .checar_janela
            .unwrap_or_else(|| get_bool(&cfg, "checar_janela", true)),
        espera_janela: 60.0,
        teclas: args
            .teclas
            .unwrap_or_else(|| get_bool(&cfg, "teclado", true)),
        pasta: botoes_dir.display().to_string(),
        auto_detect: args.auto_detect.unwrap_or(true),
        som: true,
        nome_parar: get_hotkey(&cfg, "parar").to_string(),
        manter_teclas: false,
    };

    let ctx_bg = ctx.clone();
    std::thread::Builder::new()
        .name("autoclick-playback".into())
        .spawn(move || {
            let t0 = Instant::now();
            let mut world = LivePlaybackWorld::new(ctx_bg.clone(), &slug);
            world.script_label = script_name_owned;
            let outcome = play_recording(&data, &op, &mut world);
            let motivo = match outcome {
                Ok(r) => r.as_str().to_string(),
                Err(e) => {
                    ctx_bg.emit_log("reproduzir", format!("Erro: {e}"));
                    format!("erro: {e}")
                }
            };
            let total_actions: i64 =
                world.clicks.values().sum::<i64>() + world.drags.values().sum::<i64>();
            if let Err(e) = append_session(
                &history_file_path(&ctx_bg.base_dir),
                &SessionRecord {
                    modo: "reproduzir".into(),
                    motivo: motivo.clone(),
                    jogo: slug,
                    segundos: t0.elapsed().as_secs_f64(),
                    pausado_seg: world.paused_sec,
                    acoes: total_actions,
                    partidas: world.matches,
                    cliques: std::mem::take(&mut world.clicks),
                    arrastos: std::mem::take(&mut world.drags),
                    falhas: BTreeMap::default(),
                },
            ) {
                ctx_bg.emit_log(
                    "reproduzir",
                    format!("⚠ Não consegui gravar o histórico: {e}"),
                );
            }
            ctx_bg.run.finish();
            ctx_bg.events.emit(AppEvent::Finished {
                modo: "reproduzir".into(),
                motivo,
            });
        })
        .map_err(|e| {
            ctx.run.finish();
            format!("Falha ao iniciar thread de reprodução: {e}")
        })?;
    Ok(())
}

pub fn play_editor_slice_sync(
    ctx: Arc<AppContext>,
    events: &[Value],
    from: usize,
    to: usize,
) -> Result<(), String> {
    let mut d = Map::new();
    d.insert("eventos".into(), Value::Array(events.to_vec()));
    let cfg = ctx.load_config();
    let slug = ctx.active_game_slug();
    let op = PlaybackOptions {
        checar_janela: false,
        auto_detect: false,
        nome_parar: get_hotkey(&cfg, "parar").to_string(),
        ..PlaybackOptions::default()
    };
    let mut world = LivePlaybackWorld::new(ctx, &slug);
    let _ = play_slice(&d, from, to, &op, &mut world)?;
    let _ = truthy(&Value::Null);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_editor_batch_sync(
    ctx: &Arc<AppContext>,
    mut dados: Map<String, Value>,
    lista: &[Value],
    de: usize,
    ate: usize,
    countdown: i64,
    on_hide: Option<Box<dyn FnOnce() + Send>>,
    on_show: Option<Box<dyn FnOnce() + Send>>,
    voltar: bool,
    report_de: usize,
    report_ate: usize,
    aviso: Option<String>,
) -> Result<EditorStepResult, String> {
    ctx.run
        .try_start("reproduzir")
        .map_err(|_| "Já há uma gravação ou reprodução em andamento.".to_string())?;
    ctx.emit_run_state("reproduzir", true, false);
    if let Some(hide) = on_hide {
        hide();
    }

    let cfg = ctx.load_config();
    let slug = ctx.active_game_slug();
    let botoes_dir = ctx.game_dir(&slug).join("botoes");
    let cfg_janela = {
        let j = get_free_text(&cfg, "janela").trim().to_string();
        (!j.is_empty()).then_some(j)
    };
    let op = PlaybackOptions {
        velocidade: get_number(&cfg, "velocidade", 1.0),
        atraso: countdown.clamp(0, 60) as f64,
        loop_: None,
        pausa_loop: 0.0,
        janela: cfg_janela.clone(),
        checar_janela: get_bool(&cfg, "checar_janela", true),
        espera_janela: 60.0,
        teclas: true,
        pasta: botoes_dir.display().to_string(),
        auto_detect: false,
        som: false,
        nome_parar: get_hotkey(&cfg, "parar").to_string(),
        manter_teclas: true,
    };
    dados.insert("eventos".into(), Value::Array(lista.to_vec()));

    let titulo = cfg_janela.or_else(|| {
        dados
            .get("janela")
            .and_then(|j| j.get("titulo"))
            .and_then(Value::as_str)
            .map(String::from)
    });

    let mut world = LivePlaybackWorld::new(ctx.clone(), &slug);
    let r = play_slice(&dados, de, ate, &op, &mut world);
    let (ok, motivo) = match &r {
        Ok(RunOutcome::Completed) => (true, String::new()),
        Ok(RunOutcome::Interrupted) => (false, "interrompido".to_string()),
        Ok(RunOutcome::Failed) => (false, "falhou".to_string()),
        Err(x) => (false, x.clone()),
    };

    if ok {
        if let Ok(mut p) = EDITOR_HELD_KEYS.lock() {
            for ev in &lista[de..=ate] {
                if ev.get("tipo").and_then(Value::as_str) == Some("tecla") {
                    let vk = ev.get("vk").and_then(as_f64).unwrap_or(0.0) as i64;
                    if ev.get("estado").and_then(Value::as_str) == Some("baixo") {
                        p.insert(vk);
                    } else {
                        p.remove(&vk);
                    }
                }
            }
        }
    } else {
        release_editor_held_keys(ctx);
    }

    let rect = titulo
        .as_deref()
        .and_then(|t| ctx.ports.window.window_rect(Some(t)));
    let esperado = lista[de..=ate]
        .iter()
        .find(|ev| {
            matches!(
                ev.get("tipo").and_then(Value::as_str),
                Some("clique" | "arrasto" | "roda")
            )
        })
        .map(|ev| event_point(ev, "", rect));
    let cursor = ctx.ports.input.cursor_pos();
    let janela_ativa = titulo
        .as_deref()
        .is_none_or(|t| ctx.ports.window.is_window_active(t));

    if let Some(show) = on_show {
        show();
    }
    ctx.run.finish();
    ctx.events.emit(AppEvent::Finished {
        modo: "reproduzir".into(),
        motivo: motivo.clone(),
    });
    if !ok && !motivo.is_empty() {
        ctx.emit_log("reproduzir", format!("⚠ Passo a passo: {motivo}"));
    }
    Ok(EditorStepResult {
        ok,
        motivo,
        de: report_de,
        ate: report_ate,
        esperado,
        cursor,
        janela_ativa,
        voltar,
        aviso,
        sem_acao: false,
    })
}

/// Runs `de..=ate` of the in-memory event list in the live game window, preserving script `"janela"`,
/// hiding/restoring the app window via callbacks, and tracking held keys.
#[allow(clippy::too_many_arguments)]
pub fn run_editor_step_sync(
    ctx: &Arc<AppContext>,
    script_name: &str,
    events: &[Value],
    de: usize,
    ate: usize,
    countdown: i64,
    on_hide: Option<Box<dyn FnOnce() + Send>>,
    on_show: Option<Box<dyn FnOnce() + Send>>,
) -> Result<EditorStepResult, String> {
    let slug = ctx.active_game_slug();
    let path = script_path(&ctx.routine_path(&slug), script_name);
    let (dados, _) = load_recording(&path)?;
    if events.is_empty() || de >= events.len() || ate < de {
        return Err("Selecione o evento a executar.".into());
    }
    let ate = ate.min(events.len() - 1);
    run_editor_batch_sync(
        ctx, dados, events, de, ate, countdown, on_hide, on_show, false, de, ate, None,
    )
}

/// Executes the real inverse of `events[index]` in the live game window (opposite key for same
/// duration, inverted mouse wheel; clicks/presses return an informative `aviso` without running).
pub fn run_editor_undo_step_sync(
    ctx: &Arc<AppContext>,
    script_name: &str,
    events: &[Value],
    index: usize,
    countdown: i64,
    on_hide: Option<Box<dyn FnOnce() + Send>>,
    on_show: Option<Box<dyn FnOnce() + Send>>,
) -> Result<EditorStepResult, String> {
    let slug = ctx.active_game_slug();
    let path = script_path(&ctx.routine_path(&slug), script_name);
    let (dados, _) = load_recording(&path)?;
    let (inv_list, aviso) =
        crate::recording_service::compute_inverse_for_event(ctx, events, index)?;
    if inv_list.is_empty() {
        let cfg = ctx.load_config();
        let cfg_janela = {
            let j = get_free_text(&cfg, "janela").trim().to_string();
            (!j.is_empty()).then_some(j)
        };
        let titulo = cfg_janela.or_else(|| {
            dados
                .get("janela")
                .and_then(|j| j.get("titulo"))
                .and_then(Value::as_str)
                .map(String::from)
        });
        let cursor = ctx.ports.input.cursor_pos();
        let janela_ativa = titulo
            .as_deref()
            .is_none_or(|t| ctx.ports.window.is_window_active(t));
        return Ok(EditorStepResult {
            ok: true,
            motivo: String::new(),
            de: index,
            ate: index,
            esperado: None,
            cursor,
            janela_ativa,
            voltar: true,
            aviso,
            sem_acao: true,
        });
    }
    let ate = inv_list.len() - 1;
    run_editor_batch_sync(
        ctx, dados, &inv_list, 0, ate, countdown, on_hide, on_show, true, index, index, aviso,
    )
}
