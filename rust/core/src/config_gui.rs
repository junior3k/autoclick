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
    /// Nome de tecla ("F8", "A", "Espaço"…): texto não vazio. Quem sabe se a tecla existe é o `win`.
    Tecla,
}

/// Os atalhos globais: (nome, chave no arquivo, padrão, como aparece nas mensagens).
pub const ATALHOS: [(&str, &str, &str, &str); 5] = [
    ("pausar", "atalho_pausar", "F8", "Pausar"),
    ("parar", "atalho_parar", "F9", "Parar"),
    ("gravar", "atalho_gravar", "F10", "Gravar"),
    ("reproduzir", "atalho_reproduzir", "F11", "Reproduzir"),
    ("passo", "atalho_passo", "F6", "Próximo passo"),
];

/// Tecla de atalho em uso (`pausar`, `parar`, `gravar`, `reproduzir` ou `passo`); padrão F8, F9, F10, F11 e F6.
pub fn atalho<'a>(cfg: &'a Map<String, Value>, qual: &str) -> &'a str {
    let (_, chave, padrao, _) = ATALHOS.iter().find(|a| a.0 == qual).copied().unwrap_or(ATALHOS[0]);
    texto(cfg, chave, padrao)
}

fn tipo_de(chave: &str) -> Option<Tipo> {
    Some(match chave {
        "tema" => Tipo::Opcoes(&["escuro", "claro"]),
        "coordenadas" => Tipo::Opcoes(&["topo", "rodape", "oculto"]),
        "atalho_pausar" | "atalho_parar" | "atalho_gravar" | "atalho_reproduzir" | "atalho_passo" => Tipo::Tecla,
        "janela" => Tipo::Texto(200),
        "teclas_opostas" => Tipo::Texto(200),
        // Jogo em uso ("" = Roblox geral; o mesmo campo do Python).
        "jogo" => Tipo::Texto(80),
        "som_volta" | "som_gravacao" | "som_reproducao" | "som_contagem" => Tipo::Bool,
        "som_tipo" => Tipo::Opcoes(&["sino", "gota", "marimba", "discreto", "arquivo"]),
        "som_volume" => Tipo::Real(0.0, 100.0),
        "som_arquivo" => Tipo::Texto(500),
        "detectar_jogo" | "checar_janela" | "teclado" | "gravar_roda" | "passo_esconder" | "voltar_esconder" | "atualizar_ao_abrir" | "icone_bandeja" | "notificar_windows" => Tipo::Bool,
        "atraso" | "passo_contagem" => Tipo::Inteiro(0, 60),
        "velocidade" => Tipo::Real(0.1, 5.0),
        "pausa_loop" => Tipo::Real(0.0, 3600.0),
        // Página Automático.
        "modo_auto" => Tipo::Opcoes(&["imagem", "texto", "auto"]),
        "confianca" => Tipo::Real(0.3, 1.0),
        "intervalo" => Tipo::Real(0.1, 60.0),
        "cooldown" => Tipo::Real(0.0, 3600.0),
        "variacao" => Tipo::Real(0.0, 0.9),
        "escala" => Tipo::Texto(30),
        "palavras" => Tipo::Texto(500),
        "max_cliques" => Tipo::Inteiro(0, 1_000_000),
        "duracao_auto" => Tipo::Real(0.0, 604_800.0),
        "janela_max" => Tipo::Real(0.0, 86_400.0),
        "inatividade" => Tipo::Real(0.0, 604_800.0),
        "tela_parada" => Tipo::Real(0.0, 86_400.0),
        "ao_travar" => Tipo::Opcoes(&["avisar", "parar"]),
        "log" | "relatorio" | "webhook" => Tipo::Texto(500),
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
        Some(Tipo::Tecla) => valor.as_str().is_some_and(|t| t.chars().count() <= 40 && crate::atalho::ler(t).is_some()),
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
    let valor = match (ATALHOS.iter().any(|a| a.1 == chave), valor.as_str()) {
        (true, Some(t)) => {
            if let Some(m) = crate::atalho::problema(t) {
                return Err(m);
            }
            Value::String(crate::atalho::canonico(t).unwrap_or_default())
        }
        _ => valor,
    };
    for (qual, minha, _, _) in ATALHOS {
        if chave != minha {
            continue;
        }
        if let Some((_, _, _, nome)) = ATALHOS.iter().find(|(q, _, _, _)| *q != qual && crate::atalho::canonico(atalho(&cfg, q)) == valor.as_str().and_then(crate::atalho::canonico)) {
            return Err(format!("Essa combinação já é o atalho de {nome}. Escolha outra."));
        }
    }
    cfg.insert(chave.to_string(), valor);
    gravar_json(arquivo, &Value::Object(cfg.clone())).map_err(|e| format!("Não consegui salvar as configurações: {e}"))?;
    Ok(cfg)
}
