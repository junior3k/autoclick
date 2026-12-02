//! "Testar visão": tira uma foto da janela do jogo (ou da tela) e mostra onde cada botão foi achado.

use crate::comandos::Estado;
use autoclick_core::visao::{detectar_imagens, ConfigEscala};
use autoclick_core::{botoes, config_gui, png, texto};
use serde_json::{json, Value};
use tauri::State;

/// Contorno de 2 px de uma caixa na imagem.
pub(crate) fn caixa(img: &mut png::Img, x: i64, y: i64, w: i64, h: i64, cor: [u8; 3]) {
    let (iw, ih) = (img.w as i64, img.h as i64);
    for t in 0..2 {
        for i in 0..w {
            for yy in [y + t, y + h - 1 - t] {
                let xx = x + i;
                if xx >= 0 && xx < iw && yy >= 0 && yy < ih {
                    img.definir(xx as usize, yy as usize, cor);
                }
            }
        }
        for j in 0..h {
            for xx in [x + t, x + w - 1 - t] {
                let yy = y + j;
                if xx >= 0 && xx < iw && yy >= 0 && yy < ih {
                    img.definir(xx as usize, yy as usize, cor);
                }
            }
        }
    }
}

/// Reduz para caber na tela de visualização (vizinho mais próximo; só para mostrar).
pub(crate) fn encolher(img: &png::Img, largura: usize) -> png::Img {
    if img.w <= largura {
        return img.clone();
    }
    let (w, h) = (largura, (img.h * largura / img.w).max(1));
    let mut o = png::Img::nova(w, h);
    for y in 0..h {
        for x in 0..w {
            o.definir(x, y, img.pixel(x * img.w / w, y * img.h / h));
        }
    }
    o
}

#[tauri::command]
pub async fn visao_testar(e: State<'_, Estado>) -> Result<Value, String> {
    let cfg = config_gui::ler(&e.config_json());
    let confianca = config_gui::numero(&cfg, "confianca", 0.8).clamp(0.3, 1.0);
    let janela = config_gui::livre(&cfg, "janela").trim().to_string();
    let pasta = e.pasta_do_jogo().join("botoes");
    let nomes = botoes::listar_pngs(&pasta);
    if nomes.is_empty() {
        return Err("Não há imagens na pasta dos botões. Use “Abrir pasta das imagens” no menu Mais.".into());
    }
    let mut tpls: Vec<(String, png::Img)> = Vec::new();
    let mut ignorados: Vec<String> = Vec::new();
    for n in &nomes {
        let Some(p) = botoes::caminho_png(&pasta, n) else { continue };
        match std::fs::read(&p).map_err(|x| x.to_string()).and_then(|b| png::ler(&b)) {
            Ok(i) => tpls.push((n.clone(), i)),
            Err(x) => ignorados.push(format!("{n}: {x}")),
        }
    }
    if tpls.is_empty() {
        return Err(format!("Nenhuma imagem pôde ser lida.\n{}", ignorados.join("\n")));
    }
    let ((captura, (rx, ry, _, _)), origem) = tauri::async_runtime::spawn_blocking(move || {
        let r = if janela.is_empty() { autoclick_win::captura::capturar_tudo().map(|c| (c, "tela inteira".to_string())) } else { autoclick_win::captura::capturar_janela(&janela).map(|c| (c, format!("janela “{janela}”"))) };
        r.ok_or_else(|| if janela.is_empty() { "Não consegui capturar a tela.".to_string() } else { format!("Não achei a janela “{janela}” (aberta e sem minimizar).") })
    })
    .await
    .map_err(|x| x.to_string())??;
    let (resultado, ms) = tauri::async_runtime::spawn_blocking(move || {
        let t0 = std::time::Instant::now();
        let mut esc = ConfigEscala::default();
        let hits = detectar_imagens(captura.clone(), &tpls, confianca, &mut esc, 0.0);
        ((hits, esc.escala_atual(), captura), t0.elapsed().as_millis() as u64)
    })
    .await
    .map_err(|x| x.to_string())?;
    let (hits, escala, mut captura) = resultado;
    for h in &hits {
        caixa(&mut captura, h.x, h.y, h.w, h.h, [0, 220, 0]);
    }
    let vista = encolher(&captura, 900);
    let lista: Vec<Value> = hits.iter().map(|h| {
        let (cx, cy) = h.centro();
        json!({"nome": h.rotulo, "confianca": (h.score * 1000.0).round() / 1000.0, "x": rx + cx, "y": ry + cy, "escala": (h.escala * 100.0).round() / 100.0})
    }).collect();
    let achados: std::collections::BTreeSet<&str> = hits.iter().map(|h| h.rotulo.as_str()).collect();
    let nao: Vec<&String> = nomes.iter().filter(|n| !achados.contains(n.as_str())).collect();
    Ok(json!({"origem": origem, "largura": captura.w, "altura": captura.h, "ms": ms, "escala": escala, "confianca": confianca,
              "achados": lista, "nao_achados": nao, "ignorados": ignorados,
              "imagem": format!("data:image/png;base64,{}", botoes::base64(&png::escrever(&vista)))}))
}

/// "Testar texto": lê o texto da janela (OCR do Windows) e mostra onde cada texto procurado aparece.
#[tauri::command]
pub async fn visao_texto(e: State<'_, Estado>, textos: String) -> Result<Value, String> {
    let alvos: Vec<String> = textos.split([',', ';', '\n']).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    if alvos.is_empty() {
        return Err("Digite o texto a procurar (vários separados por vírgula).".into());
    }
    let cfg = config_gui::ler(&e.config_json());
    let janela = config_gui::livre(&cfg, "janela").trim().to_string();
    let ((captura, (rx, ry, _, _)), origem) = tauri::async_runtime::spawn_blocking(move || {
        let r = if janela.is_empty() { autoclick_win::captura::capturar_tudo().map(|c| (c, "tela inteira".to_string())) } else { autoclick_win::captura::capturar_janela(&janela).map(|c| (c, format!("janela “{janela}”"))) };
        r.ok_or_else(|| if janela.is_empty() { "Não consegui capturar a tela.".to_string() } else { format!("Não achei a janela “{janela}” (aberta e sem minimizar).") })
    })
    .await
    .map_err(|x| x.to_string())??;
    let (resultado, ms) = tauri::async_runtime::spawn_blocking(move || {
        let t0 = std::time::Instant::now();
        let linhas = autoclick_win::ocr::ler_linhas(&captura);
        (linhas.map(|l| (l, captura)), t0.elapsed().as_millis() as u64)
    })
    .await
    .map_err(|x| x.to_string())?;
    let (linhas, mut captura) = resultado?;
    let hits = texto::procurar(&linhas, &alvos);
    for h in &hits {
        caixa(&mut captura, h.x, h.y, h.w, h.h, [0, 220, 0]);
    }
    let lidas: std::collections::BTreeSet<&str> = linhas.iter().flatten().map(|p| p.texto.as_str()).collect();
    let vista = encolher(&captura, 900);
    let lista: Vec<Value> = hits.iter().map(|h| {
        let (cx, cy) = h.centro();
        json!({"nome": h.rotulo, "x": rx + cx, "y": ry + cy})
    }).collect();
    let achados: std::collections::BTreeSet<&str> = hits.iter().map(|h| h.rotulo.as_str()).collect();
    let nao: Vec<&String> = alvos.iter().filter(|a| !achados.contains(a.as_str())).collect();
    Ok(json!({"origem": origem, "largura": captura.w, "altura": captura.h, "ms": ms, "achados": lista, "nao_achados": nao,
              "lidas": lidas.into_iter().take(200).collect::<Vec<_>>(),
              "imagem": format!("data:image/png;base64,{}", botoes::base64(&png::escrever(&vista)))}))
}
