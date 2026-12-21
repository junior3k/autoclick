//! Atomic persistence for `config/autoclick_gui.json` with strict batch validation.

use crate::atomic::{read_json, write_atomic_json};
use autoclick_domain::config::{HOTKEY_DEFS, get_hotkey, is_valid_config_value};
use autoclick_domain::hotkey::{canonical_hotkey, validate_hotkey};
use serde_json::{Map, Value};
use std::io;
use std::path::Path;

fn is_known_config_key(key: &str) -> bool {
    matches!(
        key,
        "tema"
            | "coordenadas"
            | "atalho_pausar"
            | "atalho_parar"
            | "atalho_gravar"
            | "atalho_reproduzir"
            | "atalho_passo"
            | "janela"
            | "teclas_opostas"
            | "jogo"
            | "perfil_cpu"
            | "captura_modo"
            | "som_volta"
            | "som_gravacao"
            | "som_reproducao"
            | "som_contagem"
            | "detectar_jogo"
            | "checar_janela"
            | "teclado"
            | "gravar_roda"
            | "passo_esconder"
            | "voltar_esconder"
            | "atualizar_ao_abrir"
            | "icone_bandeja"
            | "notificar_windows"
            | "som_tipo"
            | "som_volume"
            | "som_arquivo"
            | "log"
            | "relatorio"
            | "webhook"
            | "palavras"
            | "atraso"
            | "passo_contagem"
            | "velocidade"
            | "pausa_loop"
            | "cooldown"
            | "modo_auto"
            | "confianca"
            | "intervalo"
            | "variacao"
            | "escala"
            | "max_cliques"
            | "duracao_auto"
            | "inatividade"
            | "janela_max"
            | "tela_parada"
            | "ao_travar"
            | "osd_ativo"
            | "osd_modo"
            | "osd_visibilidade"
            | "osd_estado"
            | "osd_metricas"
            | "osd_atalhos"
            | "osd_jogo"
            | "osd_coordenadas"
            | "osd_densidade"
            | "osd_tema"
            | "osd_opacidade"
            | "osd_destravado"
            | "osd_x"
            | "osd_y"
    )
}

fn normalize_value(key: &str, value: Value) -> Value {
    if matches!(
        key,
        "atraso" | "passo_contagem" | "max_cliques" | "osd_opacidade" | "osd_x" | "osd_y"
    ) && let Some(f) = value.as_f64()
        && value.as_i64().is_none()
        && f.is_finite()
        && f.fract() == 0.0
    {
        return Value::from(f as i64);
    }
    value
}

#[must_use]
pub fn load_config(path: &Path) -> Map<String, Value> {
    match read_json(path) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

pub fn save_config(path: &Path, cfg: &Map<String, Value>) -> io::Result<()> {
    write_atomic_json(path, &Value::Object(cfg.clone()))
}

pub fn update_one(path: &Path, key: &str, value: Value) -> io::Result<bool> {
    update_many(path, [(key.to_string(), value)])
}

/// Strictly validates and applies a batch of config updates in a single atomic file write.
/// Unknown keys are ignored for cross-version compatibility; known keys with invalid values,
/// reserved hotkeys, or duplicate hotkeys return `Err(InvalidInput)` with a PT-BR reason.
pub fn update_many<I>(path: &Path, updates: I) -> io::Result<bool>
where
    I: IntoIterator<Item = (String, Value)>,
{
    let mut cfg = load_config(path);
    let mut changed = false;
    for (k, raw_v) in updates {
        if !is_known_config_key(&k) {
            continue;
        }
        let mut v = normalize_value(&k, raw_v);
        if !is_valid_config_value(&k, &v) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Configuração inválida: {k} = {v}"),
            ));
        }
        if let Some((action, _, _, _)) = HOTKEY_DEFS.iter().find(|a| a.1 == k).copied() {
            let txt = v.as_str().unwrap_or("");
            if let Some(reason) = validate_hotkey(txt) {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, reason));
            }
            let canon = canonical_hotkey(txt).unwrap_or_default();
            if let Some((_, _, _, other_label)) = HOTKEY_DEFS.iter().find(|(other_act, _, _, _)| {
                *other_act != action
                    && canonical_hotkey(get_hotkey(&cfg, other_act)).as_deref()
                        == Some(canon.as_str())
            }) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("Essa combinação já é o atalho de {other_label}. Escolha outra."),
                ));
            }
            v = Value::String(canon);
        }
        if cfg.get(&k) != Some(&v) {
            cfg.insert(k, v);
            changed = true;
        }
    }
    if !changed {
        return Ok(false);
    }
    save_config(path, &cfg)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_invalid_values_reserved_and_duplicate_hotkeys() {
        let dir = std::env::temp_dir().join(format!("autoclick_cfg_strict_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("cfg.json");
        let _ = std::fs::remove_file(&p);

        assert!(update_one(&p, "velocidade", json!(99.0)).is_err());
        assert!(update_one(&p, "atraso", json!(-1)).is_err());
        assert!(update_one(&p, "atalho_pausar", json!("Ctrl+C")).is_err());
        assert!(update_one(&p, "atalho_pausar", json!("F9")).is_err());

        assert!(update_one(&p, "atalho_pausar", json!("ctrl+shift+g")).unwrap());
        let loaded = load_config(&p);
        assert_eq!(loaded["atalho_pausar"], json!("Ctrl+Shift+G"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
