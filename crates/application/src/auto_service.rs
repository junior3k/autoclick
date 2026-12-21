//! Automatic scanner service with v0.42.3 parity: word splitting, scale config, pre-flight
//! validation, live/static annotated previews, alert notifications, and session summaries.

use crate::ports::AppEvent;
use crate::state::{AppContext, RawBgraFrame};
use crate::tools_service::load_active_templates;
use autoclick_domain::conditions::{FlowStateMachine, parse_flow_from_object};
use autoclick_domain::config::{get_bool, get_free_text, get_number, get_text};
use autoclick_domain::history::SessionRecord;
use autoclick_domain::robustness::{SessionReport, build_webhook_request, redact_secret};
use autoclick_domain::rules::{CSV_HEADER, Rules, format_csv_row};
use autoclick_domain::scanner::{
    AutoScanner, ClickRequest, FrameImage, ScannerOptions, ScannerScene, ScannerStatus, click_point,
};
use autoclick_domain::text::{find_text_exact_words, find_text_in_line};
use autoclick_domain::vision_types::{LabeledHit, Region, dedupe_hits};
use autoclick_storage::buttons_store::{
    find_png_path, list_png_names, load_buttons_raw, load_merged_rules,
};
use autoclick_storage::history_store::{append_session, history_file_path};
use autoclick_vision::image_io::BgrImage;
use autoclick_vision::matcher::{ScaleConfig, detect_with_pool};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{BTreeMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AutoSummary {
    pub partidas: i64,
    pub acoes: i64,
    pub segundos: f64,
    pub motivo: String,
    pub cliques: BTreeMap<String, i64>,
    pub arrastos: BTreeMap<String, i64>,
    pub falhas: BTreeMap<String, i64>,
    pub avisos: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AutoPreviewHit {
    pub nome: String,
    pub confianca: f64,
    pub x: i64,
    pub y: i64,
    pub acao: String,
    pub escala: f64,
}

#[derive(Debug, Clone)]
pub struct AutoPreviewResult {
    pub origem: String,
    pub modo: String,
    pub largura: usize,
    pub altura: usize,
    pub ms: u64,
    pub escala: Option<f64>,
    pub achados: Vec<AutoPreviewHit>,
    pub frame: RawBgraFrame,
}

static LAST_AUTO_SUMMARY: Mutex<Option<AutoSummary>> = Mutex::new(None);
static LAST_LIVE_ACHADOS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Returns the finished session summary stored right before `AppEvent::Finished`.
#[must_use]
pub fn last_auto_summary() -> Option<AutoSummary> {
    LAST_AUTO_SUMMARY.lock().ok().and_then(|g| g.clone())
}

/// Clears the stored finished session summary.
pub fn clear_last_auto_summary() {
    if let Ok(mut g) = LAST_AUTO_SUMMARY.lock() {
        *g = None;
    }
}

fn set_last_auto_summary(summary: AutoSummary) {
    if let Ok(mut g) = LAST_AUTO_SUMMARY.lock() {
        *g = Some(summary);
    }
}

/// Returns the button labels detected in the latest live preview frame.
#[must_use]
pub fn last_live_achados() -> Vec<String> {
    LAST_LIVE_ACHADOS.lock().map_or_default(|g| g.clone())
}

/// Clears the live preview matched button labels.
pub fn clear_live_achados() {
    if let Ok(mut g) = LAST_LIVE_ACHADOS.lock() {
        g.clear();
    }
}

fn set_live_achados(achados: Vec<String>) {
    if let Ok(mut g) = LAST_LIVE_ACHADOS.lock() {
        *g = achados;
    }
}

/// Splits OCR target phrases: comma/semicolon/newline if any delimiter is present,
/// otherwise whitespace (exact v0.42.3 `dividir_palavras`).
#[must_use]
pub fn split_words(raw: &str) -> Vec<String> {
    let by_delim = raw.contains([',', ';', '\n']);
    let parts: Vec<&str> = if by_delim {
        raw.split([',', ';', '\n']).collect()
    } else {
        raw.split_whitespace().collect()
    };
    parts
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Parses the `escala` config string into `ScaleConfig` (exact v0.42.3 `escala_de`).
pub fn parse_scale_config(raw: &str) -> Result<ScaleConfig, String> {
    let t = raw.trim().to_lowercase();
    let mut cfg = ScaleConfig::default();
    if t.is_empty() || t == "auto" {
        return Ok(cfg);
    }
    match t.replace(',', ".").parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 && v <= 4.0 => {
            cfg.fixa = Some(v);
            Ok(cfg)
        }
        _ => Err("A escala deve ser “auto” ou um número maior que zero (ex.: 1 ou 0.6).".into()),
    }
}

/// Nearest-neighbor downscale to fit within `max_width` pixels (exact v0.42.3 `encolher`).
#[must_use]
fn shrink_bgr(img: &BgrImage, max_width: usize) -> BgrImage {
    if img.w <= max_width || img.w == 0 || img.h == 0 {
        return img.clone();
    }
    let w = max_width;
    let h = (img.h * max_width / img.w).max(1);
    let mut out = BgrImage::new(w, h);
    for y in 0..h {
        let sy = y * img.h / h;
        for x in 0..w {
            let sx = x * img.w / w;
            out.set_pixel(x, y, img.pixel(sx, sy));
        }
    }
    out
}

/// Draws a 2px bounding box outline onto `img` in BGR pixel format (exact v0.42.3 `caixa`).
fn draw_box_bgr(img: &mut BgrImage, x: i64, y: i64, w: i64, h: i64, bgr: [u8; 3]) {
    let (iw, ih) = (img.w as i64, img.h as i64);
    for t in 0..2 {
        for i in 0..w {
            for yy in [y + t, y + h - 1 - t] {
                let xx = x + i;
                if xx >= 0 && xx < iw && yy >= 0 && yy < ih {
                    img.set_pixel(xx as usize, yy as usize, bgr);
                }
            }
        }
        for j in 0..h {
            for xx in [x + t, x + w - 1 - t] {
                let yy = y + j;
                if xx >= 0 && xx < iw && yy >= 0 && yy < ih {
                    img.set_pixel(xx as usize, yy as usize, bgr);
                }
            }
        }
    }
}

/// Downscales `img` to `max_width` and draws green bounding boxes for all `hits`.
#[must_use]
fn render_preview_bgr(img: &BgrImage, hits: &[LabeledHit], max_width: usize) -> BgrImage {
    let mut v = shrink_bgr(img, max_width);
    let f = v.w as f64 / img.w.max(1) as f64;
    for h in hits {
        draw_box_bgr(
            &mut v,
            (h.x as f64 * f) as i64,
            (h.y as f64 * f) as i64,
            ((h.w as f64 * f) as i64).max(4),
            ((h.h as f64 * f) as i64).max(4),
            [0, 220, 0],
        );
    }
    v
}

fn bgr_to_raw_bgra_frame(img: &BgrImage, seq: u64) -> RawBgraFrame {
    let mut bgra = Vec::with_capacity(img.w * img.h * 4);
    for px in img.bgr.as_chunks::<3>().0 {
        bgra.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    RawBgraFrame {
        w: img.w as u32,
        h: img.h as u32,
        bgra,
        seq,
    }
}

fn resolve_relative_to_base(base: &Path, raw: &str) -> PathBuf {
    let p = Path::new(raw.trim());
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

fn open_csv_log(base: &Path, raw: &str) -> std::io::Result<File> {
    let p = resolve_relative_to_base(base, raw);
    if let Some(par) = p.parent()
        && !par.as_os_str().is_empty()
    {
        std::fs::create_dir_all(par)?;
    }
    let need_hdr = !p.is_file() || std::fs::metadata(&p).is_ok_and(|m| m.len() == 0);
    let mut f = OpenOptions::new().create(true).append(true).open(&p)?;
    if need_hdr {
        let hdr: Vec<String> = CSV_HEADER.iter().map(|s| (*s).to_string()).collect();
        f.write_all(format_csv_row(&hdr).as_bytes())?;
    }
    Ok(f)
}

/// Sends Windows toast and/or webhook alerts on detached threads so slow network never blocks scanning.
fn send_alert(
    ctx: Arc<AppContext>,
    notificar_windows: bool,
    webhook: String,
    title: String,
    body: String,
) {
    if notificar_windows {
        let c = ctx.clone();
        let (t, b) = (title.clone(), body.clone());
        let _ = std::thread::Builder::new()
            .name("autoclick-toast".into())
            .spawn(move || {
                c.ports.notifier.notify(&t, &b);
            });
    }
    if !webhook.is_empty() {
        let _ = std::thread::Builder::new()
            .name("autoclick-webhook".into())
            .spawn(move || {
                match build_webhook_request(&webhook, &title, &body)
                    .and_then(|req| ctx.ports.http.post_json(&req.url, &req.body))
                {
                    Ok(resp) if (200..300).contains(&resp.status) => {}
                    Ok(resp) => {
                        ctx.emit_log(
                            "automatico",
                            format!("⚠ Aviso externo falhou: HTTP {}", resp.status),
                        );
                    }
                    Err(e) => {
                        let clean = redact_secret(&e, &webhook);
                        ctx.emit_log("automatico", format!("⚠ Aviso externo falhou: {clean}"));
                    }
                }
            });
    }
}

struct PreparedAuto {
    slug: String,
    modo_nome: &'static str,
    op: ScannerOptions,
    rules: Rules,
    flow: Option<FlowStateMachine>,
    confidence: f64,
    words: Vec<String>,
    scale_cfg: ScaleConfig,
    log_rel: String,
    relatorio_rel: String,
    notificar_windows: bool,
    webhook: String,
    avisos: Vec<String>,
}

fn prepare_auto(
    ctx: &Arc<AppContext>,
    args: Option<&AutoStartArgs>,
) -> Result<PreparedAuto, String> {
    let slug = ctx.active_game_slug();
    let cfg = ctx.load_config();
    let (cfg_path, gen_path) = ctx.buttons_config_paths(&slug);
    let rules = load_merged_rules(&cfg_path, gen_path.as_deref())?;
    let flow = if cfg_path.is_file() {
        let raw = load_buttons_raw(&cfg_path)?;
        parse_flow_from_object(&raw, &cfg_path.display().to_string(), 0.0)?
    } else {
        None
    };

    let mode_raw = args
        .and_then(|a| a.modo.as_deref())
        .unwrap_or_else(|| get_text(&cfg, "modo_auto", "imagem"));
    let modo_nome: &'static str = match mode_raw {
        "texto" => "texto",
        "auto" => "auto",
        _ => "imagem",
    };

    let words_raw = args
        .and_then(|a| a.palavras.as_deref())
        .unwrap_or_else(|| get_text(&cfg, "palavras", "ok aceitar continuar proximo"));
    let words = split_words(words_raw);

    let mut avisos = Vec::new();
    if modo_nome == "imagem" {
        let tpls = load_active_templates(ctx);
        if tpls.is_empty() {
            return Err("Não há imagens de botões para procurar. Use a página Botões (“Abrir pasta das imagens”) e coloque os PNG dos botões.".into());
        }
        let loaded_names: HashSet<&str> = tpls.iter().map(|(n, _)| n.as_str()).collect();
        let mut seen_bad = HashSet::new();
        let mut ignored = Vec::new();
        for dir in ctx.buttons_dirs(&slug) {
            for name in list_png_names(&dir) {
                if loaded_names.contains(name.as_str()) || !seen_bad.insert(name.clone()) {
                    continue;
                }
                if let Some(p) = find_png_path(&dir, &name)
                    && let Err(e) = ctx.template_cache.load_png(&p)
                {
                    ignored.push(format!("{name}: {e}"));
                }
            }
        }
        if !ignored.is_empty() {
            avisos.push(format!(
                "Imagens que não consegui ler (salve como PNG): {}",
                ignored.join("; ")
            ));
        }
    } else if words.is_empty() {
        return Err("Digite ao menos um texto a procurar (ex.: ok, continuar).".into());
    }

    let scale_cfg = parse_scale_config(get_text(&cfg, "escala", "auto"))?;

    let webhook = get_free_text(&cfg, "webhook").to_string();
    if !webhook.is_empty() {
        build_webhook_request(&webhook, "teste", "teste").map_err(|e| format!("Webhook: {e}."))?;
    }

    let janela = args
        .and_then(|a| a.janela.clone())
        .map(|j| j.trim().to_string())
        .filter(|j| !j.is_empty())
        .or_else(|| {
            let j = get_free_text(&cfg, "janela");
            (!j.is_empty()).then(|| j.to_string())
        });

    let op = ScannerOptions {
        titulo_janela: janela,
        intervalo: args
            .and_then(|a| a.intervalo)
            .unwrap_or_else(|| get_number(&cfg, "intervalo", 1.5)),
        cooldown: args
            .and_then(|a| a.cooldown)
            .unwrap_or_else(|| get_number(&cfg, "cooldown", 10.0)),
        max_cliques: args
            .and_then(|a| a.max_cliques)
            .unwrap_or_else(|| get_number(&cfg, "max_cliques", 0.0) as i64),
        duracao: args
            .and_then(|a| a.duracao)
            .unwrap_or_else(|| get_number(&cfg, "duracao_auto", 0.0)),
        variacao: args
            .and_then(|a| a.variacao)
            .unwrap_or_else(|| get_number(&cfg, "variacao", 0.0)),
        janela_max: get_number(&cfg, "janela_max", 120.0),
        inatividade: get_number(&cfg, "inatividade", 0.0),
        ao_travar: get_text(&cfg, "ao_travar", "avisar").to_string(),
        tela_parada: get_number(&cfg, "tela_parada", 0.0),
        foco: get_bool(&cfg, "checar_janela", true),
        imagem: modo_nome == "imagem",
        ..ScannerOptions::default()
    };

    let confidence = args
        .and_then(|a| a.confianca)
        .unwrap_or_else(|| get_number(&cfg, "confianca", 0.8))
        .clamp(0.3, 1.0);

    Ok(PreparedAuto {
        slug,
        modo_nome,
        op,
        rules,
        flow,
        confidence,
        words,
        scale_cfg,
        log_rel: get_free_text(&cfg, "log").to_string(),
        relatorio_rel: get_free_text(&cfg, "relatorio").to_string(),
        notificar_windows: get_bool(&cfg, "notificar_windows", true),
        webhook,
        avisos,
    })
}

struct LiveScannerScene {
    ctx: Arc<AppContext>,
    t_epoch: Instant,
    mode: &'static str,
    capture_mode: autoclick_domain::vision_types::CaptureMode,
    confidence: f64,
    words: Vec<String>,
    scale_cfg: ScaleConfig,
    csv_file: Option<std::io::BufWriter<File>>,
    notificar_windows: bool,
    webhook: String,
    paused_sec: f64,
    last_preview_at: Option<Instant>,
}

impl ScannerScene for LiveScannerScene {
    fn now(&mut self) -> f64 {
        self.t_epoch.elapsed().as_secs_f64()
    }

    fn sleep(&mut self, seconds: f64) {
        if seconds <= 0.0 {
            return;
        }
        let deadline = Instant::now() + Duration::from_secs_f64(seconds);
        loop {
            if self.stop_requested() || self.ctx.run.paused.load(Ordering::SeqCst) {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            std::thread::sleep((deadline - now).min(Duration::from_millis(50)));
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
        let (img, origin) = self.ctx.ports.capture.capture(region, self.capture_mode)?;
        Ok((img.into_frame_image(), origin))
    }

    fn detect(&mut self, img: &FrameImage, now: f64) -> Result<Vec<LabeledHit>, String> {
        let bgr = BgrImage::from_frame_image(img);
        let hits = match self.mode {
            "texto" => {
                let l1 = self.ctx.ports.ocr.read_lines_pass(&bgr, false)?;
                let h1 = find_text_exact_words(&l1, &self.words);
                if h1.is_empty() {
                    let l2 = self.ctx.ports.ocr.read_lines_pass(&bgr, true)?;
                    find_text_exact_words(&l2, &self.words)
                } else {
                    h1
                }
            }
            "auto" => {
                let l1 = self.ctx.ports.ocr.read_lines_pass(&bgr, false)?;
                let h1 = find_text_in_line(&l1, &self.words);
                if h1.is_empty() {
                    let l2 = self.ctx.ports.ocr.read_lines_pass(&bgr, true)?;
                    find_text_in_line(&l2, &self.words)
                } else {
                    h1
                }
            }
            _ => {
                let tpls = load_active_templates(&self.ctx);
                if tpls.is_empty() {
                    Vec::new()
                } else {
                    detect_with_pool(
                        &self.ctx.vision_pool,
                        bgr,
                        &tpls,
                        self.confidence,
                        &mut self.scale_cfg,
                        now,
                    )
                }
            }
        };
        Ok(hits)
    }

    fn inside_screen(&mut self, point: (i64, i64)) -> bool {
        let r = self.ctx.ports.capture.virtual_screen_rect();
        point.0 >= r.0 && point.1 >= r.1 && point.0 < r.0 + r.2 && point.1 < r.1 + r.3
    }

    fn click(&mut self, req: &ClickRequest) -> Result<bool, String> {
        if self.ctx.osd_visual_enabled.load(Ordering::Relaxed) {
            self.ctx.events.emit(AppEvent::DetectionVisual {
                label: req.hit.label.clone(),
                score: req.hit.score,
                rect: Some((
                    req.origem.0 + req.hit.x,
                    req.origem.1 + req.hit.y,
                    req.hit.w,
                    req.hit.h,
                )),
                click_point: req.alvo,
            });
        }
        if req.foco
            && let Some(t) = self
                .ctx
                .ports
                .window
                .window_title_at(req.alvo.0, req.alvo.1)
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

    fn preview(&mut self, img: &FrameImage, hits: &[LabeledHit]) {
        if !self.ctx.live_preview_wanted.load(Ordering::Relaxed) {
            return;
        }
        if self
            .last_preview_at
            .is_some_and(|u| u.elapsed() < Duration::from_millis(900))
        {
            return;
        }
        self.last_preview_at = Some(Instant::now());
        let bgr = BgrImage::from_frame_image(img);
        let rendered = render_preview_bgr(&bgr, hits, 640);
        let achados: Vec<String> = hits.iter().map(|h| h.label.clone()).collect();
        set_live_achados(achados);
        let seq = self.ctx.store_preview_bgr(&rendered);
        self.ctx.events.emit(AppEvent::PreviewUpdated {
            url: format!("live/raw/{seq}"),
        });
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
        send_alert(
            self.ctx.clone(),
            self.notificar_windows,
            self.webhook.clone(),
            format!("Autoclick: {reason}"),
            text.to_string(),
        );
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

/// Captures one frame and detects all targets for the configured mode (`imagem`, `texto`, `auto`)
/// without clicking anything. Draws green bounding boxes on the returned `RawBgraFrame`.
pub fn auto_preview(ctx: &Arc<AppContext>) -> Result<AutoPreviewResult, String> {
    let mut prep = prepare_auto(ctx, None)?;
    let t0 = Instant::now();
    let rect = match prep.op.titulo_janela.as_deref().filter(|t| !t.is_empty()) {
        Some(t) => Some(
            ctx.ports
                .window
                .window_rect(Some(t))
                .filter(|r| r.2 > 0 && r.3 > 0)
                .ok_or_else(|| format!("Não achei a janela “{t}” (aberta e sem minimizar)."))?,
        ),
        None => None,
    };
    let (img, origin) = ctx.ports.capture.capture(rect, ctx.capture_mode())?;
    let hits = match prep.modo_nome {
        "texto" => {
            let lines = ctx.ports.ocr.read_lines(&img)?;
            find_text_exact_words(&lines, &prep.words)
        }
        "auto" => {
            let lines = ctx.ports.ocr.read_lines(&img)?;
            find_text_in_line(&lines, &prep.words)
        }
        _ => {
            let tpls = load_active_templates(ctx);
            if tpls.is_empty() {
                Vec::new()
            } else {
                detect_with_pool(
                    &ctx.vision_pool,
                    img.clone(),
                    &tpls,
                    prep.confidence,
                    &mut prep.scale_cfg,
                    0.0,
                )
            }
        }
    };
    let hits = dedupe_hits(hits, 15);
    let ms = t0.elapsed().as_millis() as u64;
    let escala = if prep.modo_nome == "imagem" {
        prep.scale_cfg.current_scale()
    } else {
        None
    };
    let origem = if rect.is_some() {
        "janela do jogo"
    } else {
        "tela inteira"
    };
    let desloc = prep.op.deslocamento;
    let achados: Vec<AutoPreviewHit> = hits
        .iter()
        .map(|h| {
            let r = prep.rules.get(&h.label);
            let off = r.map_or((0, 0), |r| r.offset);
            let (cx, cy) = click_point(h, desloc.0 + off.0, desloc.1 + off.1);
            AutoPreviewHit {
                nome: h.label.clone(),
                confianca: (h.score * 1000.0).round() / 1000.0,
                x: origin.0 + cx,
                y: origin.1 + cy,
                acao: r.map_or_else(|| "clicar".to_string(), |r| r.acao.clone()),
                escala: (h.scale * 100.0).round() / 100.0,
            }
        })
        .collect();
    let rendered = render_preview_bgr(&img, &hits, 900);
    let seq = ctx.preview_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let frame = bgr_to_raw_bgra_frame(&rendered, seq);
    Ok(AutoPreviewResult {
        origem: origem.to_string(),
        modo: prep.modo_nome.to_string(),
        largura: img.w,
        altura: img.h,
        ms,
        escala,
        achados,
        frame,
    })
}

#[allow(clippy::needless_pass_by_value)]
pub fn start_auto(ctx: &Arc<AppContext>, args: AutoStartArgs) -> Result<(), String> {
    let PreparedAuto {
        slug,
        modo_nome,
        op,
        rules,
        flow,
        confidence,
        words,
        scale_cfg,
        log_rel,
        relatorio_rel,
        notificar_windows,
        webhook,
        avisos,
    } = prepare_auto(ctx, Some(&args))?;

    let csv_file = if log_rel.is_empty() {
        None
    } else {
        Some(std::io::BufWriter::new(
            open_csv_log(&ctx.base_dir, &log_rel)
                .map_err(|e| format!("Não consegui abrir o arquivo de registro: {e}"))?,
        ))
    };

    ctx.run.try_start("automatico")?;
    clear_last_auto_summary();
    clear_live_achados();
    ctx.emit_run_state("automatico", true, false);

    let capture_mode = ctx.capture_mode();
    let ctx_bg = ctx.clone();
    std::thread::Builder::new()
        .name("autoclick-auto".into())
        .spawn(move || {
            for a in &avisos {
                ctx_bg.emit_log("automatico", format!("⚠ {a}"));
            }
            ctx_bg.emit_log("automatico", format!("▶ Automático ({modo_nome}) ligado."));

            let webhook_end = webhook.clone();
            let mut scene = LiveScannerScene {
                ctx: ctx_bg.clone(),
                t_epoch: Instant::now(),
                mode: modo_nome,
                capture_mode,
                confidence,
                words,
                scale_cfg,
                csv_file,
                notificar_windows,
                webhook,
                paused_sec: 0.0,
                last_preview_at: None,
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
                let rp = resolve_relative_to_base(&ctx_bg.base_dir, &relatorio_rel);
                if let Some(par) = rp.parent()
                    && !par.as_os_str().is_empty()
                {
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
                    modo: modo_nome.to_string(),
                    motivo: outcome.motivo.clone(),
                    jogo: slug,
                    segundos: outcome.duracao,
                    pausado_seg: outcome.pausado,
                    acoes: outcome.acoes,
                    partidas: outcome.telemetria.partidas,
                    cliques: outcome.telemetria.cliques.clone(),
                    arrastos: outcome.telemetria.arrastos.clone(),
                    falhas: outcome.telemetria.falhas.clone(),
                },
            ) {
                ctx_bg.emit_log(
                    "automatico",
                    format!("⚠ Não consegui gravar o histórico: {e}"),
                );
            }

            if matches!(
                outcome.motivo.as_str(),
                "concluído" | "travado" | "erros seguidos"
            ) {
                send_alert(
                    ctx_bg.clone(),
                    notificar_windows,
                    webhook_end,
                    "Autoclick: terminou".into(),
                    format!(
                        "Automático terminou ({}). Ações: {}.",
                        outcome.motivo, outcome.acoes
                    ),
                );
            }

            if !matches!(outcome.motivo.as_str(), "concluído" | "parado") {
                ctx_bg.emit_log(
                    "automatico",
                    format!("⚠ Automático encerrado: {}.", outcome.motivo),
                );
            }

            set_last_auto_summary(AutoSummary {
                partidas: outcome.telemetria.partidas,
                acoes: outcome.acoes,
                segundos: outcome.duracao,
                motivo: outcome.motivo.clone(),
                cliques: outcome.telemetria.cliques,
                arrastos: outcome.telemetria.arrastos,
                falhas: outcome.telemetria.falhas,
                avisos: outcome.telemetria.avisos,
            });
            clear_live_achados();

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
    use autoclick_storage::config_store::save_config;
    use autoclick_storage::history_store::read_sessions;
    use autoclick_vision::image_io::encode_png;
    use serde_json::{Map, Value, json};
    use std::sync::atomic::AtomicUsize;

    struct FakeCapture {
        frame: Mutex<Option<BgrImage>>,
        origin: (i64, i64),
    }
    impl ScreenCapturePort for FakeCapture {
        fn capture(
            &self,
            region: Option<Region>,
            _: CaptureMode,
        ) -> Result<(BgrImage, (i64, i64)), String> {
            let f = self
                .frame
                .lock()
                .unwrap()
                .clone()
                .ok_or_else(|| "sem frame".to_string())?;
            let orig = region.map_or(self.origin, |r| (r.0, r.1));
            Ok((f, orig))
        }
        fn virtual_screen_rect(&self) -> Region {
            (0, 0, 1920, 1080)
        }
    }

    struct FakeInput;
    impl InputPort for FakeInput {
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
            false
        }
        fn stop_mouse_hook(&self) {}
        fn take_exact_click(&self, _: bool, _: bool) -> Option<(i64, i64)> {
            None
        }
        fn drain_wheel(&self) -> Vec<(i64, i64, i64)> {
            vec![]
        }
    }

    struct FakeWindow {
        rect: Mutex<Option<Region>>,
    }
    impl WindowPort for FakeWindow {
        fn list_windows(&self) -> Vec<WindowInfo> {
            vec![]
        }
        fn active_window_title(&self) -> Option<String> {
            None
        }
        fn window_title_at(&self, _: i64, _: i64) -> Option<String> {
            None
        }
        fn is_window_active(&self, _: &str) -> bool {
            false
        }
        fn find_window(&self, _: &str) -> bool {
            self.rect.lock().unwrap().is_some()
        }
        fn focus_window(&self, _: &str) -> bool {
            true
        }
        fn window_rect(&self, _: Option<&str>) -> Option<Region> {
            *self.rect.lock().unwrap()
        }
    }

    struct FakeOcr {
        lines: Mutex<Vec<Vec<OcrWord>>>,
    }
    impl OcrPort for FakeOcr {
        fn read_lines(&self, _: &BgrImage) -> Result<Vec<Vec<OcrWord>>, String> {
            Ok(self.lines.lock().unwrap().clone())
        }
    }

    struct FakeHttp;
    impl HttpPort for FakeHttp {
        fn get(&self, _: &str) -> Result<HttpResponse, String> {
            Ok(HttpResponse {
                status: 200,
                body: vec![],
            })
        }
        fn post_json(&self, _: &str, _: &str) -> Result<HttpResponse, String> {
            Ok(HttpResponse {
                status: 204,
                body: vec![],
            })
        }
    }

    struct FakeSound;
    impl SoundPort for FakeSound {
        fn play_wav(&self, _: &[u8]) {}
    }

    struct FakeHotkeys;
    impl HotkeyPort for FakeHotkeys {
        fn register_hotkeys(&self, _: Vec<(String, Combo)>) -> Vec<HotkeyConflict> {
            vec![]
        }
        fn unregister_all(&self) {}
    }

    struct FakeNotifier {
        count: AtomicUsize,
    }
    impl NotifierPort for FakeNotifier {
        fn notify(&self, _: &str, _: &str) {
            self.count.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct FakeSysInfo;
    impl SystemInfoPort for FakeSysInfo {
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

    struct FakeSink;
    impl EventSink for FakeSink {
        fn emit(&self, _: AppEvent) {}
    }

    fn make_temp_ctx(
        frame: Option<BgrImage>,
        lines: Vec<Vec<OcrWord>>,
        win_rect: Option<Region>,
    ) -> (PathBuf, Arc<AppContext>, Arc<FakeNotifier>) {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let id = SEQ.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("autoclick_auto_unit_{}_{}", std::process::id(), id));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("config")).unwrap();
        let notifier = Arc::new(FakeNotifier {
            count: AtomicUsize::new(0),
        });
        let ports = PlatformPorts {
            capture: Arc::new(FakeCapture {
                frame: Mutex::new(frame),
                origin: (10, 20),
            }),
            input: Arc::new(FakeInput),
            window: Arc::new(FakeWindow {
                rect: Mutex::new(win_rect),
            }),
            ocr: Arc::new(FakeOcr {
                lines: Mutex::new(lines),
            }),
            http: Arc::new(FakeHttp),
            sound: Arc::new(FakeSound),
            hotkeys: Arc::new(FakeHotkeys),
            notifier: notifier.clone(),
            sysinfo: Arc::new(FakeSysInfo),
        };
        let ctx = Arc::new(AppContext::new(
            dir.clone(),
            dir.join("autoclick.exe"),
            "0.43.2".into(),
            String::new(),
            String::new(),
            ports,
            Arc::new(FakeSink),
        ));
        (dir, ctx, notifier)
    }

    fn write_cfg(ctx: &AppContext, pairs: &[(&str, Value)]) {
        let mut m = Map::new();
        for (k, v) in pairs {
            m.insert((*k).to_string(), v.clone());
        }
        save_config(&ctx.config_path(), &m).unwrap();
        ctx.invalidate_config_cache();
    }

    fn textured_bgr(w: usize, h: usize) -> BgrImage {
        let mut img = BgrImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let b = ((x * 19 + y * 7) % 251) as u8;
                let g = ((x * 5 + y * 23) % 241) as u8;
                let r = ((x * 13 + y * 11) % 239) as u8;
                img.set_pixel(x, y, [b, g, r]);
            }
        }
        img
    }

    #[test]
    fn split_words_handles_whitespace_and_delimiters() {
        assert_eq!(
            split_words("ok aceitar continuar proximo"),
            vec!["ok", "aceitar", "continuar", "proximo"]
        );
        assert_eq!(
            split_words("Novo jogo, Continuar ; Próximo\nJogar agora"),
            vec!["Novo jogo", "Continuar", "Próximo", "Jogar agora"]
        );
        assert!(split_words("   ").is_empty());
        assert!(split_words(", ; \n").is_empty());
    }

    #[test]
    fn parse_scale_config_validates_auto_and_numbers() {
        assert_eq!(parse_scale_config("auto").unwrap().fixa, None);
        assert_eq!(parse_scale_config("").unwrap().fixa, None);
        assert_eq!(parse_scale_config("0,6").unwrap().fixa, Some(0.6));
        assert_eq!(parse_scale_config("1.25").unwrap().fixa, Some(1.25));
        assert!(parse_scale_config("0").is_err());
        assert!(parse_scale_config("-1").is_err());
        assert!(parse_scale_config("5").is_err());
        assert!(parse_scale_config("abc").is_err());
    }

    #[test]
    fn preflight_validates_empty_pngs_words_webhook_and_scale() {
        let (dir, ctx, _) = make_temp_ctx(None, vec![], None);

        // Empty PNGs in imagem mode
        write_cfg(&ctx, &[("modo_auto", json!("imagem"))]);
        let err = auto_preview(&ctx).unwrap_err();
        assert!(err.contains("Não há imagens de botões"));

        // Empty words in texto and auto modes
        write_cfg(
            &ctx,
            &[("modo_auto", json!("texto")), ("palavras", json!("   "))],
        );
        let err = auto_preview(&ctx).unwrap_err();
        assert!(err.contains("Digite ao menos um texto"));

        write_cfg(
            &ctx,
            &[("modo_auto", json!("auto")), ("palavras", json!(",;"))],
        );
        let err = auto_preview(&ctx).unwrap_err();
        assert!(err.contains("Digite ao menos um texto"));

        // Invalid webhook
        write_cfg(
            &ctx,
            &[
                ("modo_auto", json!("texto")),
                ("palavras", json!("ok")),
                ("webhook", json!("ftp://invalido")),
            ],
        );
        let err = auto_preview(&ctx).unwrap_err();
        assert!(err.starts_with("Webhook:"));

        // Invalid scale
        write_cfg(
            &ctx,
            &[
                ("modo_auto", json!("texto")),
                ("palavras", json!("ok")),
                ("escala", json!("banana")),
            ],
        );
        let err = auto_preview(&ctx).unwrap_err();
        assert!(err.contains("A escala deve ser"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn auto_preview_works_for_all_three_modes_with_green_boxes() {
        let tpl = textured_bgr(20, 20);
        let mut scene = BgrImage::new(120, 90);
        for y in 0..20 {
            for x in 0..20 {
                scene.set_pixel(30 + x, 25 + y, tpl.pixel(x, y));
            }
        }
        let ocr_lines = vec![vec![
            OcrWord {
                text: "novo".into(),
                x: 10,
                y: 12,
                w: 30,
                h: 14,
            },
            OcrWord {
                text: "jogo".into(),
                x: 44,
                y: 12,
                w: 30,
                h: 14,
            },
        ]];
        let (dir, ctx, _) = make_temp_ctx(Some(scene), ocr_lines, Some((100, 200, 120, 90)));

        // Save template PNG
        let bdir = ctx.game_dir("geral").join("botoes");
        std::fs::create_dir_all(&bdir).unwrap();
        std::fs::write(bdir.join("btn.png"), encode_png(&tpl).unwrap()).unwrap();

        // 1. Imagem mode (full screen)
        write_cfg(
            &ctx,
            &[("modo_auto", json!("imagem")), ("escala", json!("1"))],
        );
        let res = auto_preview(&ctx).unwrap();
        assert_eq!(res.modo, "imagem");
        assert_eq!(res.origem, "tela inteira");
        assert_eq!(res.largura, 120);
        assert_eq!(res.altura, 90);
        assert_eq!(res.escala, Some(1.0));
        assert_eq!(res.achados.len(), 1);
        assert_eq!(res.achados[0].nome, "btn");
        assert_eq!(res.achados[0].acao, "clicar");
        // origin (10,20) + center (30+10, 25+10) = (50, 55)
        assert_eq!((res.achados[0].x, res.achados[0].y), (50, 55));
        // Green pixel drawn on box border at (30, 25) -> BGRA [0, 220, 0, 255]
        let idx = (25 * 120 + 30) * 4;
        assert_eq!(&res.frame.bgra[idx..idx + 4], &[0, 220, 0, 255]);

        // 2. Texto mode (with window rect & comma-separated multi-word phrase)
        write_cfg(
            &ctx,
            &[
                ("modo_auto", json!("texto")),
                ("palavras", json!("Novo jogo, Continuar")),
                ("janela", json!("MeuJogo")),
            ],
        );
        let res = auto_preview(&ctx).unwrap();
        assert_eq!(res.modo, "texto");
        assert_eq!(res.origem, "janela do jogo");
        assert_eq!(res.escala, None);
        assert_eq!(res.achados.len(), 1);
        assert_eq!(res.achados[0].nome, "Novo jogo");
        assert_eq!((res.achados[0].x, res.achados[0].y), (142, 219));

        // 3. Auto mode (substring in line)
        write_cfg(
            &ctx,
            &[("modo_auto", json!("auto")), ("palavras", json!("jogo"))],
        );
        let res = auto_preview(&ctx).unwrap();
        assert_eq!(res.modo, "auto");
        assert_eq!(res.achados.len(), 1);
        assert_eq!(res.achados[0].nome, "jogo");

        // 4. Pre-flight CSV path error (pointing to an existing directory fails before run starts)
        let bad_csv = dir.join("pasta_csv");
        std::fs::create_dir_all(&bad_csv).unwrap();
        write_cfg(
            &ctx,
            &[
                ("modo_auto", json!("texto")),
                ("palavras", json!("ok")),
                ("log", json!(bad_csv.to_string_lossy().to_string())),
            ],
        );
        let csv_err = start_auto(
            &ctx,
            AutoStartArgs {
                modo: Some("texto".into()),
                intervalo: Some(0.1),
                cooldown: Some(0.0),
                confianca: Some(0.8),
                variacao: Some(0.0),
                max_cliques: Some(1),
                duracao: Some(1.0),
                janela: None,
                palavras: Some("ok".into()),
            },
        )
        .unwrap_err();
        assert!(csv_err.contains("Não consegui abrir o arquivo de registro"));
        assert!(!ctx.run.running.load(Ordering::SeqCst));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn start_auto_records_exact_mode_in_history_and_honors_notificar_windows() {
        let ocr_lines = vec![vec![OcrWord {
            text: "ok".into(),
            x: 10,
            y: 10,
            w: 20,
            h: 12,
        }]];
        let (dir, ctx, notifier) = make_temp_ctx(Some(BgrImage::new(80, 60)), ocr_lines, None);
        write_cfg(
            &ctx,
            &[
                ("modo_auto", json!("texto")),
                ("palavras", json!("ok")),
                ("notificar_windows", json!(false)),
            ],
        );
        start_auto(
            &ctx,
            AutoStartArgs {
                modo: Some("texto".into()),
                intervalo: Some(0.05),
                cooldown: Some(0.0),
                confianca: Some(0.8),
                variacao: Some(0.0),
                max_cliques: Some(1),
                duracao: Some(2.0),
                janela: None,
                palavras: Some("ok".into()),
            },
        )
        .unwrap();
        let t0 = Instant::now();
        while ctx.run.running.load(Ordering::SeqCst) && t0.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(notifier.count.load(Ordering::SeqCst), 0);
        let hist = read_sessions(&history_file_path(&ctx.base_dir));
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].get("modo").and_then(Value::as_str), Some("texto"));
        let summary = last_auto_summary().expect("summary should be stored");
        assert_eq!(summary.acoes, 1);
        assert_eq!(summary.motivo, "concluído");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
