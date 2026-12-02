//! Editor de gravação (janela da página Gravar): carregar os eventos de um script, aplicar uma operação da barra
//! (a lista inteira vai e volta: o desfazer/refazer fica na tela) e salvar com cópia de segurança.

use crate::comandos::Estado;
use autoclick_core::{botoes, edicao, rotina};
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::State;

fn caminho_do(e: &Estado, nome: &str) -> Result<PathBuf, String> {
    rotina::listar_scripts(&e.rotina_json())
        .into_iter()
        .find(|(n, _)| n == nome)
        .map(|(_, p)| p)
        .ok_or_else(|| format!("não achei o script “{nome}”."))
}

fn eventos_de(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

#[tauri::command]
pub fn edit_carregar(e: State<Estado>, nome: String) -> Result<Value, String> {
    let arq = caminho_do(&e, &nome)?;
    let (dados, eventos) = edicao::carregar(&arq)?;
    let cauda = dados.get("cauda").and_then(autoclick_core::py::como_f64).unwrap_or(0.0);
    let mut v = edicao::vista(&eventos);
    v["nome"] = json!(nome);
    v["caminho"] = json!(arq.display().to_string());
    v["cauda"] = json!(cauda);
    v["botoes"] = json!(botoes::listar_pngs(&e.pasta_do_jogo().join("botoes")));
    Ok(v)
}

/// `op`: ver | apagar | duplicar | espera | ajustar | marcador | cortar_antes | cortar_depois.
#[tauri::command]
pub fn edit_operar(op: String, eventos: Value, indices: Vec<usize>, params: Value) -> Result<Value, String> {
    let r = edicao::operar(&op, &eventos_de(&eventos), &indices, &params)?;
    let mut v = edicao::vista(&r.eventos);
    v["selecao"] = json!(r.selecao);
    v["aviso"] = json!(r.aviso);
    Ok(v)
}

#[tauri::command]
pub fn edit_salvar(e: State<Estado>, nome: String, eventos: Value, cauda: f64) -> Result<Value, String> {
    let arq = caminho_do(&e, &nome)?;
    let bak = edicao::salvar(&arq, &eventos_de(&eventos), Some(cauda))?;
    Ok(json!({"caminho": arq.display().to_string(), "bak": bak}))
}
