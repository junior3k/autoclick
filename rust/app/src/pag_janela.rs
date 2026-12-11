//! "Escolher janela" (Configurações): lista as janelas abertas para a pessoa apontar o programa ou jogo.

use autoclick_core::alvo::texto_do_programa;
use autoclick_win::sistema as sis;
use serde_json::{json, Value};

/// Janelas abertas agora: `[{titulo, programa, ativa, valor_programa}]`, a ativa primeiro.
#[tauri::command]
pub fn janelas_listar() -> Vec<Value> {
    sis::listar_janelas()
        .into_iter()
        .map(|j| json!({"titulo": j.titulo, "programa": j.programa, "ativa": j.ativa, "valor_programa": texto_do_programa(&j.programa)}))
        .collect()
}
