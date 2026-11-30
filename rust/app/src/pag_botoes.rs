//! Página Botões: lista de botões (imagens PNG + regras do `botoes.json` do jogo escolhido) e editor das regras.

use crate::comandos::{avisar, Estado};
use autoclick_core::botoes::{self, Campos};
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use tauri::{AppHandle, State};

fn caminhos(e: &Estado) -> (PathBuf, PathBuf) {
    let p = e.pasta_do_jogo();
    (p.join("botoes.json"), p.join("botoes"))
}

/// Estado da página para a interface: itens, etapas, e se há o que desfazer/refazer.
fn visao(e: &Estado) -> Value {
    let (cfg, pasta) = caminhos(e);
    let nome_jogo = e.pasta_do_jogo().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dados = match botoes::ler(&cfg) {
        Ok(d) => d,
        Err(x) => return json!({"erro": x, "jogo": nome_jogo, "itens": [], "etapas": [], "pasta": pasta.display().to_string(), "arquivo": cfg.display().to_string(), "desfazer": false, "refazer": false}),
    };
    let pngs = botoes::listar_pngs(&pasta);
    let mut itens: Vec<Value> = Vec::new();
    for (nome, r) in botoes::regras_de(&dados) {
        itens.push(json!({"nome": nome, "regra": true, "acao": r.get("acao").and_then(Value::as_str).unwrap_or("clicar"), "resumo": botoes::resumo(r), "imagem": pngs.contains(nome)}));
    }
    for p in &pngs {
        if !dados.contains_key(p) {
            itens.push(json!({"nome": p, "regra": false, "acao": "", "resumo": "sem regra: é clicado sempre que aparece", "imagem": true}));
        }
    }
    let etapas: Vec<Value> = botoes::fluxo_de(&dados).iter().map(|x| json!(botoes::etapa_para_campos(x))).collect();
    let h = e.botoes_hist.lock().ok();
    json!({"jogo": nome_jogo, "itens": itens, "etapas": etapas, "pasta": pasta.display().to_string(), "arquivo": cfg.display().to_string(),
           "janela": dados.get("_janela").and_then(Value::as_str).unwrap_or(""),
           "desfazer": h.as_ref().is_some_and(|h| h.pode_desfazer()), "refazer": h.as_ref().is_some_and(|h| h.pode_refazer())})
}

#[tauri::command]
pub fn botoes_listar(e: State<Estado>) -> Value {
    visao(&e)
}

/// Dados do botão escolhido: campos do formulário, imagem (tamanho e miniatura).
#[tauri::command]
pub fn botoes_obter(e: State<Estado>, nome: String) -> Result<Value, String> {
    let (cfg, pasta) = caminhos(&e);
    let dados = botoes::ler(&cfg)?;
    let regra = dados.get(&nome).and_then(Value::as_object);
    let campos = botoes::regra_para_campos(regra.unwrap_or(&Map::new()));
    let imagem = botoes::caminho_png(&pasta, &nome).and_then(|p| {
        let bytes = std::fs::read(&p).ok()?;
        let nome_arq = p.file_name()?.to_string_lossy().into_owned();
        let tam = botoes::tamanho_png(&bytes);
        // Miniatura: o próprio arquivo (até 400 KB), como data URL.
        let miniatura = (bytes.len() <= 400 * 1024).then(|| {
            let tipo = if tam.is_some() { "image/png" } else { "image/jpeg" };
            format!("data:{tipo};base64,{}", botoes::base64(&bytes))
        });
        Some(json!({"arquivo": nome_arq, "largura": tam.map(|t| t.0), "altura": tam.map(|t| t.1), "miniatura": miniatura}))
    });
    let outros: Vec<String> = botoes::listar_pngs(&pasta).into_iter().chain(botoes::regras_de(&dados).into_iter().map(|(k, _)| k.clone())).collect::<std::collections::BTreeSet<_>>().into_iter().filter(|n| *n != nome).collect();
    Ok(json!({"nome": nome, "campos": campos, "tem_regra": regra.is_some(), "imagem": imagem, "outros": outros,
              "etapas": botoes::fluxo_de(&dados).iter().filter_map(|x| x.get("etapa").and_then(Value::as_str).map(String::from)).collect::<Vec<_>>()}))
}

fn campos_de(v: Value) -> Result<Campos, String> {
    let Value::Object(m) = v else { return Err("campos inválidos".into()) };
    Ok(m.into_iter().map(|(k, x)| (k, x.as_str().map(String::from).unwrap_or_else(|| x.to_string()))).collect())
}

fn erros_em_texto(erros: &[String]) -> String {
    erros.iter().map(|x| format!("• {x}")).collect::<Vec<_>>().join("\n")
}

#[tauri::command]
pub fn botoes_salvar(app: AppHandle, e: State<Estado>, nome: String, campos: Value) -> Result<Value, String> {
    let campos = campos_de(campos)?;
    let (cfg, _) = caminhos(&e);
    let mut dados = botoes::ler(&cfg)?;
    let original = dados.get(&nome).and_then(Value::as_object).cloned().unwrap_or_default();
    let (regra, erros) = botoes::campos_para_regra(&original, &campos);
    if !erros.is_empty() {
        return Err(erros_em_texto(&erros));
    }
    dados.insert(nome.clone(), Value::Object(regra));
    if let Ok(mut h) = e.botoes_hist.lock() {
        h.guardar(&cfg);
    }
    botoes::gravar(&cfg, &dados).map_err(|x| format!("Não consegui salvar o botoes.json: {x}"))?;
    avisar(&app, &format!("✔ Regra “{nome}” salva."));
    Ok(visao(&e))
}

#[tauri::command]
pub fn botoes_remover(app: AppHandle, e: State<Estado>, nome: String) -> Result<Value, String> {
    let (cfg, _) = caminhos(&e);
    let mut dados = botoes::ler(&cfg)?;
    if dados.shift_remove(&nome).is_none() {
        return Ok(visao(&e));
    }
    if let Ok(mut h) = e.botoes_hist.lock() {
        h.guardar(&cfg);
    }
    botoes::gravar(&cfg, &dados).map_err(|x| format!("Não consegui salvar o botoes.json: {x}"))?;
    avisar(&app, &format!("Regra “{nome}” removida (a imagem continua na pasta)."));
    Ok(visao(&e))
}

#[tauri::command]
pub fn botoes_desfazer(e: State<Estado>, refazer: bool) -> Result<Value, String> {
    let (cfg, _) = caminhos(&e);
    let mut h = e.botoes_hist.lock().map_err(|_| "erro interno")?;
    let r = if refazer { h.refazer(&cfg) } else { h.desfazer(&cfg) };
    drop(h);
    r.map_err(|x| format!("Não consegui restaurar o botoes.json: {x}"))?;
    Ok(visao(&e))
}

/// Confere o `botoes.json` e a pasta de imagens.
#[tauri::command]
pub fn botoes_validar(e: State<Estado>) -> Value {
    let (cfg, pasta) = caminhos(&e);
    Value::Array(botoes::problemas(&cfg, &pasta).into_iter().map(|(n, m)| json!({"nivel": n, "msg": m})).collect())
}

/// Salva a lista de etapas do jogo (`_fluxo`); cada etapa vem como campos de texto.
#[tauri::command]
pub fn botoes_fluxo_salvar(app: AppHandle, e: State<Estado>, etapas: Vec<Value>) -> Result<Value, String> {
    let (cfg, _) = caminhos(&e);
    let mut dados = botoes::ler(&cfg)?;
    let mut lista: Vec<Value> = Vec::new();
    for x in etapas {
        let (et, erros) = botoes::campos_para_etapa(&campos_de(x)?);
        if !erros.is_empty() {
            return Err(erros_em_texto(&erros));
        }
        lista.push(Value::Object(et));
    }
    if lista.is_empty() {
        dados.shift_remove("_fluxo");
    } else {
        dados.insert("_fluxo".into(), Value::Array(lista));
    }
    if let Ok(mut h) = e.botoes_hist.lock() {
        h.guardar(&cfg);
    }
    botoes::gravar(&cfg, &dados).map_err(|x| format!("Não consegui salvar o botoes.json: {x}"))?;
    avisar(&app, "✔ Etapas do jogo salvas.");
    Ok(visao(&e))
}

/// Abre a pasta das imagens no Explorer (criando-a se não existir).
#[tauri::command]
pub fn botoes_abrir_pasta(e: State<Estado>) -> Result<(), String> {
    let (_, pasta) = caminhos(&e);
    std::fs::create_dir_all(&pasta).map_err(|x| format!("Não consegui criar a pasta: {x}"))?;
    std::process::Command::new("explorer").arg(&pasta).spawn().map_err(|x| format!("Não consegui abrir a pasta: {x}"))?;
    Ok(())
}
