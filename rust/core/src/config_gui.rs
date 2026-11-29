//! Leitura e escrita do `autoclick_gui.json` sem perder campos que esta versão não conhece
//! (o Python e o Rust usam o mesmo arquivo durante a migração).

use crate::py::{gravar_json, ler_json};
use serde_json::{Map, Value};
use std::path::Path;

/// Tipo e limites de cada chave que a interface em Rust edita (os mesmos do Python, em `dados.py`).
enum Tipo {
    Opcoes(&'static [&'static str]),
    Bool,
    Inteiro(i64, i64),
    Real(f64, f64),
    Texto(usize),
}

fn tipo_de(chave: &str) -> Option<Tipo> {
    Some(match chave {
        "tema" => Tipo::Opcoes(&["escuro", "claro"]),
        "coordenadas" => Tipo::Opcoes(&["topo", "rodape", "oculto"]),
        "janela" => Tipo::Texto(200),
        "checar_janela" | "teclado" => Tipo::Bool,
        "atraso" => Tipo::Inteiro(0, 60),
        "velocidade" => Tipo::Real(0.1, 5.0),
        "pausa_loop" => Tipo::Real(0.0, 3600.0),
        _ => return None,
    })
}

fn valido(chave: &str, valor: &Value) -> bool {
    match tipo_de(chave) {
        Some(Tipo::Opcoes(ops)) => valor.as_str().is_some_and(|v| ops.contains(&v)),
        Some(Tipo::Bool) => valor.is_boolean(),
        Some(Tipo::Inteiro(a, b)) => valor.as_i64().is_some_and(|n| (a..=b).contains(&n)),
        Some(Tipo::Real(a, b)) => valor.as_f64().is_some_and(|n| n.is_finite() && n >= a && n <= b),
        Some(Tipo::Texto(max)) => valor.as_str().is_some_and(|t| t.chars().count() <= max),
        None => false,
    }
}

/// Todo o conteúdo do arquivo (vazio se não existe ou está ilegível).
pub fn ler(arquivo: &Path) -> Map<String, Value> {
    match ler_json(arquivo) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// Valor lógico da chave, ou o padrão.
pub fn booleano(cfg: &Map<String, Value>, chave: &str, padrao: bool) -> bool {
    cfg.get(chave).filter(|v| valido(chave, v)).and_then(Value::as_bool).unwrap_or(padrao)
}

/// Número da chave (inteiro ou real), ou o padrão.
pub fn numero(cfg: &Map<String, Value>, chave: &str, padrao: f64) -> f64 {
    cfg.get(chave).filter(|v| valido(chave, v)).and_then(Value::as_f64).unwrap_or(padrao)
}

/// Texto livre da chave (vazio se faltar).
pub fn livre<'a>(cfg: &'a Map<String, Value>, chave: &str) -> &'a str {
    cfg.get(chave).filter(|v| valido(chave, v)).and_then(Value::as_str).unwrap_or("")
}

/// Valor da chave, ou o padrão se faltar ou for inválido.
pub fn texto<'a>(cfg: &'a Map<String, Value>, chave: &str, padrao: &'a str) -> &'a str {
    cfg.get(chave).filter(|v| valido(chave, v)).and_then(Value::as_str).unwrap_or(padrao)
}

/// Define uma chave (só as conhecidas, com valor válido) e grava o arquivo inteiro.
pub fn definir(arquivo: &Path, chave: &str, valor: Value) -> Result<Map<String, Value>, String> {
    if !valido(chave, &valor) {
        return Err(format!("Configuração inválida: {chave} = {valor}"));
    }
    let mut cfg = ler(arquivo);
    cfg.insert(chave.to_string(), valor);
    gravar_json(arquivo, &Value::Object(cfg.clone())).map_err(|e| format!("Não consegui salvar as configurações: {e}"))?;
    Ok(cfg)
}
