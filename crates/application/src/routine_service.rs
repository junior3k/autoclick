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

pub const SIMULATE_HORIZON_SEC: f64 = 3600.0;
pub const SIMULATE_MAX_LINES: usize = 70;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct RoutineOverview {
    #[specta(skip)]
    pub rotina: RoutineMap,
    pub problemas: Vec<String>,
    pub previa: Vec<(f64, String)>,
}

#[must_use]
pub fn simulate_active_routine(ctx: &AppContext, rot: &RoutineMap) -> Vec<(f64, String)> {
    let slug = ctx.active_game_slug();
    let path = ctx.routine_path(&slug);
    let durations: BTreeMap<String, f64> = list_scripts(&path)
        .into_iter()
        .map(|s| (s.nome, s.segundos as f64))
        .collect();
    simulate_routine(rot, &durations, SIMULATE_HORIZON_SEC, SIMULATE_MAX_LINES)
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
    let previa = simulate_routine(&rot, &durations, SIMULATE_HORIZON_SEC, SIMULATE_MAX_LINES);
    RoutineOverview {
        rotina: rot,
        problemas,
        previa,
    }
}

pub fn save_active_routine_only(ctx: &AppContext, rot: &RoutineMap) -> Result<Vec<String>, String> {
    let slug = ctx.active_game_slug();
    let path = ctx.routine_path(&slug);
    save_routine(&path, rot).map_err(|e| e.to_string())?;
    let names: HashSet<String> = autoclick_storage::scripts_store::list_script_paths(&path)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    Ok(validate_routine(rot, Some(&names)))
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
    janela: Option<String>,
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
            let region = self
                .janela
                .as_deref()
                .and_then(|t| self.ctx.ports.window.window_rect(Some(t)));
            if let Ok((img, _)) = self
                .ctx
                .ports
                .capture
                .capture(region, self.ctx.capture_mode())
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
        let acoes =
            self.total_clicks.values().sum::<i64>() + self.total_drags.values().sum::<i64>();
        self.ctx.events.emit(AppEvent::Status {
            modo: "rotina".into(),
            rodando: true,
            pausado: self.ctx.run.paused.load(Ordering::SeqCst),
            segundos: self.t_epoch.elapsed().as_secs_f64(),
            partida: self.rounds,
            acoes,
            ultimo: None,
            etapa: Some(format!("Volta {round}")),
            escala: None,
            avisos: 0,
        });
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
        if self.janela.is_none() && !title.trim().is_empty() {
            self.janela = Some(title.trim().to_string());
        }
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
        world.script_label = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("rotina")
            .to_string();
        let res = play_recording(&data, &op, &mut world)?;
        for (k, v) in std::mem::take(&mut world.clicks) {
            *self.total_clicks.entry(k).or_insert(0) += v;
        }
        for (k, v) in std::mem::take(&mut world.drags) {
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
    let janela = op.janela.clone().or_else(|| {
        rot.get("janela")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    });

    let ctx_bg = ctx.clone();
    std::thread::Builder::new()
        .name("autoclick-routine".into())
        .spawn(move || {
            let t0 = Instant::now();
            let mut stage = LiveRoutineStage {
                ctx: ctx_bg.clone(),
                slug: slug.clone(),
                janela,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{
        EventSink, HotkeyConflict, HotkeyPort, HttpPort, HttpResponse, InputPort, NotifierPort,
        OcrPort, PlatformPorts, ScreenCapturePort, SoundPort, SystemDiagnostics, SystemInfoPort,
        WindowInfo, WindowPort,
    };
    use autoclick_domain::games::GENERAL_SLUG;
    use autoclick_domain::hotkey::Combo;
    use autoclick_domain::routine::default_routine;
    use autoclick_domain::text::OcrWord;
    use autoclick_domain::update::UpdateOffer;
    use autoclick_domain::vision_types::{CaptureMode, Region};
    use autoclick_storage::buttons_store::save_buttons_raw;
    use autoclick_vision::image_io::BgrImage;
    use serde_json::json;
    use std::sync::Mutex;

    struct RecordingCapture {
        frame: BgrImage,
        regions: Mutex<Vec<Option<Region>>>,
    }
    impl ScreenCapturePort for RecordingCapture {
        fn capture(
            &self,
            region: Option<Region>,
            _mode: CaptureMode,
        ) -> Result<(BgrImage, (i64, i64)), String> {
            self.regions.lock().unwrap().push(region);
            let origin = region.map_or((0, 0), |r| (r.0, r.1));
            Ok((self.frame.clone(), origin))
        }
        fn virtual_screen_rect(&self) -> Region {
            (0, 0, self.frame.w as i64, self.frame.h as i64)
        }
    }

    struct FixedWindow {
        rect: Region,
        queried: Mutex<Vec<Option<String>>>,
    }
    impl WindowPort for FixedWindow {
        fn list_windows(&self) -> Vec<WindowInfo> {
            vec![]
        }
        fn active_window_title(&self) -> Option<String> {
            Some("JogoAlvo".into())
        }
        fn window_title_at(&self, _: i64, _: i64) -> Option<String> {
            None
        }
        fn is_window_active(&self, _: &str) -> bool {
            true
        }
        fn find_window(&self, _: &str) -> bool {
            true
        }
        fn focus_window(&self, _: &str) -> bool {
            true
        }
        fn window_rect(&self, target: Option<&str>) -> Option<Region> {
            self.queried
                .lock()
                .unwrap()
                .push(target.map(str::to_string));
            if target == Some("JogoAlvo") {
                Some(self.rect)
            } else {
                None
            }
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
            vec![]
        }
        fn key_name(&self, _: i64) -> String {
            String::new()
        }
        fn move_smooth(&self, _: i64, _: i64, _: f64, _: i64) {}
        fn mouse(&self, _: bool, _: bool) {}
        fn key(&self, _: i64, _: bool) {}
        fn wheel(&self, _: i64) {}
        fn start_mouse_hook(&self) -> bool {
            true
        }
        fn stop_mouse_hook(&self) {}
        fn take_exact_click(&self, _: bool, _: bool) -> Option<(i64, i64)> {
            None
        }
        fn drain_wheel(&self) -> Vec<(i64, i64, i64)> {
            vec![]
        }
    }

    struct DummyOcr;
    impl OcrPort for DummyOcr {
        fn read_lines(&self, _: &BgrImage) -> Result<Vec<Vec<OcrWord>>, String> {
            Ok(vec![])
        }
    }
    struct DummyHttp;
    impl HttpPort for DummyHttp {
        fn get(&self, _: &str) -> Result<HttpResponse, String> {
            Err("offline".into())
        }
        fn post_json(&self, _: &str, _: &str) -> Result<HttpResponse, String> {
            Err("offline".into())
        }
    }
    struct DummySound;
    impl SoundPort for DummySound {
        fn play_wav(&self, _: &[u8]) {}
    }
    struct DummyHotkeys;
    impl HotkeyPort for DummyHotkeys {
        fn register_hotkeys(&self, _: Vec<(String, Combo)>) -> Vec<HotkeyConflict> {
            vec![]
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
                windows_version: "test".into(),
                build_number: 0,
                wgc_supported: false,
                webview2_version: None,
            }
        }
        fn install_update(&self, _: &Path, _: &[u8], _: &UpdateOffer) -> Result<(), String> {
            Ok(())
        }
    }
    struct DummyEvents;
    impl EventSink for DummyEvents {
        fn emit(&self, _: AppEvent) {}
    }

    fn textured_bgr(w: usize, h: usize) -> BgrImage {
        let mut bgr = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 3;
                bgr[i] = ((x * 17 + y * 31) % 256) as u8;
                bgr[i + 1] = ((x * 43 + y * 13) % 256) as u8;
                bgr[i + 2] = ((x * 7 + y * 59) % 256) as u8;
            }
        }
        BgrImage { w, h, bgr }
    }

    fn temp_test_dir(tag: &str) -> std::path::PathBuf {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("autoclick_routine_svc_{tag}_{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn simulation_uses_3600s_horizon_and_70_line_cap() {
        let dir = temp_test_dir("sim_horizon");
        let cap = Arc::new(RecordingCapture {
            frame: BgrImage::new(16, 16),
            regions: Mutex::new(vec![]),
        });
        let win = Arc::new(FixedWindow {
            rect: (10, 20, 100, 100),
            queried: Mutex::new(vec![]),
        });
        let ports = PlatformPorts {
            capture: cap,
            input: Arc::new(DummyInput),
            window: win,
            ocr: Arc::new(DummyOcr),
            http: Arc::new(DummyHttp),
            sound: Arc::new(DummySound),
            hotkeys: Arc::new(DummyHotkeys),
            notifier: Arc::new(DummyNotifier),
            sysinfo: Arc::new(DummySysInfo),
        };
        let ctx = AppContext::new(
            dir.clone(),
            dir.join("app.exe"),
            "0.43.2".into(),
            String::new(),
            String::new(),
            ports,
            Arc::new(DummyEvents),
        );

        let mut rot = default_routine();
        rot.insert(
            "itens".into(),
            json!([{"tipo": "esperar", "segundos": 100.0}]),
        );
        rot.insert("voltas".into(), json!(0));
        let lines = simulate_active_routine(&ctx, &rot);
        assert!(
            lines.iter().any(|(t, _)| *t > 300.0),
            "expected simulation horizon > 300s, got last t = {:?}",
            lines.last()
        );
        assert!(
            lines.len() >= 65 && lines.len() <= 71,
            "expected ~70 lines (+ continuation line), got {}",
            lines.len()
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wait_button_respects_configured_janela_rect() {
        let dir = temp_test_dir("wait_btn_win");
        let tmpl = textured_bgr(20, 20);
        let mut frame = BgrImage::new(80, 80);
        for y in 0..20 {
            for x in 0..20 {
                let s = (y * 20 + x) * 3;
                let d = ((y + 10) * 80 + (x + 10)) * 3;
                frame.bgr[d..d + 3].copy_from_slice(&tmpl.bgr[s..s + 3]);
            }
        }
        let expected_rect = (100, 200, 80, 80);
        let cap = Arc::new(RecordingCapture {
            frame,
            regions: Mutex::new(vec![]),
        });
        let win = Arc::new(FixedWindow {
            rect: expected_rect,
            queried: Mutex::new(vec![]),
        });
        let ports = PlatformPorts {
            capture: cap.clone(),
            input: Arc::new(DummyInput),
            window: win.clone(),
            ocr: Arc::new(DummyOcr),
            http: Arc::new(DummyHttp),
            sound: Arc::new(DummySound),
            hotkeys: Arc::new(DummyHotkeys),
            notifier: Arc::new(DummyNotifier),
            sysinfo: Arc::new(DummySysInfo),
        };
        let ctx = AppContext::new(
            dir.clone(),
            dir.join("app.exe"),
            "0.43.2".into(),
            String::new(),
            String::new(),
            ports,
            Arc::new(DummyEvents),
        );

        let png_path = ctx.game_dir(GENERAL_SLUG).join("botoes").join("ok.png");
        std::fs::create_dir_all(png_path.parent().unwrap()).unwrap();
        let mut rgb = vec![0u8; 20 * 20 * 3];
        for i in (0..tmpl.bgr.len()).step_by(3) {
            rgb[i] = tmpl.bgr[i + 2];
            rgb[i + 1] = tmpl.bgr[i + 1];
            rgb[i + 2] = tmpl.bgr[i];
        }
        image::save_buffer(&png_path, &rgb, 20, 20, image::ColorType::Rgb8).unwrap();
        let (cfg_path, _) = ctx.buttons_config_paths(GENERAL_SLUG);
        let mut raw = serde_json::Map::new();
        raw.insert("ok".into(), json!({"imagem": "ok.png", "acao": "clicar"}));
        save_buttons_raw(&cfg_path, &raw).unwrap();

        let mut stage = LiveRoutineStage {
            ctx: Arc::new(ctx),
            slug: GENERAL_SLUG.into(),
            janela: Some("JogoAlvo".into()),
            t_epoch: Instant::now(),
            scale_cfg: ScaleConfig::default(),
            confidence: 0.8,
            total_clicks: BTreeMap::new(),
            total_drags: BTreeMap::new(),
            rounds: 0,
            paused_sec: 0.0,
            stop_key: "F9".into(),
        };

        let found = stage.wait_button("ok", 1.0, "aparecer");
        assert_eq!(found, Some(true));
        let queried = win.queried.lock().unwrap().clone();
        assert_eq!(queried, vec![Some("JogoAlvo".to_string())]);
        let regions = cap.regions.lock().unwrap().clone();
        assert_eq!(regions, vec![Some(expected_rect)]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
