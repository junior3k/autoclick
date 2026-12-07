//! Editor de gravação (janela da página Gravar): carregar os eventos de um script, aplicar uma operação da barra
//! (a lista inteira vai e volta: o desfazer/refazer fica na tela) e salvar com cópia de segurança.

use crate::comandos::{ajustes, avisar, emitir_estado, sistema, Estado};
use autoclick_core::reproducao::{ponto_do_evento, reproduzir_trecho, Opcoes};
use autoclick_core::rotina::Resultado;
use autoclick_core::{botoes, config_gui, edicao, py, rotina};
use autoclick_win::controle::Fase;
use autoclick_win::{sistema as sis, teclas};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

/// Teclas que o passo a passo apertou e ainda não soltou (o "↑" vem num passo seguinte).
static PRESAS: Mutex<BTreeSet<i64>> = Mutex::new(BTreeSet::new());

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

/// Para editar/inserir tecla: completa o par (código, nome). Vem só o código (botão "Capturar") ou só o nome digitado.
fn resolver_tecla(op: &str, mut p: Value) -> Result<Value, String> {
    if op != "editar" && op != "inserir" {
        return Ok(p);
    }
    let Some(o) = p.as_object_mut() else { return Ok(p) };
    let nome = o.get("tecla").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).map(String::from);
    let vk = o.get("vk").and_then(py::como_f64).map(|v| v as i64);
    match (vk, nome) {
        (Some(vk), _) => {
            o.insert("tecla".into(), json!(teclas::nome_tecla(vk)));
        }
        (None, Some(n)) => {
            let vk = teclas::vk_de_nome_gravado(&n).ok_or_else(|| format!("Não conheço a tecla “{n}”. Use o botão Capturar ou um nome como A, 5, F3, Espaço, Shift."))?;
            o.insert("vk".into(), json!(vk));
            o.insert("tecla".into(), json!(teclas::nome_tecla(vk)));
        }
        (None, None) => {}
    }
    Ok(p)
}

/// Nome da tecla para o código que o botão "Capturar" leu (o mesmo nome usado nas gravações).
#[tauri::command]
pub fn edit_nome_da_tecla(vk: i64) -> String {
    teclas::nome_tecla(vk)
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
    v["janela"] = dados.get("janela").cloned().unwrap_or(Value::Null);
    v["contagem"] = json!(config_gui::numero(&config_gui::ler(&e.config_json()), "passo_contagem", 3.0) as i64);
    let cfg = config_gui::ler(&e.config_json());
    v["esconder_passo"] = json!(config_gui::booleano(&cfg, "passo_esconder", true));
    v["esconder_voltar"] = json!(config_gui::booleano(&cfg, "voltar_esconder", true));
    v["botoes"] = json!(botoes::listar_pngs(&e.pasta_do_jogo().join("botoes")));
    Ok(v)
}

/// `op`: ver | apagar | duplicar | espera | ajustar | marcador | cortar_antes | cortar_depois.
#[tauri::command]
pub fn edit_operar(op: String, eventos: Value, indices: Vec<usize>, params: Value) -> Result<Value, String> {
    let params = resolver_tecla(&op, params)?;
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

fn soltar_presas() {
    let vks: Vec<i64> = PRESAS.lock().map(|mut p| std::mem::take(&mut *p).into_iter().collect()).unwrap_or_default();
    for vk in vks {
        sis::tecla(vk, false);
    }
}

/// Solta as teclas que o passo a passo deixou apertadas (ao parar, fechar o editor ou sair do passo a passo).
#[tauri::command]
pub fn edit_passo_soltar() {
    soltar_presas();
}

/// Um trecho a executar de verdade no jogo (o do "Próximo" ou o inverso do "Voltar").
struct Pedido {
    dados: serde_json::Map<String, Value>,
    lista: Vec<Value>,
    de: usize,
    ate: usize,
    contagem: i64,
    esconder: bool,
    /// campos extras do evento `editor_passo_fim` (de/ate da lista da tela, voltar, aviso…)
    extra: Value,
}

fn correr(app: &AppHandle, e: &Estado, p: Pedido) -> Result<(), String> {
    let Pedido { dados, lista, de, ate, contagem, esconder, extra } = p;
    let crate::comandos::Ajustes { cfg, .. } = ajustes(e);
    let ctl = e.ctl.clone();
    if !ctl.comecar(Fase::Reproduzindo) {
        return Err("Já há uma gravação ou reprodução em andamento.".into());
    }
    emitir_estado(app, &ctl);
    let app2 = app.clone();
    std::thread::spawn(move || {
        let janela = app2.get_webview_window("main");
        if esconder {
            if let Some(j) = &janela {
                let _ = j.hide();
            }
        }
        let op = Opcoes {
            velocidade: cfg.velocidade,
            atraso: contagem.clamp(0, 60) as f64,
            loop_: None,
            pausa_loop: 0.0,
            janela: cfg.janela.clone(),
            checar_janela: cfg.checar_janela,
            espera_janela: cfg.espera_janela,
            teclas: true,
            pasta: cfg.pasta.clone(),
            auto_detect: false,
            som: false,
            nome_parar: cfg.nome_parar.clone(),
            manter_teclas: true,
        };
        let titulo = cfg.janela.clone().or_else(|| dados.get("janela").and_then(|j| j.get("titulo")).and_then(Value::as_str).map(String::from));
        let mut s = sistema(&app2, &ctl, cfg);
        let r = reproduzir_trecho(&dados, de, ate, &op, &mut s);
        let (ok, motivo) = match &r {
            Ok(Resultado::Ok) => (true, String::new()),
            Ok(Resultado::Interrompida) => (false, "interrompido".to_string()),
            Ok(_) => (false, "falhou".to_string()),
            Err(x) => (false, x.clone()),
        };
        // teclas: o que ficou apertado depende do que de fato rodou
        if ok {
            if let Ok(mut p) = PRESAS.lock() {
                for ev in &lista[de..=ate] {
                    if ev.get("tipo").and_then(Value::as_str) == Some("tecla") {
                        let vk = ev.get("vk").and_then(py::como_f64).unwrap_or(0.0) as i64;
                        if ev.get("estado").and_then(Value::as_str) == Some("baixo") {
                            p.insert(vk);
                        } else {
                            p.remove(&vk);
                        }
                    }
                }
            }
        } else {
            soltar_presas();
        }
        // esperado x real do primeiro evento de mouse do trecho
        let rect = titulo.as_deref().and_then(sis::rect_da_janela);
        let esperado = lista[de..=ate].iter().find(|ev| matches!(ev.get("tipo").and_then(Value::as_str), Some("clique" | "arrasto" | "roda"))).map(|ev| {
            let (x, y) = ponto_do_evento(ev, "", rect);
            json!([x, y])
        });
        let (cx, cy) = sis::posicao();
        let ativa = titulo.as_deref().is_none_or(sis::janela_ativa);
        if esconder {
            if let Some(j) = &janela {
                let _ = j.show();
                let _ = j.set_focus();
            }
        }
        ctl.terminar();
        emitir_estado(&app2, &ctl);
        let mut fim = json!({"ok": ok, "motivo": motivo, "de": de, "ate": ate, "esperado": esperado, "cursor": [cx, cy], "janela_ativa": ativa});
        if let (Some(f), Some(x)) = (fim.as_object_mut(), extra.as_object()) {
            for (k, v) in x {
                f.insert(k.clone(), v.clone());
            }
        }
        let _ = app2.emit("editor_passo_fim", fim);
        if !ok && !motivo.is_empty() {
            avisar(&app2, &format!("⚠ Passo a passo: {motivo}"));
        }
    });
    Ok(())
}

/// Executa os eventos `de..=ate` da lista que está na tela (ainda não salva), de verdade, no jogo.
/// `contagem` = segundos de espera antes; `esconder` = a janela do Autoclick some durante e volta no fim.
/// Termina emitindo `editor_passo_fim` com o que era esperado e o que aconteceu.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn edit_passo(app: AppHandle, e: State<Estado>, nome: String, eventos: Value, de: usize, ate: usize, contagem: i64, esconder: bool) -> Result<(), String> {
    let arq = caminho_do(&e, &nome)?;
    let (mut dados, _) = edicao::carregar(&arq)?;
    let lista = eventos_de(&eventos);
    if lista.is_empty() || de >= lista.len() || ate < de {
        return Err("Selecione o evento a executar.".into());
    }
    let ate = ate.min(lista.len() - 1);
    dados.insert("eventos".into(), Value::Array(lista.clone()));
    correr(&app, &e, Pedido { dados, lista, de, ate, contagem, esconder, extra: json!({}) })
}

/// "Voltar": desfaz no jogo o evento `indice` (tecla oposta pelo mesmo tempo, roda ao contrário).
/// Cliques e “apertar” não têm desfazer: só devolve o aviso.
#[tauri::command]
pub fn edit_voltar(app: AppHandle, e: State<Estado>, nome: String, eventos: Value, indice: usize, contagem: i64, esconder: bool) -> Result<(), String> {
    let arq = caminho_do(&e, &nome)?;
    let (mut dados, _) = edicao::carregar(&arq)?;
    let todos = eventos_de(&eventos);
    let crate::comandos::Ajustes { cfg, .. } = ajustes(&e);
    let pares: Vec<(i64, String, i64, String)> = edicao::parse_opostas(config_gui::texto(&config_gui::ler(&e.config_json()), "teclas_opostas", edicao::OPOSTAS_PADRAO))
        .into_iter()
        .filter_map(|(a, b)| Some((teclas::vk_de_nome_gravado(&a)?, a, teclas::vk_de_nome_gravado(&b)?, b)))
        .collect();
    let oposta = |vk: i64| -> Option<(i64, String)> {
        pares.iter().find_map(|(va, na, vb, nb)| if vk == *va { Some((*vb, nb.clone())) } else if vk == *vb { Some((*va, na.clone())) } else { None })
    };
    let (lista, aviso) = edicao::inverso(&todos, indice, &oposta)?;
    let extra = json!({"voltar": true, "de": indice, "ate": indice, "aviso": aviso});
    if lista.is_empty() {
        let (cx, cy) = sis::posicao();
        let titulo = cfg.janela.clone().or_else(|| dados.get("janela").and_then(|j| j.get("titulo")).and_then(Value::as_str).map(String::from));
        let mut fim = json!({"ok": true, "motivo": "", "esperado": null, "cursor": [cx, cy], "janela_ativa": titulo.as_deref().is_none_or(sis::janela_ativa), "sem_acao": true});
        if let (Some(f), Some(x)) = (fim.as_object_mut(), extra.as_object()) {
            f.extend(x.clone());
        }
        let _ = app.emit("editor_passo_fim", fim);
        return Ok(());
    }
    dados.insert("eventos".into(), Value::Array(lista.clone()));
    let ate = lista.len() - 1;
    correr(&app, &e, Pedido { dados, lista, de: 0, ate, contagem, esconder, extra })
}
