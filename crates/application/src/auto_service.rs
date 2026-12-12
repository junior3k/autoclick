//! Automatic scanner service with real telemetry persistence, relative log path fix, and webhooks.

use crate::ports::AppEvent;
use crate::state::AppContext;
use crate::tools_service::load_active_templates;
use autoclick_domain::conditions::parse_flow_from_object;
use autoclick_domain::config::{get_bool, get_free_text, get_number, get_text};
use autoclick_domain::history::SessionRecord;
use autoclick_domain::robustness::{SessionReport, build_webhook_request, redact_secret};
use autoclick_domain::rules::{CSV_HEADER, Rules, format_csv_row};
use autoclick_domain::scanner::{
    AutoScanner, ClickRequest, FrameImage, ScannerOptions, ScannerScene, ScannerStatus,
};
use autoclick_domain::text::{find_text_exact_words, find_text_in_line};
use autoclick_domain::vision_types::{LabeledHit, Region, dedupe_hits};
use autoclick_storage::buttons_store::{
    load_buttons_raw, load_merged_rules, load_window_from_buttons,
};
use autoclick_storage::history_store::{append_session, history_file_path};
use autoclick_vision::image_io::{BgrImage, encode_png};
use autoclick_vision::matcher::{ScaleConfig, detect_with_pool};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct AutoStartArgs {
    pub modo: Option<String>,
    pub intervalo: Option<f64>,
    pub cooldown: Option<f64>,
    pub confianca: Option<f64>,
    pub variacao: Option<f64>,
    pub max_cliques: Option<i64>,
    pub duracao: Option<f64>,
    pub janela: Option<String>,
    pub palavras: Option<String>,
}

struct LiveScannerScene {
    ctx: Arc<AppContext>,
    t_epoch: Instant,
    mode: String,
    confidence: f64,
    words: Vec<String>,
    scale_cfg: ScaleConfig,
    csv_file: Option<File>,
    webhook: String,
    paused_sec: f64,
}

impl LiveScannerScene {
    fn resolve_relative_to_base(base: &Path, raw: &str) -> PathBuf {
        let p = Path::new(raw.trim());
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            base.join(p)
        }
    }
}

impl ScannerScene for LiveScannerScene {
    fn now(&mut self) -> f64 {
        self.t_epoch.elapsed().as_secs_f64()
    }

    fn sleep(&mut self, seconds: f64) {
        if seconds > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(seconds));
        }
    }

    fn stop_requested(&mut self) -> bool {
        self.ctx.run.stop_requested.load(Ordering::SeqCst)
    }

    fn wait_pause(&mut self) -> Option<f64> {
        let paused = self.ctx.run.paused.load(Ordering::SeqCst);
        if !paused {
            return Some(0.0);
        }
        let p0 = Instant::now();
        while self.ctx.run.paused.load(Ordering::SeqCst) {
            if self.stop_requested() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let dt = p0.elapsed().as_secs_f64();
        self.paused_sec += dt;
        Some(dt)
    }

    fn window_rect(&mut self, title: &str) -> Option<Region> {
        self.ctx.ports.window.window_rect(Some(title))
    }

    fn window_resized(&mut self, ratio: f64) {
        self.scale_cfg.on_window_resized(ratio);
    }

    fn scale_current(&mut self) -> Option<f64> {
        self.scale_cfg.current_scale()
    }

    fn capture(&mut self, region: Option<Region>) -> Result<(FrameImage, (i64, i64)), String> {
        let (img, origin) = self
            .ctx
            .ports
            .capture
            .capture(region, self.ctx.capture_mode())?;
        Ok((img.to_frame_image(), origin))
    }

    fn detect(&mut self, img: &FrameImage, now: f64) -> Result<Vec<LabeledHit>, String> {
        let bgr = BgrImage::from_frame_image(img);
        let mut hits = Vec::new();
        if (self.mode == "texto" || self.mode == "auto") && !self.words.is_empty() {
            let lines = self.ctx.ports.ocr.read_lines(&bgr)?;
            if self.mode == "auto" {
                hits.extend(find_text_in_line(&lines, &self.words));
            } else {
                hits.extend(find_text_exact_words(&lines, &self.words));
            }
        }
        if self.mode == "imagem" || self.mode == "auto" {
            let tpls = load_active_templates(&self.ctx);
            if !tpls.is_empty() {
                hits.extend(detect_with_pool(
                    &self.ctx.vision_pool,
                    bgr,
                    &tpls,
                    self.confidence,
                    &mut self.scale_cfg,
                    now,
                ));
            }
        }
        Ok(dedupe_hits(hits, 15))
    }

    fn inside_screen(&mut self, point: (i64, i64)) -> bool {
        let r = self.ctx.ports.capture.virtual_screen_rect();
        point.0 >= r.0 && point.1 >= r.1 && point.0 < r.0 + r.2 && point.1 < r.1 + r.3
    }

    fn click(&mut self, req: &ClickRequest) -> Result<bool, String> {
        if let Some(t) = self
            .ctx
            .ports
            .window
            .window_title_at(req.alvo.0, req.alvo.1)
            && req.foco
        {
            let _ = self.ctx.ports.window.focus_window(&t);
        }
        self.ctx
            .ports
            .input
            .move_smooth(req.alvo.0, req.alvo.1, 0.14, 10);
        if req.espera_hover > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(req.espera_hover));
        }
        self.ctx.ports.input.mouse(false, true);
        if let Some(dst) = req.arrastar_para {
            std::thread::sleep(Duration::from_secs_f64(req.hold.max(0.1)));
            self.ctx.ports.input.move_smooth(dst.0, dst.1, 0.25, 16);
            std::thread::sleep(Duration::from_millis(60));
        } else {
            std::thread::sleep(Duration::from_secs_f64(req.hold.max(0.04)));
        }
        self.ctx.ports.input.mouse(false, false);
        if req.estacionar
            && let Some(p) = req.destino_estacionar
        {
            self.ctx.ports.input.move_smooth(p.0, p.1, 0.08, 6);
        }
        Ok(true)
    }

    fn preview(&mut self, img: &FrameImage, _hits: &[LabeledHit]) {
        let bgr = BgrImage::from_frame_image(img);
        if let Ok(png) = encode_png(&bgr)
            && let Ok(mut g) = self.ctx.last_preview_png.lock()
        {
            *g = Some(png);
            let ts = chrono::Utc::now().timestamp_millis();
            self.ctx.events.emit(AppEvent::PreviewUpdated {
                url: crate::state::preview_url(&format!("live/screen.png?t={ts}")),
            });
        }
    }

    fn log(&mut self, text: &str) {
        self.ctx.emit_log("automatico", text);
    }

    fn log_csv_row(&mut self, row: &str) {
        if let Some(ref mut f) = self.csv_file {
            let _ = f.write_all(row.as_bytes());
        }
    }

    fn alert(&mut self, reason: &str, text: &str, _region: Option<Region>) {
        self.ctx.ports.notifier.notify(reason, text);
        if !self.webhook.is_empty()
            && let Ok(req) = build_webhook_request(&self.webhook, reason, text)
            && let Err(e) = self.ctx.ports.http.post_json(&req.url, &req.body)
        {
            let clean = redact_secret(&e, &self.webhook);
            self.ctx
                .emit_log("automatico", format!("Aviso: webhook falhou ({clean})."));
        }
    }

    fn status(&mut self, s: &ScannerStatus) {
        self.ctx.events.emit(AppEvent::Status {
            modo: "automatico".into(),
            rodando: true,
            pausado: self.ctx.run.paused.load(Ordering::SeqCst),
            segundos: s.segundos,
            partida: s.partida,
            acoes: s.acoes,
            ultimo: s.ultimo.clone(),
            etapa: s.etapa.clone(),
            escala: s.escala,
            avisos: s.avisos,
        });
    }
}

pub fn start_auto(ctx: &Arc<AppContext>, args: AutoStartArgs) -> Result<(), String> {
    let slug = ctx.active_game_slug();
    let cfg = ctx.load_config();
    let (cfg_path, gen_path) = ctx.buttons_config_paths(&slug);
    let rules: Rules = load_merged_rules(&cfg_path, gen_path.as_deref())?;
    let flow = if cfg_path.is_file() {
        let raw = load_buttons_raw(&cfg_path)?;
        parse_flow_from_object(&raw, &cfg_path.display().to_string(), 0.0)?
    } else {
        None
    };

    let janela = args
        .janela
        .or_else(|| {
            let j = get_free_text(&cfg, "janela");
            (!j.is_empty()).then(|| j.to_string())
        })
        .or_else(|| load_window_from_buttons(&cfg_path));

    let mode = args
        .modo
        .unwrap_or_else(|| get_text(&cfg, "modo_auto", "imagem").to_string());
    let words_raw = args
        .palavras
        .unwrap_or_else(|| get_free_text(&cfg, "palavras").to_string());
    let words: Vec<String> = words_raw
        .split([',', ';'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let op = ScannerOptions {
        titulo_janela: janela,
        intervalo: args
            .intervalo
            .unwrap_or_else(|| get_number(&cfg, "intervalo", 1.5)),
        cooldown: args
            .cooldown
            .unwrap_or_else(|| get_number(&cfg, "cooldown", 10.0)),
        max_cliques: args
            .max_cliques
            .unwrap_or_else(|| get_number(&cfg, "max_cliques", 0.0) as i64),
        duracao: args
            .duracao
            .unwrap_or_else(|| get_number(&cfg, "duracao_auto", 0.0)),
        variacao: args
            .variacao
            .unwrap_or_else(|| get_number(&cfg, "variacao", 0.0)),
        janela_max: get_number(&cfg, "janela_max", 120.0),
        inatividade: get_number(&cfg, "inatividade", 0.0),
        ao_travar: get_text(&cfg, "ao_travar", "avisar").to_string(),
        tela_parada: get_number(&cfg, "tela_parada", 0.0),
        foco: get_bool(&cfg, "checar_janela", true),
        imagem: mode != "texto",
        ..ScannerOptions::default()
    };

    let confidence = args
        .confianca
        .unwrap_or_else(|| get_number(&cfg, "confianca", 0.8));
    let log_rel = get_free_text(&cfg, "log").to_string();
    let relatorio_rel = get_free_text(&cfg, "relatorio").to_string();
    let webhook = get_free_text(&cfg, "webhook").to_string();

    ctx.run.try_start("automatico")?;
    ctx.emit_run_state("automatico", true, false);

    let ctx_bg = ctx.clone();
    std::thread::Builder::new()
        .name("autoclick-auto".into())
        .spawn(move || {
            let csv_file = if log_rel.is_empty() {
                None
            } else {
                let p = LiveScannerScene::resolve_relative_to_base(&ctx_bg.base_dir, &log_rel);
                if let Some(par) = p.parent() {
                    let _ = std::fs::create_dir_all(par);
                }
                let need_hdr = !p.is_file();
                OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&p)
                    .ok()
                    .map(|mut f| {
                        if need_hdr {
                            let hdr: Vec<String> =
                                CSV_HEADER.iter().map(|s| (*s).to_string()).collect();
                            let _ = f.write_all(format_csv_row(&hdr).as_bytes());
                        }
                        f
                    })
            };

            let modo_nome = match mode.as_str() {
                "texto" => "Texto",
                "auto" => "Automático",
                _ => "Imagem",
            };
            ctx_bg.emit_log("automatico", format!("▶ Automático ({modo_nome}) ligado."));

            let mut scene = LiveScannerScene {
                ctx: ctx_bg.clone(),
                t_epoch: Instant::now(),
                mode,
                confidence,
                words,
                scale_cfg: ScaleConfig::default(),
                csv_file,
                webhook,
                paused_sec: 0.0,
            };

            let started_iso = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
            let outcome = AutoScanner::new(op, rules, flow, 0.0, None).run(&mut scene);

            let report = SessionReport {
                inicio: started_iso,
                duracao: outcome.duracao,
                pausado: outcome.pausado,
                partidas: outcome.telemetria.partidas,
                total_acoes: outcome.acoes,
                cliques: outcome.telemetria.cliques.clone(),
                arrastos: outcome.telemetria.arrastos.clone(),
                falhas: outcome.telemetria.falhas.clone(),
                avisos: outcome.telemetria.avisos.clone(),
                motivo: outcome.motivo.clone(),
            };
            if !relatorio_rel.is_empty() {
                let rp =
                    LiveScannerScene::resolve_relative_to_base(&ctx_bg.base_dir, &relatorio_rel);
                if let Some(par) = rp.parent() {
                    let _ = std::fs::create_dir_all(par);
                }
                match std::fs::write(&rp, report.format_for_path(&relatorio_rel)) {
                    Ok(()) => {
                        ctx_bg
                            .emit_log("automatico", format!("Relatório salvo em {}", rp.display()));
                    }
                    Err(e) => {
                        ctx_bg.emit_log(
                            "automatico",
                            format!("⚠ Não consegui salvar o relatório ({e})"),
                        );
                    }
                }
            }

            if let Err(e) = append_session(
                &history_file_path(&ctx_bg.base_dir),
                &SessionRecord {
                    modo: "automatico".into(),
                    motivo: outcome.motivo.clone(),
                    jogo: slug,
                    segundos: outcome.duracao,
                    pausado_seg: outcome.pausado,
                    acoes: outcome.acoes,
                    partidas: outcome.telemetria.partidas,
                    cliques: outcome.telemetria.cliques,
                    arrastos: outcome.telemetria.arrastos,
                    falhas: outcome.telemetria.falhas,
                },
            ) {
                ctx_bg.emit_log(
                    "automatico",
                    format!("⚠ Não consegui gravar o histórico: {e}"),
                );
            }

            if !matches!(outcome.motivo.as_str(), "concluído" | "parado") {
                ctx_bg.emit_log(
                    "automatico",
                    format!("⚠ Automático encerrado: {}.", outcome.motivo),
                );
            }

            ctx_bg.run.finish();
            ctx_bg.events.emit(AppEvent::Finished {
                modo: "automatico".into(),
                motivo: outcome.motivo,
            });
        })
        .map_err(|e| {
            ctx.run.finish();
            format!("Falha ao iniciar thread do modo Automático: {e}")
        })?;
    Ok(())
}
