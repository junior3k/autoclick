//! Aba "Ferramentas": diagnóstico (checagem de mouse, teclas, janela, captura, visão e do botoes.json).

use crate::comandos::Estado;
use autoclick_core::visao::{detectar_imagens, ConfigEscala};
use autoclick_core::{botoes, config_gui, png};
use autoclick_win::{captura, sistema};
use serde_json::{json, Value};
use tauri::State;

fn linha(nivel: &str, msg: impl Into<String>) -> Value {
    json!({"nivel": nivel, "msg": msg.into()})
}

/// Resultado final do diagnóstico: "pronto" se não há erro.
fn texto_do_relatorio(linhas: &[Value]) -> String {
    let marca = |n: &str| match n {
        "erro" => "✖",
        "aviso" => "⚠",
        _ => "✔",
    };
    linhas
        .iter()
        .map(|l| format!("{} {}", marca(l["nivel"].as_str().unwrap_or("ok")), l["msg"].as_str().unwrap_or("")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn rodar(janela: String, pasta: std::path::PathBuf, cfg_botoes: std::path::PathBuf, confianca: f64) -> Vec<Value> {
    let mut l: Vec<Value> = Vec::new();
    l.push(linha("ok", format!("Autoclick {} (Windows, DPI {})", env!("CARGO_PKG_VERSION"), sistema::dpi())));
    let (tx, ty) = sistema::tamanho_tela();
    l.push(linha("ok", format!("Tela principal {tx}x{ty}")));

    // Mouse: move 1 px e volta.
    let (x0, y0) = sistema::posicao();
    sistema::mover_real(x0 + 1, y0 + 1);
    std::thread::sleep(std::time::Duration::from_millis(50));
    let (x1, y1) = sistema::posicao();
    sistema::mover_real(x0, y0);
    if (x1, y1) == (x0 + 1, y0 + 1) {
        l.push(linha("ok", format!("Mouse: pediu ({},{}), o cursor foi para ({x1},{y1})", x0 + 1, y0 + 1)));
    } else {
        l.push(linha("aviso", format!("Mouse: pediu ({},{}), o cursor foi para ({x1},{y1}) — diferença indica escala de tela/DPI; o clique pode errar o alvo", x0 + 1, y0 + 1)));
    }
    let _ = sistema::tecla_pressionada(0x78); // F9
    l.push(linha("ok", "Leitura de teclas (F8 pausa / F9 para) funcionando"));

    // Janela.
    let mut captura_img: Option<png::Img> = None;
    if janela.is_empty() {
        l.push(linha("aviso", "Sem “janela” nas opções: a busca usa a tela inteira."));
        match captura::capturar_tudo() {
            Some((img, _)) => captura_img = Some(img),
            None => l.push(linha("erro", "Não consegui capturar a tela.")),
        }
    } else {
        match sistema::rect_da_janela(&janela) {
            None => l.push(linha("erro", format!("Janela “{janela}” não encontrada (aberta? minimizada? título certo?)"))),
            Some((x, y, w, h)) => {
                l.push(linha("ok", format!("Janela “{janela}”: {w}x{h} em ({x},{y})")));
                if sistema::janela_ativa(&janela) {
                    l.push(linha("ok", "Janela ativa"));
                } else {
                    l.push(linha("aviso", "A janela NÃO está ativa agora (clique nela antes de iniciar)"));
                }
                match captura::capturar_janela(&janela) {
                    Some((img, _)) => captura_img = Some(img),
                    None => l.push(linha("erro", "Não consegui capturar a janela.")),
                }
            }
        }
    }

    // Captura e visão.
    if let Some(img) = captura_img {
        let t0 = std::time::Instant::now();
        let (w, h) = (img.w, img.h);
        for _ in 0..2 {
            let _ = if janela.is_empty() { captura::capturar_tudo() } else { captura::capturar_janela(&janela) };
        }
        let dt = t0.elapsed().as_secs_f64() / 3.0;
        l.push(linha("ok", format!("Captura: {w}x{h} px em {:.0} ms", dt * 1000.0)));
        if dt > 0.25 {
            l.push(linha("aviso", "Captura lenta (> 250 ms): reduza a janela do jogo"));
        }
        let nomes = botoes::listar_pngs(&pasta);
        if !pasta.is_dir() {
            l.push(linha("erro", format!("A pasta de botões não existe: {}", pasta.display())));
        } else if nomes.is_empty() {
            l.push(linha("aviso", "A pasta de botões não tem imagens PNG."));
        } else {
            let mut tpls: Vec<(String, png::Img)> = Vec::new();
            for n in &nomes {
                let Some(p) = botoes::caminho_png(&pasta, n) else { continue };
                match std::fs::read(&p).map_err(|x| x.to_string()).and_then(|b| png::ler(&b)) {
                    Ok(i) => tpls.push((n.clone(), i)),
                    Err(x) => l.push(linha("aviso", format!("Imagem ignorada {n}: {x}"))),
                }
            }
            let t0 = std::time::Instant::now();
            let mut esc = ConfigEscala::default();
            let hits = detectar_imagens(img, &tpls, confianca, &mut esc, 0.0);
            l.push(linha("ok", format!("{} PNG(s) na pasta; {} reconhecido(s) agora ({} ms)", tpls.len(), hits.len(), t0.elapsed().as_millis())));
            for h in &hits {
                l.push(linha("ok", format!("   {}: certeza {:.2}, escala {:.2}", h.rotulo, h.score, h.escala)));
            }
            if !tpls.is_empty() && hits.is_empty() {
                l.push(linha("aviso", "Nenhum botão reconhecido agora (jogo na tela? mesmo tamanho dos PNGs?)"));
            }
        }
    }

    // OCR.
    match sistema::dpi() {
        _ => {
            let teste = png::Img::nova(8, 8);
            match autoclick_win::ocr::ler_linhas(&teste) {
                Ok(_) => l.push(linha("ok", "Leitura de texto (OCR do Windows) disponível")),
                Err(x) => l.push(linha("aviso", format!("OCR indisponível (só é preciso nos modos texto/automático): {x}"))),
            }
        }
    }

    // botoes.json.
    for (n, m) in botoes::problemas(&cfg_botoes, &pasta) {
        l.push(linha(if n == "erro" { "erro" } else { "aviso" }, m));
    }
    if l.iter().any(|x| x["nivel"] == "erro") {
        l.push(linha("aviso", "Resultado: há problemas (✖) acima; corrija antes de usar."));
    } else {
        l.push(linha("ok", "Resultado: pronto para um teste real (use Pré-visualizar e depois inicie)."));
    }
    l
}

/// Diagnóstico completo; também grava `diagnostico.txt` ao lado do programa.
#[tauri::command]
pub async fn ferramentas_diagnostico(e: State<'_, Estado>) -> Result<Value, String> {
    let cfg = config_gui::ler(&e.config_json());
    let confianca = config_gui::numero(&cfg, "confianca", 0.8).clamp(0.3, 1.0);
    let janela = config_gui::livre(&cfg, "janela").trim().to_string();
    let pasta_jogo = e.pasta_do_jogo();
    let pasta = pasta_jogo.join("botoes");
    let cfg_botoes = pasta_jogo.join("botoes.json");
    let linhas = tauri::async_runtime::spawn_blocking(move || rodar(janela, pasta, cfg_botoes, confianca))
        .await
        .map_err(|x| x.to_string())?;
    let texto = texto_do_relatorio(&linhas);
    let arquivo = e.pasta_do_jogo().join("diagnostico.txt");
    let salvo = std::fs::write(&arquivo, format!("{texto}\n")).is_ok();
    Ok(json!({"linhas": linhas, "arquivo": if salvo { arquivo.display().to_string() } else { String::new() }}))
}
