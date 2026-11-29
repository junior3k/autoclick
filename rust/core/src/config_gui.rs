//! Leitura e escrita do `autoclick_gui.json` sem perder campos que esta versão não conhece
//! (o Python e o Rust usam o mesmo arquivo durante a migração).

use crate::py::{gravar_json, ler_json};
use serde_json::{Map, Value};
use std::path::Path;

/// Valores aceitos para cada chave que a interface em Rust edita.
fn valido(chave: &str, valor: &Value) -> bool {
    let Some(v) = valor.as_str() else { return false };
    match chave {
        "tema" => matches!(v, "escuro" | "claro"),
        "coordenadas" => matches!(v, "topo" | "rodape" | "oculto"),
        _ => false,
    }
}

/// Todo o conteúdo do arquivo (vazio se não existe ou está ilegível).
pub fn ler(arquivo: &Path) -> Map<String, Value> {
    match ler_json(arquivo) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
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
