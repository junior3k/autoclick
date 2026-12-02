//! Página Automático: o programa olha a janela do jogo e clica sozinho nos botões (por imagem ou por texto).
//! A lógica do laço está em `autoclick_core::varredura`; aqui só se lê a configuração e se fala com a tela.

use crate::comandos::{avisar, em_segundo_plano, Estado};
use crate::pag_visao::{caixa, encolher};
use autoclick_core::condicoes::{carregar_fluxo, Fluxo};
use autoclick_core::robustez::{pedido_webhook, Relatorio};
use autoclick_core::regras::{carregar_regras, Hit, Regras, Registro};
use autoclick_core::varredura::{detectar_uma, ponto_de_clique, Cenario, Opcoes, Status, Varredura};
use autoclick_core::visao::ConfigEscala;
use autoclick_core::{botoes, config_gui, jogos, png};
use autoclick_win::auto::{CenarioWin, Deteccao, Modo};
use autoclick_win::controle::{Controle, Fase};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// Tudo o que a varredura precisa, lido das configurações e dos arquivos do jogo.
struct Preparo {
    modo_nome: &'static str,
    opcoes: Opcoes,
    regras: Regras,
    fluxo: Option<Fluxo>,
    det: Deteccao,
    log: Option<PathBuf>,
    avisos: Vec<String>,
    relatorio: Option<PathBuf>,
    /// Balão do Windows e webhook (vazio = sem webhook).
    notificar: bool,
    webhook: String,
}

/// "ok aceitar" (separa por espaço) ou "Novo jogo, Continuar" (separa por vírgula, ponto e vírgula ou linha).
fn dividir_palavras(t: &str) -> Vec<String> {
    let por_virgula = t.contains([',', ';', '\n']);
    let partes: Vec<&str> = if por_virgula { t.split([',', ';', '\n']).collect() } else { t.split_whitespace().collect() };
    partes.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

fn escala_de(t: &str) -> Result<ConfigEscala, String> {
    let t = t.trim().to_lowercase();
    let mut c = ConfigEscala::default();
    if t.is_empty() || t == "auto" {
        return Ok(c);
    }
    match t.replace(',', ".").parse::<f64>() {
        Ok(v) if v > 0.0 && v <= 4.0 => {
            c.fixa = Some(v);
            Ok(c)
        }
        _ => Err("A escala deve ser “auto” ou um número maior que zero (ex.: 1 ou 0.6).".into()),
    }
}

/// Imagens dos botões das pastas indicadas (a primeira vence se o nome se repete) e as que não deu para ler.
pub(crate) fn modelos(pastas: &[PathBuf]) -> (Vec<(String, png::Img)>, Vec<String>) {
    let (mut v, mut ignorados): (Vec<(String, png::Img)>, Vec<String>) = (Vec::new(), Vec::new());
    for pasta in pastas {
        for n in botoes::listar_pngs(pasta) {
            if v.iter().any(|(m, _)| *m == n) {
                continue;
            }
            let Some(p) = botoes::caminho_png(pasta, &n) else { continue };
            match std::fs::read(&p).map_err(|x| x.to_string()).and_then(|b| png::ler(&b)) {
                Ok(i) => v.push((n, i)),
                Err(x) => ignorados.push(format!("{n}: {x}")),
            }
        }
    }
    (v, ignorados)
}

fn preparar(e: &Estado) -> Result<Preparo, String> {
    let c = config_gui::ler(&e.config_json());
    let (modo, modo_nome) = match config_gui::texto(&c, "modo_auto", "imagem") {
        "texto" => (Modo::Texto, "texto"),
        "auto" => (Modo::Auto, "auto"),
        _ => (Modo::Imagem, "imagem"),
    };
    let pasta = e.pasta_do_jogo();
    let geral = jogos::pasta_do(jogos::GERAL, &e.raiz());
    let arq = pasta.join("botoes.json");
    let regras = carregar_regras(&arq, Some(&geral.join("botoes.json")))?;
    let fluxo = carregar_fluxo(&arq, 0.0)?;
    let palavras = dividir_palavras(config_gui::texto(&c, "palavras", "ok aceitar continuar proximo"));
    let mut avisos = Vec::new();
    let mut lista = Vec::new();
    if modo == Modo::Imagem {
        let (m, ign) = modelos(&[pasta.join("botoes"), geral.join("botoes")]);
        if m.is_empty() {
            return Err("Não há imagens de botões para procurar. Use a página Botões (“Abrir pasta das imagens”) e coloque os PNG dos botões.".into());
        }
        if !ign.is_empty() {
            avisos.push(format!("Imagens que não consegui ler (salve como PNG): {}", ign.join("; ")));
        }
        lista = m;
    } else if palavras.is_empty() {
        return Err("Digite ao menos um texto a procurar (ex.: ok, continuar).".into());
    }
    let janela = config_gui::livre(&c, "janela").trim().to_string();
    let log = Some(config_gui::livre(&c, "log").trim().to_string()).filter(|t| !t.is_empty()).map(PathBuf::from);
    let relatorio = Some(config_gui::livre(&c, "relatorio").trim().to_string()).filter(|t| !t.is_empty()).map(|t| e.base.join(t));
    let notificar = config_gui::booleano(&c, "notificar_windows", true);
    let webhook = config_gui::livre(&c, "webhook").trim().to_string();
    if !webhook.is_empty() {
        pedido_webhook(&webhook, "teste", "teste").map_err(|x| format!("Webhook: {x}."))?;
    }
    let opcoes = Opcoes {
        titulo_janela: (!janela.is_empty()).then_some(janela),
        intervalo: config_gui::numero(&c, "intervalo", 1.5),
        cooldown: config_gui::numero(&c, "cooldown", 10.0),
        max_cliques: config_gui::numero(&c, "max_cliques", 0.0) as i64,
        duracao: config_gui::numero(&c, "duracao_auto", 0.0),
        variacao: config_gui::numero(&c, "variacao", 0.0),
        janela_max: config_gui::numero(&c, "janela_max", 120.0),
        inatividade: config_gui::numero(&c, "inatividade", 0.0),
        ao_travar: config_gui::texto(&c, "ao_travar", "avisar").to_string(),
        tela_parada: config_gui::numero(&c, "tela_parada", 0.0),
        imagem: modo == Modo::Imagem,
        ..Opcoes::default()
    };
    let det = Deteccao { modo, confianca: config_gui::numero(&c, "confianca", 0.8).clamp(0.3, 1.0), escala: escala_de(config_gui::texto(&c, "escala", "auto"))?, modelos: lista, palavras };
    Ok(Preparo { modo_nome, opcoes, regras, fluxo, det, log, avisos, relatorio, notificar, webhook })
}

fn emitir(app: &AppHandle, v: Value) {
    let _ = app.emit("motor", v);
}

/// Foto reduzida com os botões achados marcados em verde (para mostrar na tela).
fn vista(img: &png::Img, hits: &[Hit], largura: usize) -> png::Img {
    let mut v = encolher(img, largura);
    let f = v.w as f64 / img.w.max(1) as f64;
    for h in hits {
        caixa(&mut v, (h.x as f64 * f) as i64, (h.y as f64 * f) as i64, ((h.w as f64 * f) as i64).max(4), ((h.h as f64 * f) as i64).max(4), [0, 220, 0]);
    }
    v
}

fn data_url(img: &png::Img) -> String {
    format!("data:image/png;base64,{}", botoes::base64(&png::escrever(img)))
}

/// Balão do Windows e webhook, cada um em sua própria thread (a rede lenta não trava a varredura).
/// Falhas viram uma linha no registro; a URL do webhook nunca aparece.
fn enviar_aviso(app: &AppHandle, notificar: bool, webhook: &str, titulo: &str, texto: &str) {
    if notificar {
        let a = app.clone();
        let (t, x) = (titulo.to_string(), texto.to_string());
        std::thread::spawn(move || {
            if let Err(e) = autoclick_win::aviso::notificar(&t, &x) {
                avisar(&a, &format!("⚠ {e}"));
            }
        });
    }
    if !webhook.is_empty() {
        let (a, w, t, x) = (app.clone(), webhook.to_string(), titulo.to_string(), texto.to_string());
        std::thread::spawn(move || {
            if let Err(e) = autoclick_win::aviso::webhook(&w, &t, &x) {
                avisar(&a, &format!("⚠ Aviso externo falhou: {e}"));
            }
        });
    }
}

/// "Testar aviso": manda uma mensagem de teste pelos canais ligados e conta o que aconteceu.
#[tauri::command]
pub async fn auto_testar_aviso(e: State<'_, Estado>) -> Result<Value, String> {
    let c = config_gui::ler(&e.config_json());
    let notificar = config_gui::booleano(&c, "notificar_windows", true);
    let webhook = config_gui::livre(&c, "webhook").trim().to_string();
    if !notificar && webhook.is_empty() {
        return Err("Ligue o aviso do Windows ou informe um webhook para testar.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let balao = notificar.then(|| autoclick_win::aviso::notificar("Autoclick: teste", "Se você está vendo isto, o aviso do Windows funciona.").map(|_| "enviado".to_string()));
        let hook = (!webhook.is_empty()).then(|| autoclick_win::aviso::webhook(&webhook, "Autoclick: teste", "Se você está vendo isto, o webhook funciona."));
        let ver = |r: Option<Result<String, String>>| match r {
            None => json!({"usado": false}),
            Some(Ok(m)) => json!({"usado": true, "ok": true, "mensagem": m}),
            Some(Err(m)) => json!({"usado": true, "ok": false, "mensagem": m}),
        };
        json!({"windows": ver(balao), "webhook": ver(hook)})
    })
    .await
    .map_err(|x| x.to_string())
}

/// Liga o modo Automático (pausar e parar valem como nas outras funções).
#[tauri::command]
pub fn auto_iniciar(app: AppHandle, e: State<Estado>) -> Result<(), String> {
    let Preparo { modo_nome, opcoes, regras, fluxo, det, log, avisos, relatorio, notificar, webhook } = preparar(&e)?;
    let registro = Registro::novo(log.as_deref(), Registro::horario_local).map_err(|x| format!("Não consegui abrir o arquivo de registro: {x}"))?;
    let ctl = e.ctl.clone();
    let reg = e.registro(modo_nome);
    let app2 = app.clone();
    em_segundo_plano(&app, &ctl.clone(), Fase::Reproduzindo, reg, move || {
        for a in &avisos {
            avisar(&app2, &format!("⚠ {a}"));
        }
        avisar(&app2, &format!("▶ Automático ({modo_nome}) ligado."));
        let (a_log, a_status, a_previa) = (app2.clone(), app2.clone(), app2.clone());
        let mut ultima_previa: Option<Instant> = None;
        let mut cen = CenarioWin::novo(
            ctl,
            det,
            Box::new(move |t| avisar(&a_log, t)),
            Box::new(move |s: &Status| {
                emitir(&a_status, json!({"tipo": "auto_status", "segundos": s.segundos.round(), "partida": s.partida, "acoes": s.acoes, "ultimo": s.ultimo, "etapa": s.etapa, "escala": s.escala, "avisos": s.avisos}));
            }),
            Box::new(move |img: &png::Img, hits: &[Hit]| {
                // Foto ao vivo: no máximo uma por segundo, reduzida, para não pesar.
                if ultima_previa.is_some_and(|u| u.elapsed() < Duration::from_millis(900)) {
                    return;
                }
                ultima_previa = Some(Instant::now());
                let v = vista(img, hits, 640);
                emitir(&a_previa, json!({"tipo": "auto_previa", "imagem": data_url(&v), "largura": img.w, "altura": img.h, "achados": hits.iter().map(|h| h.rotulo.clone()).collect::<Vec<_>>()}));
            }),
        );
        let a_alerta = app2.clone();
        let (alvo_aviso, alvo_aviso2) = (webhook.clone(), webhook.clone());
        cen = cen.com_alerta(Box::new(move |motivo, texto| enviar_aviso(&a_alerta, notificar, &alvo_aviso, &format!("Autoclick: {motivo}"), texto)));
        let inicio = Registro::horario_local().chars().take(19).collect::<String>();
        let agora = cen.agora();
        let mut varredura = Varredura::nova(opcoes, regras, registro, fluxo, agora);
        let r = varredura.rodar(&mut cen);
        let t = &r.telemetria;
        if let Some(caminho) = &relatorio {
            let rel = Relatorio {
                inicio,
                duracao: r.duracao,
                pausado: r.pausado,
                partidas: t.partidas,
                total_acoes: r.acoes,
                cliques: t.cliques.clone(),
                arrastos: t.arrastos.clone(),
                falhas: t.falhas.clone(),
                avisos: t.avisos.clone(),
                motivo: r.motivo.clone(),
            };
            let gravar = || -> std::io::Result<()> {
                if let Some(pai) = caminho.parent() {
                    std::fs::create_dir_all(pai)?;
                }
                std::fs::write(caminho, rel.conteudo(&caminho.to_string_lossy()))
            };
            match gravar() {
                Ok(()) => avisar(&app2, &format!("Relatório salvo em {}", caminho.display())),
                Err(x) => avisar(&app2, &format!("⚠ Não consegui salvar o relatório ({x})")),
            }
        }
        if matches!(r.motivo.as_str(), "concluído" | "travado" | "erros seguidos") {
            enviar_aviso(&app2, notificar, &alvo_aviso2, "Autoclick: terminou", &format!("Automático terminou ({}). Ações: {}.", r.motivo, r.acoes));
        }
        emitir(&app2, json!({"tipo": "auto_fim", "motivo": r.motivo, "acoes": r.acoes, "partidas": t.partidas, "cliques": t.cliques, "arrastos": t.arrastos, "falhas": t.falhas, "avisos": t.avisos}));
        match r.motivo.as_str() {
            "concluído" | "parado" => Ok(Some(r.acoes)),
            outro => {
                avisar(&app2, &format!("⚠ Automático encerrado: {outro}."));
                Err(outro.to_string())
            }
        }
    })
}

/// "Pré-visualizar": uma foto agora, mostrando o que seria clicado (sem clicar em nada).
#[tauri::command]
pub async fn auto_previsualizar(e: State<'_, Estado>) -> Result<Value, String> {
    let p = preparar(&e)?;
    let (titulo, regras, desloc, modo) = (p.opcoes.titulo_janela.clone(), p.regras.clone(), p.opcoes.deslocamento, p.modo_nome);
    let det = p.det;
    let (d, ms, escala) = tauri::async_runtime::spawn_blocking(move || {
        let t0 = Instant::now();
        let mut cen = CenarioWin::novo(Arc::new(Controle::default()), det, Box::new(|_| {}), Box::new(|_| {}), Box::new(|_, _| {}));
        let d = detectar_uma(&mut cen, titulo.as_deref())?;
        Ok::<_, String>((d, t0.elapsed().as_millis() as u64, cen.escala_atual()))
    })
    .await
    .map_err(|x| x.to_string())??;
    let origem = if d.rect_jogo.is_some() { "janela do jogo" } else { "tela inteira" };
    let achados: Vec<Value> = d
        .hits
        .iter()
        .map(|h| {
            let r = regras.get(&h.rotulo);
            let off = r.map_or((0, 0), |r| r.offset);
            let (cx, cy) = ponto_de_clique(h, desloc.0 + off.0, desloc.1 + off.1);
            json!({"nome": h.rotulo, "confianca": (h.score * 1000.0).round() / 1000.0, "x": d.origem.0 + cx, "y": d.origem.1 + cy, "acao": r.map_or("clicar", |r| r.acao.as_str()), "escala": (h.escala * 100.0).round() / 100.0})
        })
        .collect();
    Ok(json!({"origem": origem, "modo": modo, "largura": d.img.w, "altura": d.img.h, "ms": ms, "escala": escala, "achados": achados, "imagem": data_url(&vista(&d.img, &d.hits, 900))}))
}
