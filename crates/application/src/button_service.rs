//! Button rules, form editing, per-game undo stack, validation, and PNG capture helpers.

use crate::state::AppContext;
use autoclick_domain::rules::{
    FormFields, fields_to_rule, fields_to_stage, rule_to_fields, stage_to_fields, summarize_rule,
};
use autoclick_storage::buttons_store::{
    find_png_path, list_png_names, load_buttons_raw, save_buttons_raw, validate_buttons_config,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ButtonItem {
    pub nome: String,
    pub tem_imagem: bool,
    pub tem_regra: bool,
    pub resumo: String,
    pub largura: Option<u32>,
    pub altura: Option<u32>,
    pub preview_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ButtonsOverview {
    pub jogo: String,
    pub jogo_nome: String,
    pub pasta_relativa: String,
    pub erro: Option<String>,
    pub botoes: Vec<ButtonItem>,
    pub etapas: Vec<FormFields>,
    pub problemas: Vec<(String, String)>,
    pub pode_desfazer: bool,
    pub pode_refazer: bool,
}

#[must_use]
pub fn get_buttons_overview(ctx: &AppContext) -> ButtonsOverview {
    let slug = ctx.active_game_slug();
    let jogo_nome = {
        let n = ctx.active_game().nome;
        if n.trim().is_empty() { slug.clone() } else { n }
    };
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let img_dir = ctx.game_dir(&slug).join("botoes");
    let pasta_relativa = img_dir.strip_prefix(&ctx.base_dir).map_or_else(
        |_| img_dir.display().to_string(),
        |p| p.display().to_string(),
    );

    let raw = match load_buttons_raw(&cfg_path) {
        Ok(r) => r,
        Err(e) => {
            let problemas = validate_buttons_config(&cfg_path, &img_dir);
            return ButtonsOverview {
                jogo: slug,
                jogo_nome,
                pasta_relativa,
                erro: Some(e),
                botoes: vec![],
                etapas: vec![],
                problemas,
                pode_desfazer: false,
                pode_refazer: false,
            };
        }
    };
    let pngs = list_png_names(&img_dir);
    let png_set: BTreeSet<&str> = pngs.iter().map(String::as_str).collect();

    let mut ordered_names: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (k, v) in &raw {
        if !k.starts_with('_') && v.is_object() {
            ordered_names.push(k.clone());
            seen.insert(k.clone());
        }
    }
    for p in &pngs {
        if !seen.contains(p) {
            ordered_names.push(p.clone());
            seen.insert(p.clone());
        }
    }

    let mut botoes = Vec::with_capacity(ordered_names.len());
    for nome in ordered_names {
        let tem_imagem = png_set.contains(nome.as_str());
        let rule_obj = raw.get(&nome).and_then(Value::as_object);
        let tem_regra = rule_obj.is_some();
        let resumo = rule_obj.map_or_else(
            || "sem regra: é clicado sempre que aparece".into(),
            summarize_rule,
        );
        let (largura, altura) = if tem_imagem
            && let Some(p) = find_png_path(&img_dir, &nome)
            && let Some((w, h)) = autoclick_storage::buttons_store::png_dimensions_from_path(&p)
        {
            (Some(w), Some(h))
        } else {
            (None, None)
        };
        let preview_url =
            tem_imagem.then(|| crate::state::preview_url(&format!("button/{slug}/{nome}.png")));
        botoes.push(ButtonItem {
            nome,
            tem_imagem,
            tem_regra,
            resumo,
            largura,
            altura,
            preview_url,
        });
    }

    let etapas = raw
        .get("_fluxo")
        .and_then(Value::as_array)
        .map_or(vec![], |arr| {
            arr.iter()
                .filter_map(Value::as_object)
                .map(stage_to_fields)
                .collect()
        });

    let png_owned_set: BTreeSet<String> = pngs.into_iter().collect();
    let problemas = autoclick_storage::buttons_store::validate_buttons_config_loaded(
        &raw,
        &png_owned_set,
        &img_dir,
    );
    let (pode_desfazer, pode_refazer) = ctx.undo_stack.lock().map_or((false, false), |s| {
        (s.can_undo(&cfg_path), s.can_redo(&cfg_path))
    });

    ButtonsOverview {
        jogo: slug,
        jogo_nome,
        pasta_relativa,
        erro: None,
        botoes,
        etapas,
        problemas,
        pode_desfazer,
        pode_refazer,
    }
}

#[must_use]
pub fn get_button_fields(ctx: &AppContext, name: &str) -> FormFields {
    let slug = ctx.active_game_slug();
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let raw = load_buttons_raw(&cfg_path).unwrap_or_default();
    let empty = Map::new();
    let rule = raw.get(name).and_then(Value::as_object).unwrap_or(&empty);
    rule_to_fields(rule)
}

pub fn save_button_fields(
    ctx: &AppContext,
    name: &str,
    fields: &FormFields,
) -> Result<Vec<String>, String> {
    let slug = ctx.active_game_slug();
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let mut raw = load_buttons_raw(&cfg_path)?;
    let prev = raw.clone();
    let orig = raw
        .get(name)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let (new_rule, errors) = fields_to_rule(&orig, fields);
    if !errors.is_empty() {
        return Ok(errors);
    }
    raw.insert(name.to_string(), Value::Object(new_rule));
    if let Ok(mut stack) = ctx.undo_stack.lock() {
        stack.push(&cfg_path, prev);
    }
    save_buttons_raw(&cfg_path, &raw)?;
    ctx.emit_log("botoes", format!("✔ Regra “{name}” salva."));
    Ok(vec![])
}

pub fn delete_button_rule(ctx: &AppContext, name: &str) -> Result<(), String> {
    let slug = ctx.active_game_slug();
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let mut raw = load_buttons_raw(&cfg_path)?;
    if raw.contains_key(name) {
        let prev = raw.clone();
        raw.remove(name);
        if let Ok(mut stack) = ctx.undo_stack.lock() {
            stack.push(&cfg_path, prev);
        }
        save_buttons_raw(&cfg_path, &raw)?;
        ctx.emit_log(
            "botoes",
            format!("Regra “{name}” removida (a imagem continua na pasta)."),
        );
    }
    Ok(())
}

pub fn save_stages(ctx: &AppContext, stages: &[FormFields]) -> Result<Vec<String>, String> {
    let mut built = Vec::with_capacity(stages.len());
    for st in stages {
        let (obj, errs) = fields_to_stage(st);
        if !errs.is_empty() {
            return Ok(errs);
        }
        built.push(Value::Object(obj));
    }
    let slug = ctx.active_game_slug();
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let mut raw = load_buttons_raw(&cfg_path)?;
    let prev = raw.clone();
    if built.is_empty() {
        raw.remove("_fluxo");
    } else {
        raw.insert("_fluxo".into(), Value::Array(built));
    }
    if let Ok(mut stack) = ctx.undo_stack.lock() {
        stack.push(&cfg_path, prev);
    }
    save_buttons_raw(&cfg_path, &raw)?;
    ctx.emit_log("botoes", "✔ Etapas do jogo salvas.");
    Ok(vec![])
}

pub fn undo_buttons_edit(ctx: &AppContext) -> Result<bool, String> {
    let slug = ctx.active_game_slug();
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let current = load_buttons_raw(&cfg_path).unwrap_or_default();
    let snapshot = ctx
        .undo_stack
        .lock()
        .map_err(|_| "erro interno".to_string())?
        .undo(&cfg_path, current);
    let Some(prev) = snapshot else {
        return Ok(false);
    };
    save_buttons_raw(&cfg_path, &prev)?;
    Ok(true)
}

pub fn redo_buttons(ctx: &AppContext) -> Result<bool, String> {
    let slug = ctx.active_game_slug();
    let (cfg_path, _) = ctx.buttons_config_paths(&slug);
    let current = load_buttons_raw(&cfg_path).unwrap_or_default();
    let snapshot = ctx
        .undo_stack
        .lock()
        .map_err(|_| "erro interno".to_string())?
        .redo(&cfg_path, current);
    let Some(next) = snapshot else {
        return Ok(false);
    };
    save_buttons_raw(&cfg_path, &next)?;
    Ok(true)
}
