//! Vision calibration tools: reference capture, crop analysis, saturation calibration,
//! drag target saving, rule map, vision/OCR tests, and full game diagnostic.

use crate::ports::AppEvent;
use crate::state::AppContext;
use autoclick_domain::config::{get_free_text, get_number};
use autoclick_domain::rules::resolve_target;
use autoclick_domain::scanner::mean_saturation;
use autoclick_domain::text::{OcrWord, find_text_in_line};
use autoclick_domain::tools::{
    AnchorInfo, calculate_target, recommend_saturation_drop, write_drag_target,
    write_saturation_drop,
};
use autoclick_domain::vision_types::{LabeledHit, Region};
use autoclick_storage::buttons_store::{
    find_png_path, list_png_names, load_buttons_raw, load_merged_rules, save_buttons_raw,
    validate_buttons_config,
};
use autoclick_vision::crop_analysis::analyze_crop;
use autoclick_vision::image_io::{BgrImage, decode_png, encode_png};
use autoclick_vision::matcher::{ScaleConfig, detect_with_pool};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ReferenceCapture {
    pub image: BgrImage,
    pub origin: (i64, i64),
    pub window_rect: Option<Region>,
    pub source: String,
    pub ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct CropResultDto {
    pub warnings: Vec<String>,
    pub occurrences: usize,
    pub confidence: f64,
    pub saved_path: Option<String>,
    pub largura: usize,
    pub altura: usize,
    pub existe: bool,
}

#[derive(Debug, Clone)]
pub struct DragTargetResult {
    pub destino: Value,
    pub como: String,
}

#[derive(Debug, Clone)]
pub struct ToolsInfo {
    pub jogo: String,
    pub janela: String,
    pub confianca: f64,
    pub atraso: f64,
    pub botoes: Vec<String>,
    pub pngs: Vec<String>,
    pub arrastam: Vec<String>,
    pub ancoras: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RuleMapHit {
    pub nome: String,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub certeza: f64,
    pub acao: String,
    pub auto: bool,
}

#[derive(Debug, Clone)]
pub struct RuleMapTarget {
    pub nome: String,
    pub visivel: bool,
    pub de: Option<(i64, i64)>,
    pub ponto: Option<(i64, i64)>,
    pub motivo: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RuleMapResult {
    pub image: BgrImage,
    pub annotated_image: BgrImage,
    pub largura: usize,
    pub altura: usize,
    pub origem: String,
    pub achados: Vec<RuleMapHit>,
    pub destinos: Vec<RuleMapTarget>,
}

#[derive(Debug, Clone)]
pub struct VisionHitInfo {
    pub nome: String,
    pub confianca: f64,
    pub x: i64,
    pub y: i64,
    pub escala: f64,
}

#[derive(Debug, Clone)]
pub struct VisionTestResult {
    pub origem: String,
    pub largura: usize,
    pub altura: usize,
    pub ms: u64,
    pub escala: Option<f64>,
    pub confianca: f64,
    pub achados: Vec<VisionHitInfo>,
    pub nao_achados: Vec<String>,
    pub ignorados: Vec<String>,
    pub annotated_image: BgrImage,
}

#[derive(Debug, Clone)]
pub struct OcrHitInfo {
    pub nome: String,
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone)]
pub struct OcrTestResult {
    pub origem: String,
    pub largura: usize,
    pub altura: usize,
    pub ms: u64,
    pub achados: Vec<OcrHitInfo>,
    pub nao_achados: Vec<String>,
    pub lidas: Vec<String>,
    pub annotated_image: BgrImage,
}

#[derive(Debug, Clone)]
pub struct DiagnosticLine {
    pub nivel: String,
    pub texto: String,
}

#[derive(Debug, Clone)]
pub struct DiagnosticResult {
    pub linhas: Vec<DiagnosticLine>,
    pub arquivo: Option<String>,
}

static LAST_REFERENCE: LazyLock<Mutex<HashMap<PathBuf, ReferenceCapture>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static LAST_SATURATION_PLACE: LazyLock<Mutex<HashMap<PathBuf, (String, LabeledHit)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct ShowGuard(Option<Box<dyn FnOnce() + Send>>);

impl Drop for ShowGuard {
    fn drop(&mut self) {
        if let Some(f) = self.0.take() {
            f();
        }
    }
}

/// Validates a button filename according to v0.42.3 rules (`nome_valido`).
#[must_use]
pub fn is_valid_button_name(n: &str) -> bool {
    !n.is_empty()
        && n.chars().count() <= 60
        && !n.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
        && !n.ends_with(['.', ' '])
}

/// Returns metadata for the Ferramentas panel and tool modals (matches v0.42.3 `ferr_info`).
#[must_use]
pub fn get_tools_info(ctx: &AppContext) -> ToolsInfo {
    let slug = ctx.active_game_slug();
    let jogo = {
        let n = ctx.active_game().nome;
        if n.trim().is_empty() { slug.clone() } else { n }
    };
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let img_dir = ctx.game_dir(&slug).join("botoes");
    let raw = load_buttons_raw(&cfg_path).unwrap_or_default();
    let pngs = list_png_names(&img_dir);

    let rules_of_action = |action: &str| -> Vec<String> {
        raw.iter()
            .filter(|(k, _)| !k.starts_with('_'))
            .filter_map(|(k, v)| v.as_object().map(|o| (k, o)))
            .filter(|(_, o)| o.get("acao").and_then(Value::as_str) == Some(action))
            .map(|(k, _)| k.clone())
            .collect()
    };

    let mut all_names: BTreeSet<String> = pngs.iter().cloned().collect();
    for (k, v) in &raw {
        if !k.starts_with('_') && v.is_object() {
            all_names.insert(k.clone());
        }
    }

    let cfg = ctx.load_config();
    let janela = get_free_text(&cfg, "janela").trim().to_string();
    let confianca = get_number(&cfg, "confianca", 0.8).clamp(0.3, 1.0);
    let atraso = get_number(&cfg, "atraso", 3.0).clamp(0.0, 30.0);

    ToolsInfo {
        jogo,
        janela,
        confianca,
        atraso,
        botoes: all_names.into_iter().collect(),
        pngs,
        arrastam: rules_of_action("arrastar"),
        ancoras: rules_of_action("ancora"),
    }
}

fn ensure_idle(ctx: &AppContext) -> Result<(), String> {
    if ctx.run.running.load(Ordering::SeqCst) {
        Err("Pare a função atual antes de usar as ferramentas.".into())
    } else {
        Ok(())
    }
}

fn capture_window_or_screen(
    ctx: &AppContext,
    window: Option<&str>,
) -> Result<ReferenceCapture, String> {
    let win_trimmed = window.map(str::trim).filter(|w| !w.is_empty());
    let (rect, source) = if let Some(w) = win_trimmed {
        let Some(r) = ctx.ports.window.window_rect(Some(w)) else {
            return Err(format!(
                "Não achei a janela “{w}” (aberta e sem minimizar)."
            ));
        };
        (Some(r), format!("janela “{w}”"))
    } else {
        (None, "tela inteira".to_string())
    };
    let t0 = Instant::now();
    let (image, origin) = ctx.ports.capture.capture(rect, ctx.capture_mode())?;
    let ms = t0.elapsed().as_millis() as u64;
    Ok(ReferenceCapture {
        image,
        origin,
        window_rect: rect,
        source,
        ms,
    })
}

fn store_reference(ctx: &AppContext, cap: &ReferenceCapture) -> Result<String, String> {
    if let Ok(mut g) = LAST_REFERENCE.lock() {
        g.insert(ctx.base_dir.clone(), cap.clone());
    }
    let seq = ctx.store_preview_bgr(&cap.image);
    let url = crate::state::preview_url(&format!("live/screen.png?seq={seq}"));
    ctx.events
        .emit(AppEvent::PreviewUpdated { url: url.clone() });
    Ok(url)
}

fn get_last_reference(ctx: &AppContext) -> Result<ReferenceCapture, String> {
    if let Ok(g) = LAST_REFERENCE.lock()
        && let Some(r) = g.get(&ctx.base_dir)
    {
        return Ok(r.clone());
    }
    let png_bytes = ctx
        .last_preview_png
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Capture uma tela de referência primeiro.".to_string())?;
    let image = decode_png(&png_bytes)?;
    Ok(ReferenceCapture {
        image,
        origin: (0, 0),
        window_rect: None,
        source: "tela inteira".into(),
        ms: 0,
    })
}

/// Captures a reference photo after optionally hiding the main window and waiting `delay_sec + 0.7s`.
/// Always calls `on_show` before returning (even on error). Intended to run on a background thread.
pub fn capture_reference_interactive(
    ctx: &AppContext,
    delay_sec: Option<f64>,
    on_hide: Option<Box<dyn FnOnce() + Send>>,
    on_show: Option<Box<dyn FnOnce() + Send>>,
) -> Result<ReferenceCapture, String> {
    ensure_idle(ctx)?;
    let cfg = ctx.load_config();
    let janela = get_free_text(&cfg, "janela").trim().to_string();
    let atraso = delay_sec
        .unwrap_or_else(|| get_number(&cfg, "atraso", 3.0))
        .clamp(0.0, 30.0);

    if let Some(hide) = on_hide {
        hide();
    }
    let _guard = ShowGuard(on_show);
    std::thread::sleep(Duration::from_secs_f64(atraso + 0.7));

    let cap = capture_window_or_screen(ctx, (!janela.is_empty()).then_some(janela.as_str()))?;
    let _ = store_reference(ctx, &cap);
    Ok(cap)
}

/// Immediate reference screen capture (used by Automatico preview and tests).
pub fn capture_reference_screen(ctx: &AppContext, window: Option<&str>) -> Result<String, String> {
    let cap = capture_window_or_screen(ctx, window)?;
    store_reference(ctx, &cap)
}

/// Analyzes a crop rectangle on the last captured reference image and optionally saves it.
/// Validates button name and `w >= 2 && h >= 2`, and checks `existe` when `substituir == false`.
pub fn analyze_and_save_crop_checked(
    ctx: &AppContext,
    rect: (i64, i64, i64, i64),
    save_as_button: Option<&str>,
    substituir: bool,
) -> Result<CropResultDto, String> {
    if rect.2 < 2 || rect.3 < 2 {
        return Err("A seleção está vazia ou pequena demais (mínimo 2×2 px).".into());
    }
    let save_name = if let Some(name) = save_as_button {
        let trimmed = name.trim();
        if !is_valid_button_name(trimmed) {
            return Err(
                "Nome inválido: use até 60 letras, sem \\ / : * ? \" < > | e sem ponto ou espaço no fim."
                    .into(),
            );
        }
        Some(trimmed.to_string())
    } else {
        None
    };

    let slug = ctx.active_game_slug();
    let dir = ctx.game_dir(&slug).join("botoes");
    if let Some(ref name_trimmed) = save_name
        && !substituir
        && find_png_path(&dir, name_trimmed).is_some()
    {
        return Ok(CropResultDto {
            warnings: vec![],
            occurrences: 0,
            confidence: 0.0,
            saved_path: None,
            largura: 0,
            altura: 0,
            existe: true,
        });
    }

    let photo = get_last_reference(ctx)?.image;
    let (crop, analysis) = analyze_crop(&photo, rect);
    if crop.w == 0 || crop.h == 0 {
        return Err("A seleção está vazia.".into());
    }
    let saved_path = if let Some(ref name_trimmed) = save_name {
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Não consegui criar a pasta dos botões: {e}"))?;
        let file = dir.join(format!("{name_trimmed}.png"));
        let encoded = encode_png(&crop)?;
        std::fs::write(&file, encoded)
            .map_err(|e| format!("Não consegui salvar a imagem: {e}"))?;
        ctx.template_cache.clear();
        ctx.emit_log(
            "ferramentas",
            format!(
                "✔ Imagem “{name_trimmed}” salva ({}x{} px).",
                crop.w, crop.h
            ),
        );
        Some(file.display().to_string())
    } else {
        None
    };
    Ok(CropResultDto {
        warnings: analysis.warnings,
        occurrences: analysis.occurrences,
        confidence: (analysis.confidence * 100.0).round() / 100.0,
        saved_path,
        largura: crop.w,
        altura: crop.h,
        existe: false,
    })
}

/// Backward-compatible wrapper (always overwrites when `save_as_button` is `Some`).
pub fn analyze_and_save_crop(
    ctx: &AppContext,
    rect: (i64, i64, i64, i64),
    save_as_button: Option<&str>,
) -> Result<CropResultDto, String> {
    analyze_and_save_crop_checked(ctx, rect, save_as_button, true)
}

/// Loads templates from BOTH the active game `botoes/` and `geral/botoes/` (zero-copy `Arc`).
#[must_use]
pub fn load_active_templates(
    ctx: &AppContext,
) -> std::sync::Arc<[(String, std::sync::Arc<BgrImage>)]> {
    let slug = ctx.active_game_slug();
    let dirs: Vec<PathBuf> = ctx.buttons_dirs(&slug);
    let refs: Vec<&std::path::Path> = dirs.iter().map(PathBuf::as_path).collect();
    ctx.template_cache.load_dir_shared(&refs)
}

fn find_button_in_image(
    ctx: &AppContext,
    photo: &BgrImage,
    name: &str,
    confianca: f64,
) -> Result<LabeledHit, String> {
    let slug = ctx.active_game_slug();
    let dirs = ctx.buttons_dirs(&slug);
    let png_path = dirs
        .iter()
        .find_map(|d| find_png_path(d, name))
        .ok_or_else(|| format!("Não há imagem “{name}” na pasta dos botões do jogo."))?;
    let bytes = std::fs::read(&png_path).map_err(|e| e.to_string())?;
    let tpl = decode_png(&bytes)?;
    let tpls = [(name.to_string(), Arc::new(tpl))];
    let mut cfg = ScaleConfig::default();
    detect_with_pool(&ctx.vision_pool, photo.clone(), &tpls, confianca, &mut cfg, 0.0)
        .into_iter()
        .max_by(|a, b| {
            a.score
                .partial_cmp(&b.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .ok_or_else(|| {
            format!("Não achei “{name}” na foto (o botão estava visível, no mesmo tamanho do PNG?).")
        })
}

pub fn test_vision_on_reference(
    ctx: &AppContext,
    confidence: f64,
) -> Result<Vec<LabeledHit>, String> {
    let photo = get_last_reference(ctx)?.image;
    let tpls = load_active_templates(ctx);
    let mut cfg = ScaleConfig::default();
    Ok(detect_with_pool(
        &ctx.vision_pool,
        photo,
        &tpls,
        confidence,
        &mut cfg,
        0.0,
    ))
}

/// Complete "Testar visão" matching v0.42.3 (`pag_visao.rs::visao_testar`).
pub fn run_vision_test(ctx: &AppContext) -> Result<VisionTestResult, String> {
    let cfg = ctx.load_config();
    let confianca = get_number(&cfg, "confianca", 0.8).clamp(0.3, 1.0);
    let janela = get_free_text(&cfg, "janela").trim().to_string();
    let slug = ctx.active_game_slug();
    let img_dir = ctx.game_dir(&slug).join("botoes");
    let nomes = list_png_names(&img_dir);
    if nomes.is_empty() {
        return Err(
            "Não há imagens na pasta dos botões. Use “Abrir pasta das imagens” no menu Mais."
                .into(),
        );
    }
    let mut tpls: Vec<(String, Arc<BgrImage>)> = Vec::new();
    let mut ignorados: Vec<String> = Vec::new();
    for n in &nomes {
        let Some(p) = find_png_path(&img_dir, n) else {
            continue;
        };
        match std::fs::read(&p)
            .map_err(|e| e.to_string())
            .and_then(|b| decode_png(&b))
        {
            Ok(i) => tpls.push((n.clone(), Arc::new(i))),
            Err(e) => ignorados.push(format!("{n}: {e}")),
        }
    }
    if tpls.is_empty() {
        return Err(format!(
            "Nenhuma imagem pôde ser lida.\n{}",
            ignorados.join("\n")
        ));
    }

    let cap = capture_window_or_screen(ctx, (!janela.is_empty()).then_some(janela.as_str()))?;
    let t0 = Instant::now();
    let mut esc = ScaleConfig::default();
    let hits = detect_with_pool(
        &ctx.vision_pool,
        cap.image.clone(),
        &tpls,
        confianca,
        &mut esc,
        0.0,
    );
    let ms = t0.elapsed().as_millis() as u64;
    let escala = esc.current_scale();

    let mut annotated = cap.image.clone();
    for h in &hits {
        draw_box(&mut annotated, h.x, h.y, h.w, h.h, [0, 220, 0]);
    }
    let achados: Vec<VisionHitInfo> = hits
        .iter()
        .map(|h| {
            let (cx, cy) = h.center();
            VisionHitInfo {
                nome: h.label.clone(),
                confianca: (h.score * 1000.0).round() / 1000.0,
                x: cap.origin.0 + cx,
                y: cap.origin.1 + cy,
                escala: (h.scale * 100.0).round() / 100.0,
            }
        })
        .collect();
    let found_set: BTreeSet<&str> = hits.iter().map(|h| h.label.as_str()).collect();
    let nao_achados: Vec<String> = nomes
        .into_iter()
        .filter(|n| !found_set.contains(n.as_str()))
        .collect();

    Ok(VisionTestResult {
        origem: cap.source,
        largura: cap.image.w,
        altura: cap.image.h,
        ms,
        escala,
        confianca,
        achados,
        nao_achados,
        ignorados,
        annotated_image: annotated,
    })
}

/// Complete "Testar texto (OCR)" matching v0.42.3 (`pag_visao.rs::visao_texto`).
pub fn run_ocr_test(ctx: &AppContext, textos: &str) -> Result<OcrTestResult, String> {
    let alvos: Vec<String> = textos
        .split([',', ';', '\n'])
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if alvos.is_empty() {
        return Err("Digite o texto a procurar (vários separados por vírgula).".into());
    }
    let cfg = ctx.load_config();
    let janela = get_free_text(&cfg, "janela").trim().to_string();
    let cap = capture_window_or_screen(ctx, (!janela.is_empty()).then_some(janela.as_str()))?;

    let t0 = Instant::now();
    let linhas: Vec<Vec<OcrWord>> = ctx.ports.ocr.read_lines(&cap.image)?;
    let ms = t0.elapsed().as_millis() as u64;

    let hits = find_text_in_line(&linhas, &alvos);
    let mut annotated = cap.image.clone();
    for h in &hits {
        draw_box(&mut annotated, h.x, h.y, h.w, h.h, [0, 220, 0]);
    }

    let lidas_set: BTreeSet<&str> = linhas
        .iter()
        .flatten()
        .map(|p| p.text.as_str())
        .collect();
    let lidas: Vec<String> = lidas_set
        .into_iter()
        .take(200)
        .map(str::to_string)
        .collect();

    let achados: Vec<OcrHitInfo> = hits
        .iter()
        .map(|h| {
            let (cx, cy) = h.center();
            OcrHitInfo {
                nome: h.label.clone(),
                x: cap.origin.0 + cx,
                y: cap.origin.1 + cy,
            }
        })
        .collect();
    let found_set: BTreeSet<&str> = hits.iter().map(|h| h.label.as_str()).collect();
    let nao_achados: Vec<String> = alvos
        .into_iter()
        .filter(|a| !found_set.contains(a.as_str()))
        .collect();

    Ok(OcrTestResult {
        origem: cap.source,
        largura: cap.image.w,
        altura: cap.image.h,
        ms,
        achados,
        nao_achados,
        lidas,
        annotated_image: annotated,
    })
}

/// Measures button saturation for step `"normal"`, `"cinza"`, or `"hover"` (matches v0.42.3 `ferr_medir`).
pub fn measure_saturation_step(
    ctx: &AppContext,
    button_name: &str,
    step: &str,
    delay_sec: Option<f64>,
    on_hide: Option<Box<dyn FnOnce() + Send>>,
    on_show: Option<Box<dyn FnOnce() + Send>>,
) -> Result<f64, String> {
    let nome = button_name.trim();
    if nome.is_empty() {
        return Err("Escolha o botão.".into());
    }
    if step != "normal" {
        let has_normal = LAST_SATURATION_PLACE
            .lock()
            .ok()
            .and_then(|g| g.get(&ctx.base_dir).map(|(n, _)| n == nome))
            .unwrap_or(false);
        if !has_normal {
            return Err("Meça primeiro o botão normal (passo 1).".into());
        }
    }
    let cfg = ctx.load_config();
    let confianca = get_number(&cfg, "confianca", 0.8).clamp(0.3, 1.0);
    let cap = capture_reference_interactive(ctx, delay_sec, on_hide, on_show)?;
    let frame = cap.image.to_frame_image();

    let sat = if step == "normal" {
        let hit = find_button_in_image(ctx, &cap.image, nome, confianca)?;
        let s = mean_saturation(&frame, &hit);
        let mut place = LAST_SATURATION_PLACE
            .lock()
            .map_err(|_| "erro interno".to_string())?;
        place.insert(ctx.base_dir.clone(), (nome.to_string(), hit));
        s
    } else {
        let saved_hit = LAST_SATURATION_PLACE
            .lock()
            .map_err(|_| "erro interno".to_string())?
            .get(&ctx.base_dir)
            .filter(|(n, _)| n == nome)
            .map(|(_, hit)| hit.clone());
        match saved_hit {
            Some(hit) => mean_saturation(&frame, &hit),
            None => return Err("Meça primeiro o botão normal (passo 1).".into()),
        }
    };
    Ok((sat * 10.0).round() / 10.0)
}

pub fn calibrate_saturation(
    normal: f64,
    gray: f64,
    hover: Option<f64>,
    save_button: Option<(&AppContext, &str)>,
) -> Result<(Option<f64>, Vec<String>), String> {
    let (limit, warnings) = recommend_saturation_drop(normal, gray, hover);
    if let (Some(val), Some((ctx, name))) = (limit, save_button) {
        let slug = ctx.active_game_slug();
        let (cfg_path, _) = ctx.buttons_config_paths(&slug);
        let mut raw = load_buttons_raw(&cfg_path).unwrap_or_default();
        let prev = raw.clone();
        write_saturation_drop(&mut raw, name, val);
        if let Ok(mut stack) = ctx.undo_stack.lock() {
            stack.push(&cfg_path, prev);
        }
        save_buttons_raw(&cfg_path, &raw)?;
        ctx.emit_log(
            "ferramentas",
            format!("✔ “{name}”: queda_saturacao = {val} gravado."),
        );
    }
    Ok((limit, warnings))
}

/// Saves a drag target from the last captured reference photo, supporting optional `ancora`,
/// real `origin`/`window_rect`, undo snapshot, and descriptive `como` label (matches v0.42.3 `ferr_destino`).
pub fn save_drag_target_from_reference(
    ctx: &AppContext,
    button_name: &str,
    point: (i64, i64),
    ancora: Option<&str>,
) -> Result<DragTargetResult, String> {
    let nome = button_name.trim();
    if nome.is_empty() {
        return Err("Escolha o botão que arrasta.".into());
    }
    let cap = get_last_reference(ctx)?;
    let cfg = ctx.load_config();
    let confianca = get_number(&cfg, "confianca", 0.8).clamp(0.3, 1.0);
    let ancora_clean = ancora.map(str::trim).filter(|a| !a.is_empty());

    let anchor_info: Option<(String, AnchorInfo)> = if let Some(a) = ancora_clean {
        let hit = find_button_in_image(ctx, &cap.image, a, confianca)?;
        let (cx, cy) = hit.center();
        Some((
            a.to_string(),
            (
                cap.origin.0 as f64 + cx as f64,
                cap.origin.1 as f64 + cy as f64,
                hit.scale,
                hit.scale,
                0.0,
            ),
        ))
    } else {
        None
    };

    let destino = calculate_target(
        point,
        cap.origin,
        cap.window_rect,
        anchor_info.as_ref().map(|(n, info)| (n.as_str(), *info)),
    );
    let slug = ctx.active_game_slug();
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let mut raw = load_buttons_raw(&cfg_path).unwrap_or_default();
    let prev = raw.clone();
    write_drag_target(&mut raw, nome, destino.clone());
    if let Ok(mut stack) = ctx.undo_stack.lock() {
        stack.push(&cfg_path, prev);
    }
    save_buttons_raw(&cfg_path, &raw)?;
    ctx.emit_log(
        "ferramentas",
        format!("✔ Destino de “{nome}” gravado: {destino}"),
    );
    let como = if ancora_clean.is_some() {
        "em relação à âncora"
    } else if cap.window_rect.is_some() {
        "como fração da janela do jogo"
    } else {
        "como posição fixa na tela (sem janela do jogo configurada)"
    }
    .to_string();

    Ok(DragTargetResult { destino, como })
}

/// Backward-compatible drag target saver (pushes undo snapshot before saving).
pub fn save_drag_target_from_point(
    ctx: &AppContext,
    button_name: &str,
    point: (i64, i64),
    origin: (i64, i64),
) -> Result<Value, String> {
    let cfg = ctx.load_config();
    let win_title = get_free_text(&cfg, "janela");
    let win_rect = (!win_title.is_empty())
        .then(|| ctx.ports.window.window_rect(Some(win_title)))
        .flatten();
    let target = calculate_target(point, origin, win_rect, None);
    let slug = ctx.active_game_slug();
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let mut raw = load_buttons_raw(&cfg_path).unwrap_or_default();
    let prev = raw.clone();
    write_drag_target(&mut raw, button_name, target.clone());
    if let Ok(mut stack) = ctx.undo_stack.lock() {
        stack.push(&cfg_path, prev);
    }
    save_buttons_raw(&cfg_path, &raw)?;
    ctx.emit_log(
        "ferramentas",
        format!("✔ Destino de “{button_name}” gravado."),
    );
    Ok(target)
}

/// Builds the full rule map (matches v0.42.3 `ferr_mapa`), including annotated image with
/// 6 action colors, drag arrows, arrowheads, and target crosshairs.
pub fn build_rule_map(
    ctx: &AppContext,
    delay_sec: Option<f64>,
    on_hide: Option<Box<dyn FnOnce() + Send>>,
    on_show: Option<Box<dyn FnOnce() + Send>>,
) -> Result<RuleMapResult, String> {
    ensure_idle(ctx)?;
    let cfg = ctx.load_config();
    let confianca = get_number(&cfg, "confianca", 0.8).clamp(0.3, 1.0);
    let slug = ctx.active_game_slug();
    let (cfg_path, gen_cfg) = ctx.buttons_config_paths(&slug);
    let rules = load_merged_rules(&cfg_path, gen_cfg.as_deref())?;
    let tpls = load_active_templates(ctx);
    if tpls.is_empty() {
        return Err("Não há imagens de botões neste jogo (recorte alguns antes).".into());
    }

    let cap = capture_reference_interactive(ctx, delay_sec, on_hide, on_show)?;
    let hits = detect_with_pool(
        &ctx.vision_pool,
        cap.image.clone(),
        &tpls,
        confianca,
        &mut ScaleConfig::default(),
        0.0,
    );

    let action_of = |name: &str| -> &str {
        rules
            .get(name)
            .map_or("clicar", |r| r.acao.as_str())
    };

    let mut anchors: HashMap<String, AnchorInfo> = HashMap::new();
    for h in hits.iter().filter(|h| action_of(&h.label) == "ancora") {
        let (cx, cy) = h.center();
        anchors.insert(
            h.label.clone(),
            (
                (cap.origin.0 + cx) as f64,
                (cap.origin.1 + cy) as f64,
                h.scale,
                h.scale,
                0.0,
            ),
        );
    }

    let achados: Vec<RuleMapHit> = hits
        .iter()
        .map(|h| RuleMapHit {
            nome: h.label.clone(),
            x: h.x,
            y: h.y,
            w: h.w,
            h: h.h,
            certeza: (h.score * 1000.0).round() / 1000.0,
            acao: action_of(&h.label).to_string(),
            auto: rules
                .get(&h.label)
                .is_some_and(|r| r.auto_detect == Some(true)),
        })
        .collect();

    let destinos: Vec<RuleMapTarget> = rules
        .iter()
        .filter(|(_, r)| r.acao == "arrastar")
        .map(|(nome, r)| {
            let visto = hits.iter().find(|h| h.label == *nome);
            let de = visto.map(LabeledHit::center);
            match resolve_target(r, cap.window_rect, &anchors, 0.0, 1e9) {
                Ok((sx, sy)) => RuleMapTarget {
                    nome: nome.clone(),
                    visivel: visto.is_some(),
                    de,
                    ponto: Some((sx - cap.origin.0, sy - cap.origin.1)),
                    motivo: None,
                },
                Err(m) => RuleMapTarget {
                    nome: nome.clone(),
                    visivel: visto.is_some(),
                    de,
                    ponto: None,
                    motivo: Some(m),
                },
            }
        })
        .collect();

    let annotated_image = annotate_rule_map_image(&cap.image, &achados, &destinos);

    Ok(RuleMapResult {
        largura: cap.image.w,
        altura: cap.image.h,
        origem: cap.source,
        image: cap.image,
        annotated_image,
        achados,
        destinos,
    })
}

/// Runs the full game diagnostic (matches v0.42.3 `ferr_diagnostico`) and saves `diagnostico.txt`.
pub fn run_game_diagnostic(
    ctx: &AppContext,
    on_hide: Option<Box<dyn FnOnce() + Send>>,
    on_show: Option<Box<dyn FnOnce() + Send>>,
) -> Result<DiagnosticResult, String> {
    ensure_idle(ctx)?;
    let cfg = ctx.load_config();
    let confianca = get_number(&cfg, "confianca", 0.8).clamp(0.3, 1.0);
    let janela = get_free_text(&cfg, "janela").trim().to_string();
    let slug = ctx.active_game_slug();
    let jogo_nome = {
        let n = ctx.active_game().nome;
        if n.trim().is_empty() { slug.clone() } else { n }
    };
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let img_dir = ctx.game_dir(&slug).join("botoes");
    let dirs = ctx.buttons_dirs(&slug);

    let mut lines: Vec<DiagnosticLine> = Vec::new();
    let mut push = |nivel: &str, texto: String| {
        lines.push(DiagnosticLine {
            nivel: nivel.to_string(),
            texto,
        });
    };

    push(
        "ok",
        format!(
            "Autoclick {} no Windows, jogo “{}”",
            ctx.app_version, jogo_nome
        ),
    );

    // Mouse 1px move & return test
    let (x0, y0) = ctx.ports.input.cursor_pos();
    ctx.ports.input.move_smooth(x0 + 1, y0 + 1, 0.0, 1);
    std::thread::sleep(Duration::from_millis(50));
    let p1 = ctx.ports.input.cursor_pos();
    ctx.ports.input.move_smooth(x0, y0, 0.0, 1);
    if p1 == (x0 + 1, y0 + 1) {
        push(
            "ok",
            format!(
                "SendInput: pediu ({},{}), o cursor foi para ({},{})",
                x0 + 1,
                y0 + 1,
                p1.0,
                p1.1
            ),
        );
    } else {
        push(
            "aviso",
            format!(
                "SendInput: pediu ({},{}), o cursor foi para ({},{}): diferença indica escala de tela/DPI; o clique pode errar o alvo",
                x0 + 1,
                y0 + 1,
                p1.0,
                p1.1
            ),
        );
    }

    let (_, _, tw, th) = ctx.ports.capture.virtual_screen_rect();
    let sys = ctx.ports.sysinfo.diagnostics();
    push(
        "ok",
        format!(
            "tela principal {tw}x{th} px, Windows {} (build {})",
            sys.windows_version, sys.build_number
        ),
    );

    // OCR check
    match ctx.ports.ocr.read_lines(&BgrImage::new(64, 32)) {
        Ok(_) => push("ok", "OCR do Windows disponível".into()),
        Err(x) => push(
            "aviso",
            format!(
                "OCR do Windows indisponível ({x}); só é preciso nos modos texto e automático"
            ),
        ),
    }

    // Game window check
    let mut tem_janela = false;
    if janela.is_empty() {
        push(
            "aviso",
            "sem janela configurada: a busca usa a tela inteira".into(),
        );
    } else if let Some(r) = ctx.ports.window.window_rect(Some(&janela)) {
        tem_janela = true;
        push(
            "ok",
            format!("janela “{janela}”: {}x{} em ({},{})", r.2, r.3, r.0, r.1),
        );
        if ctx.ports.window.is_window_active(&janela) {
            push("ok", "a janela está ativa".into());
        } else {
            push(
                "aviso",
                "a janela NÃO está ativa agora (clique nela antes de iniciar)".into(),
            );
        }
    } else {
        push(
            "erro",
            format!("janela “{janela}” não encontrada (aberta? minimizada? título certo?)"),
        );
    }

    // Photo capture + 3-frame benchmark + template detection
    let cap_win = if tem_janela {
        Some(janela.as_str())
    } else {
        None
    };
    let cap_res = {
        if let Some(hide) = on_hide {
            hide();
        }
        let _guard = ShowGuard(on_show);
        std::thread::sleep(Duration::from_secs_f64(1.7));
        capture_window_or_screen(ctx, cap_win)
    };

    match cap_res {
        Ok(cap) => {
            let t0 = Instant::now();
            for _ in 0..3 {
                let _ = ctx
                    .ports
                    .capture
                    .capture(cap.window_rect, ctx.capture_mode());
            }
            let ms = t0.elapsed().as_millis() as f64 / 3.0;
            push(
                "ok",
                format!(
                    "captura ({}): {}x{} px em {ms:.0} ms",
                    cap.source, cap.image.w, cap.image.h
                ),
            );
            if ms > 250.0 {
                push(
                    "aviso",
                    "captura lenta (>250 ms): reduza a janela do jogo".into(),
                );
            }

            let mut tpls: Vec<(String, Arc<BgrImage>)> = Vec::new();
            let mut seen_names: BTreeSet<String> = BTreeSet::new();
            let mut ignorados: Vec<String> = Vec::new();
            for dir in &dirs {
                for n in list_png_names(dir) {
                    if !seen_names.insert(n.clone()) {
                        continue;
                    }
                    let Some(p) = find_png_path(dir, &n) else {
                        continue;
                    };
                    match std::fs::read(&p)
                        .map_err(|e| e.to_string())
                        .and_then(|b| decode_png(&b))
                    {
                        Ok(i) => tpls.push((n, Arc::new(i))),
                        Err(e) => ignorados.push(format!("{n}: {e}")),
                    }
                }
            }
            for ig in ignorados {
                push("aviso", format!("imagem ignorada: {ig}"));
            }
            if tpls.is_empty() {
                push(
                    "aviso",
                    "não há imagens de botões neste jogo (recorte alguns na aba Ferramentas)"
                        .into(),
                );
            } else {
                let t1 = Instant::now();
                let hits = detect_with_pool(
                    &ctx.vision_pool,
                    cap.image,
                    &tpls,
                    confianca,
                    &mut ScaleConfig::default(),
                    0.0,
                );
                let tdet = t1.elapsed().as_millis();
                push(
                    "ok",
                    format!(
                        "{} imagem(ns) de botão; {} reconhecida(s) agora ({tdet} ms)",
                        tpls.len(),
                        hits.len()
                    ),
                );
                for h in &hits {
                    push(
                        "ok",
                        format!(
                            "   {}: certeza {:.2}, escala {:.2}",
                            h.label, h.score, h.scale
                        ),
                    );
                }
                if hits.is_empty() {
                    push(
                        "aviso",
                        "nenhum botão reconhecido agora (jogo na tela? mesmo tamanho dos PNGs?)"
                            .into(),
                    );
                }
            }
        }
        Err(e) => push("erro", format!("captura: {e}")),
    }

    for (nivel, msg) in validate_buttons_config(&cfg_path, &img_dir) {
        push(if nivel == "erro" { "erro" } else { "aviso" }, msg);
    }

    let has_error = lines.iter().any(|l| l.nivel == "erro");
    lines.push(DiagnosticLine {
        nivel: if has_error { "erro" } else { "ok" }.to_string(),
        texto: if has_error {
            "Resultado: há problemas (✖) acima; corrija antes de usar.".to_string()
        } else {
            "Resultado: pronto para um teste real (use Pré-visualizar no Automático e depois Iniciar)."
                .to_string()
        },
    });

    let mut text = String::new();
    for l in &lines {
        let sym = match l.nivel.as_str() {
            "ok" => "✔",
            "aviso" => "⚠",
            _ => "✖",
        };
        let _ = writeln!(text, "{sym} {}", l.texto);
    }
    let arq = ctx.base_dir.join("diagnostico.txt");
    let arquivo = std::fs::write(&arq, &text)
        .ok()
        .map(|()| arq.display().to_string());

    Ok(DiagnosticResult {
        linhas: lines,
        arquivo,
    })
}

pub fn test_ocr_on_reference(ctx: &AppContext, words_csv: &str) -> Result<Vec<LabeledHit>, String> {
    let photo = get_last_reference(ctx)?.image;
    let lines: Vec<Vec<OcrWord>> = ctx.ports.ocr.read_lines(&photo)?;
    let targets: Vec<String> = words_csv
        .split([',', ';'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Ok(find_text_in_line(&lines, &targets))
}

// ------------------------------------------------------------------ //
// Image annotation helpers (BGR8 pixel drawing, zero external deps)
// ------------------------------------------------------------------ //

/// Returns exact v0.42.3 BGR color for a rule action.
#[must_use]
pub fn action_color_bgr(acao: &str) -> [u8; 3] {
    match acao {
        "arrastar" => [0x3c, 0x92, 0xfb], // #fb923c
        "inicio" => [0xef, 0x46, 0xd9],   // #d946ef
        "ancora" => [0xd4, 0xb6, 0x06],   // #06b6d4
        "marcador" => [0xaf, 0xa3, 0x9c], // #9ca3af
        "erro" => [0x44, 0x44, 0xef],     // #ef4444
        _ => [0x5e, 0xc5, 0x22],          // #22c55e (clicar)
    }
}

fn put_pixel_checked(img: &mut BgrImage, x: i64, y: i64, bgr: [u8; 3]) {
    if x >= 0 && y >= 0 && (x as usize) < img.w && (y as usize) < img.h {
        img.set_pixel(x as usize, y as usize, bgr);
    }
}

/// Draws a 2px rectangular outline on `img` (matches v0.42.3 `pag_visao.rs::caixa`).
pub fn draw_box(img: &mut BgrImage, x: i64, y: i64, w: i64, h: i64, bgr: [u8; 3]) {
    for t in 0..2 {
        for i in 0..w {
            put_pixel_checked(img, x + i, y + t, bgr);
            put_pixel_checked(img, x + i, y + h - 1 - t, bgr);
        }
        for j in 0..h {
            put_pixel_checked(img, x + t, y + j, bgr);
            put_pixel_checked(img, x + w - 1 - t, y + j, bgr);
        }
    }
}

fn draw_thick_line(img: &mut BgrImage, x0: i64, y0: i64, x1: i64, y1: i64, bgr: [u8; 3]) {
    let dx = (x1 - x0).abs();
    let dy = (y1 - y0).abs();
    let steps = dx.max(dy).max(1);
    for i in 0..=steps {
        let px = x0 + (x1 - x0) * i / steps;
        let py = y0 + (y1 - y0) * i / steps;
        for ox in 0..=1 {
            for oy in 0..=1 {
                put_pixel_checked(img, px + ox, py + oy, bgr);
            }
        }
    }
}

fn draw_arrowhead(img: &mut BgrImage, x0: f64, y0: f64, x1: f64, y1: f64, bgr: [u8; 3]) {
    let ang = (y1 - y0).atan2(x1 - x0);
    let len = 12.0;
    let lx = x1 - len * (ang - 0.4).cos();
    let ly = y1 - len * (ang - 0.4).sin();
    let rx = x1 - len * (ang + 0.4).cos();
    let ry = y1 - len * (ang + 0.4).sin();
    for s in 0..=12 {
        let t = f64::from(s) / 12.0;
        let ax = lx + (rx - lx) * t;
        let ay = ly + (ry - ly) * t;
        draw_thick_line(
            img,
            x1.round() as i64,
            y1.round() as i64,
            ax.round() as i64,
            ay.round() as i64,
            bgr,
        );
    }
}

fn draw_crosshair(img: &mut BgrImage, cx: i64, cy: i64, half: i64, bgr: [u8; 3]) {
    for d in -half..=half {
        for t in 0..=1 {
            put_pixel_checked(img, cx + d, cy + t, bgr);
            put_pixel_checked(img, cx + t, cy + d, bgr);
        }
    }
}

/// Produces an annotated copy of the rule map photo with 6-color boxes, drag arrows, and crosshairs.
#[must_use]
pub fn annotate_rule_map_image(
    base: &BgrImage,
    achados: &[RuleMapHit],
    destinos: &[RuleMapTarget],
) -> BgrImage {
    let mut out = base.clone();
    for a in achados {
        draw_box(&mut out, a.x, a.y, a.w, a.h, action_color_bgr(&a.acao));
    }
    for t in destinos {
        let Some((px, py)) = t.ponto else {
            continue;
        };
        // Red (#ef4444) when visible, orange (#fb923c) when source not visible
        let bgr = if t.visivel {
            [0x44, 0x44, 0xef]
        } else {
            [0x3c, 0x92, 0xfb]
        };
        if let Some((x0, y0)) = t.de {
            draw_thick_line(&mut out, x0, y0, px, py, bgr);
            draw_arrowhead(&mut out, x0 as f64, y0 as f64, px as f64, py as f64, bgr);
        }
        draw_crosshair(&mut out, px, py, 10, bgr);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_button_names_match_v042_rules() {
        assert!(is_valid_button_name("maximo"));
        assert!(is_valid_button_name("jogar_novamente"));
        assert!(!is_valid_button_name(""));
        assert!(!is_valid_button_name("a/b"));
        assert!(!is_valid_button_name("a:b"));
        assert!(!is_valid_button_name("fim."));
        assert!(!is_valid_button_name("espaco "));
        assert!(!is_valid_button_name(&"x".repeat(61)));
    }
}
