//! Vision calibration tools: loads `[game_botoes, general_botoes]`, crop analysis, saturation, OCR test.

use crate::ports::AppEvent;
use crate::state::AppContext;
use autoclick_domain::config::get_free_text;
use autoclick_domain::text::{OcrWord, find_text_in_line};
use autoclick_domain::tools::{
    calculate_target, recommend_saturation_drop, write_drag_target, write_saturation_drop,
};
use autoclick_storage::buttons_store::{load_buttons_raw, save_buttons_raw};
use autoclick_vision::crop_analysis::analyze_crop;
use autoclick_vision::image_io::{BgrImage, decode_png, encode_png};
use autoclick_vision::matcher::{ScaleConfig, detect_with_pool};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct CropResultDto {
    pub warnings: Vec<String>,
    pub occurrences: usize,
    pub confidence: f64,
    pub saved_path: Option<String>,
}

pub fn capture_reference_screen(ctx: &AppContext, window: Option<&str>) -> Result<String, String> {
    let rect = window
        .filter(|w| !w.trim().is_empty())
        .and_then(|w| ctx.ports.window.window_rect(Some(w)));
    let (img, _) = ctx.ports.capture.capture(rect, ctx.capture_mode())?;
    let png = encode_png(&img)?;
    if let Ok(mut g) = ctx.last_preview_png.lock() {
        *g = Some(png);
    }
    let ts = chrono::Utc::now().timestamp_millis();
    let url = crate::state::preview_url(&format!("live/screen.png?t={ts}"));
    ctx.events
        .emit(AppEvent::PreviewUpdated { url: url.clone() });
    Ok(url)
}

pub fn analyze_and_save_crop(
    ctx: &AppContext,
    rect: (i64, i64, i64, i64),
    save_as_button: Option<&str>,
) -> Result<CropResultDto, String> {
    let png_bytes = ctx
        .last_preview_png
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Capture uma tela de referência primeiro.".to_string())?;
    let photo = decode_png(&png_bytes)?;
    let (crop, analysis) = analyze_crop(&photo, rect);
    let saved_path = if let Some(name) = save_as_button.filter(|n| !n.trim().is_empty()) {
        let name_trimmed = name.trim();
        let slug = ctx.active_game_slug();
        let dir = ctx.game_dir(&slug).join("botoes");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join(format!("{name_trimmed}.png"));
        let encoded = encode_png(&crop)?;
        std::fs::write(&file, encoded).map_err(|e| e.to_string())?;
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
        confidence: analysis.confidence,
        saved_path,
    })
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

pub fn test_vision_on_reference(
    ctx: &AppContext,
    confidence: f64,
) -> Result<Vec<autoclick_domain::vision_types::LabeledHit>, String> {
    let png_bytes = ctx
        .last_preview_png
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Capture uma tela de referência primeiro.".to_string())?;
    let photo = decode_png(&png_bytes)?;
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
        write_saturation_drop(&mut raw, name, val);
        save_buttons_raw(&cfg_path, &raw)?;
        ctx.emit_log(
            "ferramentas",
            format!("✔ “{name}”: queda_saturacao = {val} gravado."),
        );
    }
    Ok((limit, warnings))
}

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
    write_drag_target(&mut raw, button_name, target.clone());
    save_buttons_raw(&cfg_path, &raw)?;
    ctx.emit_log(
        "ferramentas",
        format!("✔ Destino de “{button_name}” gravado."),
    );
    Ok(target)
}

pub fn test_ocr_on_reference(
    ctx: &AppContext,
    words_csv: &str,
) -> Result<Vec<autoclick_domain::vision_types::LabeledHit>, String> {
    let png_bytes = ctx
        .last_preview_png
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Capture uma tela de referência primeiro.".to_string())?;
    let photo = decode_png(&png_bytes)?;
    let lines: Vec<Vec<OcrWord>> = ctx.ports.ocr.read_lines(&photo)?;
    let targets: Vec<String> = words_csv
        .split([',', ';'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Ok(find_text_in_line(&lines, &targets))
}
