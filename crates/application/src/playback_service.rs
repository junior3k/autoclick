//! Playback service with real vision wired into `wait_marker` and `auto_detect` watcher.

use crate::ports::AppEvent;
use crate::state::AppContext;
use crate::tools_service::load_active_templates;
use autoclick_domain::config::{get_bool, get_free_text, get_hotkey, get_number};
use autoclick_domain::history::SessionRecord;
use autoclick_domain::playback::{PlaybackOptions, PlaybackWorld, play_recording, play_slice};
use autoclick_domain::py::{as_f64, py_str, truthy};
use autoclick_domain::vision_types::{LabeledHit, Region};
use autoclick_storage::buttons_store::load_merged_rules;
use autoclick_storage::history_store::{append_session, history_file_path};
use autoclick_storage::scripts_store::{load_recording, script_path};
use autoclick_vision::matcher::{ScaleConfig, detect_with_pool};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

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
}

impl LivePlaybackWorld {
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
            // watcher_labels populated from rules with auto_detect: true
        }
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
    }

    fn new_match(&mut self) {
        self.matches += 1;
    }

    fn watcher_names(&mut self) -> Vec<String> {
        self.watcher_labels.clone()
    }

    fn watcher_wait_free(&mut self) -> Option<f64> {
        if self.watcher_labels.is_empty() {
            return Some(0.0);
        }
        let start = Instant::now();
        let filter = self.watcher_labels.clone();
        loop {
            if self.abort() {
                return None;
            }
            let hits = self.detect_buttons(None, &filter);
            if hits.is_empty() {
                return Some(start.elapsed().as_secs_f64());
            }
            if let Some((hit, origin)) = hits.first() {
                let (cx, cy) = hit.center();
                self.ctx
                    .ports
                    .input
                    .move_smooth(origin.0 + cx, origin.1 + cy, 0.12, 8);
                self.ctx.ports.input.mouse(false, true);
                std::thread::sleep(Duration::from_millis(60));
                self.ctx.ports.input.mouse(false, false);
                self.watcher_clicks += 1;
                *self.clicks.entry(hit.label.clone()).or_insert(0) += 1;
                if self.restart_labels.contains(&hit.label) {
                    return Some(start.elapsed().as_secs_f64());
                }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn watcher_take_restart(&mut self) -> Option<String> {
        if self.restart_labels.is_empty() {
            return None;
        }
        let filter = self.restart_labels.clone();
        let hits = self.detect_buttons(None, &filter);
        let (hit, origin) = hits.into_iter().next()?;
        let (cx, cy) = hit.center();
        self.ctx
            .ports
            .input
            .move_smooth(origin.0 + cx, origin.1 + cy, 0.12, 8);
        self.ctx.ports.input.mouse(false, true);
        std::thread::sleep(Duration::from_millis(60));
        self.ctx.ports.input.mouse(false, false);
        self.watcher_clicks += 1;
        Some(hit.label)
    }

    fn watcher_clicks(&mut self) -> i64 {
        self.watcher_clicks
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
                    cliques: world.clicks,
                    arrastos: world.drags,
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
