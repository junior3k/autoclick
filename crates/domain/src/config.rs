//! GUI configuration schema, validation, and defaults (`autoclick_gui.json`).

use crate::hotkey::parse_combo;
use crate::vision_types::{CaptureMode, CpuProfile};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;
use std::collections::BTreeMap;

pub const HOTKEY_DEFS: [(&str, &str, &str, &str); 5] = [
    ("pausar", "atalho_pausar", "F8", "Pausar"),
    ("parar", "atalho_parar", "F9", "Parar"),
    ("gravar", "atalho_gravar", "F10", "Gravar"),
    ("reproduzir", "atalho_reproduzir", "F11", "Reproduzir"),
    ("passo", "atalho_passo", "F6", "Próximo passo"),
];

enum FieldKind {
    Options(&'static [&'static str]),
    Bool,
    Int(i64, i64),
    Float(f64, f64),
    Text(usize),
    Hotkey,
}

fn field_kind(key: &str) -> Option<FieldKind> {
    Some(match key {
        "tema" => FieldKind::Options(&["escuro", "claro"]),
        "coordenadas" => FieldKind::Options(&["topo", "rodape", "oculto"]),
        "atalho_pausar" | "atalho_parar" | "atalho_gravar" | "atalho_reproduzir"
        | "atalho_passo" => FieldKind::Hotkey,
        "janela" | "teclas_opostas" => FieldKind::Text(200),
        "jogo" => FieldKind::Text(80),
        "perfil_cpu" => FieldKind::Options(&["leve", "normal", "rapido"]),
        "captura_modo" => FieldKind::Options(&["auto", "wgc", "gdi"]),
        "som_volta" | "som_gravacao" | "som_reproducao" | "som_contagem" | "detectar_jogo"
        | "checar_janela" | "teclado" | "gravar_roda" | "passo_esconder" | "voltar_esconder"
        | "atualizar_ao_abrir" | "icone_bandeja" | "notificar_windows" | "osd_ativo"
        | "osd_estado" | "osd_metricas" | "osd_atalhos" | "osd_jogo" | "osd_coordenadas"
        | "osd_destravado" => FieldKind::Bool,
        "som_tipo" => FieldKind::Options(&["sino", "gota", "marimba", "discreto", "arquivo"]),
        "som_volume" => FieldKind::Float(0.0, 100.0),
        "som_arquivo" | "log" | "relatorio" | "webhook" | "palavras" => FieldKind::Text(500),
        "atraso" | "passo_contagem" => FieldKind::Int(0, 60),
        "velocidade" => FieldKind::Float(0.1, 5.0),
        "pausa_loop" | "cooldown" => FieldKind::Float(0.0, 3600.0),
        "modo_auto" => FieldKind::Options(&["imagem", "texto", "auto"]),
        "confianca" => FieldKind::Float(0.3, 1.0),
        "intervalo" => FieldKind::Float(0.1, 60.0),
        "variacao" => FieldKind::Float(0.0, 0.9),
        "escala" => FieldKind::Text(30),
        "max_cliques" => FieldKind::Int(0, 1_000_000),
        "duracao_auto" | "inatividade" => FieldKind::Float(0.0, 604_800.0),
        "janela_max" | "tela_parada" => FieldKind::Float(0.0, 86_400.0),
        "ao_travar" => FieldKind::Options(&["avisar", "parar"]),
        "osd_modo" => {
            FieldKind::Options(&["hud_avisos", "hud", "avisos", "hud_deteccao", "completo"])
        }
        "osd_visibilidade" => FieldKind::Options(&["sempre", "executando", "segundo_plano"]),
        "osd_densidade" => FieldKind::Options(&["pilula", "cartao"]),
        "osd_tema" => FieldKind::Options(&["app", "escuro", "claro"]),
        "osd_opacidade" => FieldKind::Int(45, 100),
        "osd_x" | "osd_y" => FieldKind::Int(-16_384, 32_768),
        _ => return None,
    })
}

#[must_use]
pub fn is_valid_config_value(key: &str, value: &Value) -> bool {
    match field_kind(key) {
        Some(FieldKind::Options(opts)) => value.as_str().is_some_and(|v| opts.contains(&v)),
        Some(FieldKind::Bool) => value.is_boolean(),
        Some(FieldKind::Int(a, b)) => value.as_i64().is_some_and(|n| (a..=b).contains(&n)),
        Some(FieldKind::Float(a, b)) => value
            .as_f64()
            .is_some_and(|n| n.is_finite() && n >= a && n <= b),
        Some(FieldKind::Text(max)) => value.as_str().is_some_and(|t| t.chars().count() <= max),
        Some(FieldKind::Hotkey) => value
            .as_str()
            .is_some_and(|t| t.chars().count() <= 40 && parse_combo(t).is_some()),
        None => false,
    }
}

#[must_use]
pub fn get_hotkey<'a>(cfg: &'a Map<String, Value>, which: &str) -> &'a str {
    let (_, key, default, _) = HOTKEY_DEFS
        .iter()
        .find(|a| a.0 == which)
        .copied()
        .unwrap_or(HOTKEY_DEFS[0]);
    get_text(cfg, key, default)
}

#[must_use]
pub fn get_bool(cfg: &Map<String, Value>, key: &str, default: bool) -> bool {
    cfg.get(key)
        .filter(|v| is_valid_config_value(key, v))
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

#[must_use]
pub fn get_number(cfg: &Map<String, Value>, key: &str, default: f64) -> f64 {
    cfg.get(key)
        .filter(|v| is_valid_config_value(key, v))
        .and_then(Value::as_f64)
        .unwrap_or(default)
}

#[must_use]
pub fn get_text<'a>(cfg: &'a Map<String, Value>, key: &str, default: &'a str) -> &'a str {
    cfg.get(key)
        .filter(|v| is_valid_config_value(key, v))
        .and_then(Value::as_str)
        .unwrap_or(default)
}

#[must_use]
pub fn get_free_text<'a>(cfg: &'a Map<String, Value>, key: &str) -> &'a str {
    cfg.get(key).and_then(Value::as_str).map_or("", str::trim)
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(default)]
pub struct AppConfig {
    pub jogo: String,
    pub janela: String,
    pub perfil_cpu: CpuProfile,
    pub captura_modo: CaptureMode,
    pub atalho_pausar: String,
    pub atalho_parar: String,
    pub atalho_gravar: String,
    pub atalho_reproduzir: String,
    pub atalho_passo: String,
    pub tema: String,
    pub coordenadas: String,
    #[serde(flatten)]
    #[specta(skip)]
    pub extras: BTreeMap<String, Value>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            jogo: String::new(),
            janela: String::new(),
            perfil_cpu: CpuProfile::Normal,
            captura_modo: CaptureMode::Auto,
            atalho_pausar: "F8".into(),
            atalho_parar: "F9".into(),
            atalho_gravar: "F10".into(),
            atalho_reproduzir: "F11".into(),
            atalho_passo: "F6".into(),
            tema: "escuro".into(),
            coordenadas: "rodape".into(),
            extras: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_osd_config_keys() {
        assert!(is_valid_config_value("osd_ativo", &json!(true)));
        assert!(!is_valid_config_value("osd_ativo", &json!("sim")));
        assert!(is_valid_config_value("osd_modo", &json!("hud_avisos")));
        assert!(is_valid_config_value("osd_modo", &json!("completo")));
        assert!(!is_valid_config_value("osd_modo", &json!("invalido")));
        assert!(is_valid_config_value(
            "osd_visibilidade",
            &json!("segundo_plano")
        ));
        assert!(!is_valid_config_value("osd_visibilidade", &json!("nunca")));
        assert!(is_valid_config_value("osd_densidade", &json!("cartao")));
        assert!(is_valid_config_value("osd_tema", &json!("app")));
        assert!(is_valid_config_value("osd_opacidade", &json!(45)));
        assert!(is_valid_config_value("osd_opacidade", &json!(100)));
        assert!(!is_valid_config_value("osd_opacidade", &json!(10)));
        assert!(!is_valid_config_value("osd_opacidade", &json!(120)));
        assert!(is_valid_config_value("osd_x", &json!(-1920)));
        assert!(is_valid_config_value("osd_y", &json!(1080)));
        assert!(!is_valid_config_value("osd_x", &json!(99_999)));
    }
}
