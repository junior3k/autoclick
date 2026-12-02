//! Ferramentas (aba da página Jogos e ferramentas): recortar um botão da tela, definir o destino de um arrasto
//! e calibrar o cinza. A janela do programa se esconde durante a espera para não aparecer na foto.

use crate::comandos::{avisar, Estado};
use crate::pag_visao::encolher;
use autoclick_core::regras::Regiao;
use autoclick_core::varredura::saturacao_media;
use autoclick_core::visao::{detectar_imagens, ConfigEscala};
use autoclick_core::{botoes, config_gui, ferramentas, png};
use autoclick_win::controle::Fase;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

/// A última foto tirada (a página mostra uma versão reduzida; o recorte sai desta, em tamanho real).
struct Foto {
    img: png::Img,
    origem: (i64, i64),
    janela: Option<Regiao>,
}

static FOTO: Mutex<Option<Foto>> = Mutex::new(None);

fn nome_valido(n: &str) -> bool {
    !n.is_empty() && n.chars().count() <= 60 && !n.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) && !n.ends_with(['.', ' '])
}

fn pasta_e_config(e: &Estado) -> (std::path::PathBuf, std::path::PathBuf) {
    let p = e.pasta_do_jogo();
    (p.join("botoes"), p.join("botoes.json"))
}

fn parado(e: &Estado) -> Result<(), String> {
    if e.ctl.fase() == Fase::Parado { Ok(()) } else { Err("Pare a função atual antes de usar as ferramentas.".into()) }
}

/// Dados para montar os seletores da aba: botões, quem arrasta, âncoras, janela e a espera padrão.
#[tauri::command]
pub fn ferr_info(e: State<Estado>) -> Value {
    let (pasta, cfg) = pasta_e_config(&e);
    let dados = botoes::ler(&cfg).unwrap_or_default();
    let regras = botoes::regras_de(&dados);
    let acao = |a: &str| -> Vec<String> { regras.iter().filter(|(_, r)| r.get("acao").and_then(Value::as_str) == Some(a)).map(|(k, _)| (*k).clone()).collect() };
    let nomes: std::collections::BTreeSet<String> = botoes::listar_pngs(&pasta).into_iter().chain(regras.iter().map(|(k, _)| (*k).clone())).collect();
    let c = config_gui::ler(&e.config_json());
    json!({"botoes": nomes, "pngs": botoes::listar_pngs(&pasta), "arrastam": acao("arrastar"), "ancoras": acao("ancora"),
           "janela": config_gui::livre(&c, "janela").trim(), "confianca": config_gui::numero(&c, "confianca", 0.8).clamp(0.3, 1.0),
           "atraso": config_gui::numero(&c, "atraso", 3.0).clamp(0.0, 30.0), "jogo": e.pasta_do_jogo().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()})
}

/// Esconde a janela do programa, espera `atraso` s, fotografa a janela do jogo (ou a tela) e mostra o programa de novo.
async fn tirar_foto(app: &AppHandle, janela: String, atraso: f64) -> Result<(png::Img, Regiao, String), String> {
    let principal = app.get_webview_window("main");
    if let Some(j) = &principal {
        let _ = j.minimize();
    }
    let r = tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_secs_f64(atraso.clamp(0.0, 30.0) + 0.7)); // 0,7 s: o tempo de a janela sumir
        if janela.is_empty() {
            autoclick_win::captura::capturar_tudo().map(|c| (c, "tela inteira".to_string())).ok_or_else(|| "Não consegui capturar a tela.".to_string())
        } else {
            autoclick_win::captura::capturar_janela(&janela).map(|c| (c, format!("janela “{janela}”"))).ok_or_else(|| format!("Não achei a janela “{janela}” (aberta e sem minimizar)."))
        }
    })
    .await;
    if let Some(j) = &principal {
        let _ = j.unminimize();
        let _ = j.set_focus();
    }
    let ((img, regiao), origem) = r.map_err(|x| x.to_string())??;
    Ok((img, regiao, origem))
}

/// Tira a foto para recortar / escolher destino. Devolve uma versão reduzida para a página mostrar.
#[tauri::command]
pub async fn ferr_capturar(app: AppHandle, e: State<'_, Estado>, atraso: Option<f64>) -> Result<Value, String> {
    parado(&e)?;
    let c = config_gui::ler(&e.config_json());
    let janela = config_gui::livre(&c, "janela").trim().to_string();
    let atraso = atraso.unwrap_or_else(|| config_gui::numero(&c, "atraso", 3.0));
    let com_janela = !janela.is_empty();
    let (img, regiao, origem) = tirar_foto(&app, janela, atraso).await?;
    let vista = encolher(&img, 1400);
    let resposta = json!({"largura": img.w, "altura": img.h, "origem": origem, "vista_largura": vista.w, "vista_altura": vista.h,
                          "imagem": format!("data:image/png;base64,{}", botoes::base64(&png::escrever(&vista)))});
    if let Ok(mut f) = FOTO.lock() {
        *f = Some(Foto { img, origem: (regiao.0, regiao.1), janela: com_janela.then_some(regiao) });
    }
    Ok(resposta)
}

type FotoAtual = (png::Img, (i64, i64), Option<Regiao>);

fn foto_atual() -> Result<FotoAtual, String> {
    let f = FOTO.lock().map_err(|_| "erro interno".to_string())?;
    f.as_ref().map(|f| (f.img.clone(), f.origem, f.janela)).ok_or_else(|| "Tire a foto primeiro.".to_string())
}

/// Salva o retângulo escolhido como `<nome>.png` na pasta de botões do jogo e confere se ele presta.
/// Se o arquivo já existe e `substituir` é falso, não grava e devolve `existe: true`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn ferr_recortar(app: AppHandle, e: State<'_, Estado>, nome: String, x: i64, y: i64, w: i64, h: i64, substituir: bool) -> Result<Value, String> {
    let nome = nome.trim().to_string();
    if !nome_valido(&nome) {
        return Err("Nome inválido: use até 60 letras, sem \\ / : * ? \" < > | e sem ponto ou espaço no fim.".into());
    }
    let (pasta, _) = pasta_e_config(&e);
    if !substituir && botoes::caminho_png(&pasta, &nome).is_some() {
        return Ok(json!({"existe": true}));
    }
    let (img, _, _) = foto_atual()?;
    let (recorte, analise) = tauri::async_runtime::spawn_blocking(move || ferramentas::analisar_recorte(&img, (x, y, w, h))).await.map_err(|x| x.to_string())?;
    if recorte.w == 0 || recorte.h == 0 {
        return Err("A seleção está vazia.".into());
    }
    std::fs::create_dir_all(&pasta).map_err(|x| format!("Não consegui criar a pasta dos botões: {x}"))?;
    let destino = pasta.join(format!("{nome}.png"));
    std::fs::write(&destino, png::escrever(&recorte)).map_err(|x| format!("Não consegui salvar a imagem: {x}"))?;
    avisar(&app, &format!("✔ Imagem “{nome}” salva ({}x{} px).", recorte.w, recorte.h));
    Ok(json!({"salvo": true, "arquivo": destino.display().to_string(), "largura": recorte.w, "altura": recorte.h,
              "ocorrencias": analise.ocorrencias, "certeza": (analise.certeza * 100.0).round() / 100.0, "avisos": analise.avisos}))
}

fn procurar(img: &png::Img, pasta: &std::path::Path, nome: &str, confianca: f64) -> Result<autoclick_core::regras::Hit, String> {
    let p = botoes::caminho_png(pasta, nome).ok_or_else(|| format!("Não há imagem “{nome}” na pasta dos botões do jogo."))?;
    let tpl = png::ler(&std::fs::read(&p).map_err(|x| x.to_string())?)?;
    let mut esc = ConfigEscala::default();
    detectar_imagens(img.clone(), &[(nome.to_string(), tpl)], confianca, &mut esc, 0.0)
        .into_iter()
        .max_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal))
        .ok_or_else(|| format!("Não achei “{nome}” na foto (o botão estava visível, no mesmo tamanho do PNG?)."))
}

/// Grava o ponto escolhido na foto como destino do arrasto de `nome` (fração da janela, âncora ou posição fixa).
#[tauri::command]
pub async fn ferr_destino(app: AppHandle, e: State<'_, Estado>, nome: String, x: i64, y: i64, ancora: Option<String>) -> Result<Value, String> {
    let nome = nome.trim().to_string();
    if nome.is_empty() {
        return Err("Escolha o botão que arrasta.".into());
    }
    let (img, origem, janela) = foto_atual()?;
    let (pasta, cfg) = pasta_e_config(&e);
    let confianca = config_gui::numero(&config_gui::ler(&e.config_json()), "confianca", 0.8).clamp(0.3, 1.0);
    let ancora = ancora.filter(|a| !a.is_empty());
    let nome_anc = ancora.clone();
    let dado_anc = match nome_anc {
        Some(a) => {
            let pasta2 = pasta.clone();
            let h = tauri::async_runtime::spawn_blocking(move || procurar(&img, &pasta2, &a, confianca).map(|h| (a, h))).await.map_err(|x| x.to_string())??;
            let (cx, cy) = h.1.centro();
            Some((h.0, (origem.0 as f64 + cx as f64, origem.1 as f64 + cy as f64, h.1.escala, h.1.escala, 0.0)))
        }
        None => None,
    };
    let destino = ferramentas::calcular_destino((x, y), origem, janela, dado_anc.as_ref().map(|(n, a)| (n.as_str(), *a)));
    let mut dados = botoes::ler(&cfg)?;
    ferramentas::gravar_destino(&mut dados, &nome, destino.clone());
    if let Ok(mut hist) = e.botoes_hist.lock() {
        hist.guardar(&cfg);
    }
    botoes::gravar(&cfg, &dados).map_err(|x| format!("Não consegui salvar o botoes.json: {x}"))?;
    avisar(&app, &format!("✔ Destino de “{nome}” gravado: {destino}"));
    let como = if ancora.is_some() { "em relação à âncora" } else if janela.is_some() { "como fração da janela do jogo" } else { "como posição fixa na tela (sem janela do jogo configurada)" };
    Ok(json!({"destino": destino, "como": como}))
}

/// Mede a saturação do botão. Passo "normal": acha o botão na foto e guarda onde ele está; "cinza" e "hover": medem no mesmo lugar.
#[tauri::command]
pub async fn ferr_medir(app: AppHandle, e: State<'_, Estado>, nome: String, passo: String, atraso: Option<f64>) -> Result<Value, String> {
    parado(&e)?;
    let c = config_gui::ler(&e.config_json());
    let confianca = config_gui::numero(&c, "confianca", 0.8).clamp(0.3, 1.0);
    let janela = config_gui::livre(&c, "janela").trim().to_string();
    let atraso = atraso.unwrap_or_else(|| config_gui::numero(&c, "atraso", 3.0));
    let (pasta, _) = pasta_e_config(&e);
    let (img, _, _) = tirar_foto(&app, janela, atraso).await?;
    let nome2 = nome.clone();
    let passo2 = passo.clone();
    let sat = tauri::async_runtime::spawn_blocking(move || -> Result<f64, String> {
        let mut lugar = LUGAR.lock().map_err(|_| "erro interno".to_string())?;
        if passo2 == "normal" {
            let h = procurar(&img, &pasta, &nome2, confianca)?;
            let s = saturacao_media(&img, &h);
            *lugar = Some((nome2, h));
            Ok(s)
        } else {
            match lugar.as_ref() {
                Some((n, h)) if *n == nome2 => Ok(saturacao_media(&img, h)),
                _ => Err("Meça primeiro o botão normal (passo 1).".into()),
            }
        }
    })
    .await
    .map_err(|x| x.to_string())??;
    Ok(json!({"passo": passo, "saturacao": (sat * 10.0).round() / 10.0}))
}

static LUGAR: Mutex<Option<(String, autoclick_core::regras::Hit)>> = Mutex::new(None);

/// Calcula o `queda_saturacao` recomendado com as três medidas e, se pedido, grava na regra.
#[tauri::command]
pub fn ferr_queda(app: AppHandle, e: State<Estado>, nome: String, normal: f64, cinza: f64, hover: Option<f64>, gravar: bool) -> Result<Value, String> {
    let (valor, avisos) = ferramentas::recomendar_queda(normal, cinza, hover);
    let mut gravado = false;
    if let (Some(v), true) = (valor, gravar) {
        let (_, cfg) = pasta_e_config(&e);
        let mut dados = botoes::ler(&cfg)?;
        ferramentas::gravar_queda(&mut dados, &nome, v);
        if let Ok(mut hist) = e.botoes_hist.lock() {
            hist.guardar(&cfg);
        }
        botoes::gravar(&cfg, &dados).map_err(|x| format!("Não consegui salvar o botoes.json: {x}"))?;
        avisar(&app, &format!("✔ “{nome}”: queda_saturacao = {v} gravado."));
        gravado = true;
    }
    Ok(json!({"valor": valor, "avisos": avisos, "gravado": gravado}))
}

fn arred3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Mapa de regras: fotografa, acha todos os botões do jogo e devolve onde estão, a ação de cada um e os destinos dos arrastos
/// (a página desenha as caixas e as setas por cima da foto).
#[tauri::command]
pub async fn ferr_mapa(app: AppHandle, e: State<'_, Estado>, atraso: Option<f64>) -> Result<Value, String> {
    parado(&e)?;
    let c = config_gui::ler(&e.config_json());
    let confianca = config_gui::numero(&c, "confianca", 0.8).clamp(0.3, 1.0);
    let janela = config_gui::livre(&c, "janela").trim().to_string();
    let atraso = atraso.unwrap_or_else(|| config_gui::numero(&c, "atraso", 3.0));
    let jogo = e.pasta_do_jogo();
    let geral = autoclick_core::jogos::pasta_do(autoclick_core::jogos::GERAL, &e.raiz());
    let regras = autoclick_core::regras::carregar_regras(&jogo.join("botoes.json"), Some(&geral.join("botoes.json")))?;
    let (modelos, _) = crate::pag_auto::modelos(&[jogo.join("botoes"), geral.join("botoes")]);
    if modelos.is_empty() {
        return Err("Não há imagens de botões neste jogo (recorte alguns antes).".into());
    }
    let com_janela = !janela.is_empty();
    let (img, regiao, origem) = tirar_foto(&app, janela, atraso).await?;
    let vista = encolher(&img, 1400);
    let foto = img.clone();
    let hits = tauri::async_runtime::spawn_blocking(move || detectar_imagens(foto, &modelos, confianca, &mut ConfigEscala::default(), 0.0)).await.map_err(|x| x.to_string())?;
    let acao_de = |nome: &str| regras.get(nome).map_or("clicar", |r| r.acao.as_str());
    let mut ancoras = std::collections::HashMap::new();
    for h in hits.iter().filter(|h| acao_de(&h.rotulo) == "ancora") {
        let (cx, cy) = h.centro();
        ancoras.insert(h.rotulo.clone(), ((regiao.0 + cx) as f64, (regiao.1 + cy) as f64, h.escala, h.escala, 0.0));
    }
    let rect_jogo = com_janela.then_some(regiao);
    let achados: Vec<Value> = hits
        .iter()
        .map(|h| json!({"nome": h.rotulo, "x": h.x, "y": h.y, "w": h.w, "h": h.h, "certeza": arred3(h.score), "acao": acao_de(&h.rotulo),
                        "auto": regras.get(&h.rotulo).is_some_and(|r| r.auto_detect == Some(true))}))
        .collect();
    let destinos: Vec<Value> = regras
        .iter()
        .filter(|(_, r)| r.acao == "arrastar")
        .map(|(nome, r)| {
            let visto = hits.iter().find(|h| h.rotulo == *nome);
            let de = visto.map(|h| h.centro());
            match autoclick_core::regras::resolver_destino(r, rect_jogo, &ancoras, 0.0, 1e9) {
                Ok((sx, sy)) => json!({"nome": nome, "visivel": visto.is_some(), "de": de, "x": sx - regiao.0, "y": sy - regiao.1}),
                Err(m) => json!({"nome": nome, "visivel": visto.is_some(), "de": de, "motivo": m}),
            }
        })
        .collect();
    Ok(json!({"largura": img.w, "altura": img.h, "origem": origem, "vista_largura": vista.w, "vista_altura": vista.h,
              "imagem": format!("data:image/png;base64,{}", botoes::base64(&png::escrever(&vista))), "achados": achados, "destinos": destinos}))
}

/// Diagnóstico: confere captura, mouse, janela, OCR, imagens e o `botoes.json`, e salva `diagnostico.txt`.
#[tauri::command]
pub async fn ferr_diagnostico(app: AppHandle, e: State<'_, Estado>) -> Result<Value, String> {
    parado(&e)?;
    let c = config_gui::ler(&e.config_json());
    let confianca = config_gui::numero(&c, "confianca", 0.8).clamp(0.3, 1.0);
    let janela = config_gui::livre(&c, "janela").trim().to_string();
    let jogo = e.pasta_do_jogo();
    let geral = autoclick_core::jogos::pasta_do(autoclick_core::jogos::GERAL, &e.raiz());
    let (pasta, cfg) = (jogo.join("botoes"), jogo.join("botoes.json"));
    let mut l: Vec<(&'static str, String)> = vec![];
    l.push(("ok", format!("Autoclick {} no Windows, jogo “{}”", env!("CARGO_PKG_VERSION"), jogo.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())));
    // Mouse: move 1 pixel e volta (se o cursor não chegar onde pedimos, a escala da tela está errada).
    let (x0, y0) = autoclick_win::sistema::posicao();
    autoclick_win::sistema::mover_real(x0 + 1, y0 + 1);
    std::thread::sleep(std::time::Duration::from_millis(50));
    let p1 = autoclick_win::sistema::posicao();
    autoclick_win::sistema::mover_real(x0, y0);
    if p1 == (x0 + 1, y0 + 1) {
        l.push(("ok", format!("SendInput: pediu ({},{}), o cursor foi para ({},{})", x0 + 1, y0 + 1, p1.0, p1.1)));
    } else {
        l.push(("aviso", format!("SendInput: pediu ({},{}), o cursor foi para ({},{}): diferença indica escala de tela/DPI; o clique pode errar o alvo", x0 + 1, y0 + 1, p1.0, p1.1)));
    }
    let (tw, th) = autoclick_win::sistema::tamanho_tela();
    l.push(("ok", format!("tela principal {tw}x{th} px, DPI {}", autoclick_win::sistema::dpi())));
    // OCR do Windows (só precisa nos modos texto e automático).
    match tauri::async_runtime::spawn_blocking(|| autoclick_win::ocr::ler_linhas(&png::Img::nova(64, 32)).map(|_| ())).await {
        Ok(Ok(())) => l.push(("ok", "OCR do Windows disponível".into())),
        Ok(Err(x)) => l.push(("aviso", format!("OCR do Windows indisponível ({x}); só é preciso nos modos texto e automático"))),
        Err(x) => l.push(("aviso", format!("OCR do Windows: {x}"))),
    }
    // Janela do jogo.
    let mut tem_janela = false;
    if janela.is_empty() {
        l.push(("aviso", "sem janela configurada: a busca usa a tela inteira".into()));
    } else if let Some(r) = autoclick_win::sistema::rect_da_janela(&janela) {
        tem_janela = true;
        l.push(("ok", format!("janela “{janela}”: {}x{} em ({},{})", r.2, r.3, r.0, r.1)));
        l.push((if autoclick_win::sistema::janela_ativa(&janela) { "ok" } else { "aviso" }, if autoclick_win::sistema::janela_ativa(&janela) { "a janela está ativa".to_string() } else { "a janela NÃO está ativa agora (clique nela antes de iniciar)".to_string() }));
    } else {
        l.push(("erro", format!("janela “{janela}” não encontrada (aberta? minimizada? título certo?)")));
    }
    // Foto (com o programa escondido) e velocidade da captura.
    match tirar_foto(&app, if tem_janela || janela.is_empty() { janela.clone() } else { String::new() }, 1.0).await {
        Ok((img, _, origem)) => {
            let (pasta2, geral2, img2) = (pasta.clone(), geral.join("botoes"), img.clone());
            let janela2 = if tem_janela { janela.clone() } else { String::new() };
            let (ms, detec) = tauri::async_runtime::spawn_blocking(move || {
                let t0 = std::time::Instant::now();
                for _ in 0..3 {
                    let _ = if janela2.is_empty() { autoclick_win::captura::capturar_tudo() } else { autoclick_win::captura::capturar_janela(&janela2) };
                }
                let ms = t0.elapsed().as_millis() as f64 / 3.0;
                let (modelos, ignorados) = crate::pag_auto::modelos(&[pasta2, geral2]);
                let t1 = std::time::Instant::now();
                let hits = detectar_imagens(img2, &modelos, confianca, &mut ConfigEscala::default(), 0.0);
                (ms, (modelos.len(), ignorados, hits, t1.elapsed().as_millis()))
            })
            .await
            .map_err(|x| x.to_string())?;
            l.push(("ok", format!("captura ({origem}): {}x{} px em {ms:.0} ms", img.w, img.h)));
            if ms > 250.0 {
                l.push(("aviso", "captura lenta (>250 ms): reduza a janela do jogo".into()));
            }
            let (n, ignorados, hits, tdet) = detec;
            for i in ignorados {
                l.push(("aviso", format!("imagem ignorada: {i}")));
            }
            if n == 0 {
                l.push(("aviso", "não há imagens de botões neste jogo (recorte alguns na aba Ferramentas)".into()));
            } else {
                l.push(("ok", format!("{n} imagem(ns) de botão; {} reconhecida(s) agora ({tdet} ms)", hits.len())));
                for h in &hits {
                    l.push(("ok", format!("   {}: certeza {:.2}, escala {:.2}", h.rotulo, h.score, h.escala)));
                }
                if hits.is_empty() {
                    l.push(("aviso", "nenhum botão reconhecido agora (jogo na tela? mesmo tamanho dos PNGs?)".into()));
                }
            }
        }
        Err(x) => l.push(("erro", format!("captura: {x}"))),
    }
    for (nivel, m) in botoes::problemas(&cfg, &pasta) {
        l.push((if nivel == "erro" { "erro" } else { "aviso" }, m));
    }
    l.push((
        if l.iter().any(|(n, _)| *n == "erro") { "erro" } else { "ok" },
        if l.iter().any(|(n, _)| *n == "erro") { "Resultado: há problemas (✖) acima; corrija antes de usar.".to_string() } else { "Resultado: pronto para um teste real (use Pré-visualizar no Automático e depois Iniciar).".to_string() },
    ));
    let simbolo = |n: &str| match n { "ok" => "✔", "aviso" => "⚠", _ => "✖" };
    let texto: String = l.iter().map(|(n, m)| format!("{} {m}\n", simbolo(n))).collect();
    let arq = e.base.join("diagnostico.txt");
    let salvo = std::fs::write(&arq, &texto).is_ok();
    Ok(json!({"linhas": l.iter().map(|(n, m)| json!({"nivel": n, "texto": m})).collect::<Vec<_>>(), "arquivo": salvo.then(|| arq.display().to_string())}))
}
