//! Página Jogos: escolher / criar / apagar jogo, ids e assinatura, detecção (logs do Roblox e tela) e estatísticas.

use crate::comandos::{avisar, Estado};
use autoclick_core::visao::{detectar_imagens, ConfigEscala};
use autoclick_core::{botoes, config_gui, historico, jogos, png};
use autoclick_win::controle::Fase;
use autoclick_win::rede;
use serde_json::{json, Value};
use std::collections::HashMap;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

fn rodando(e: &Estado) -> bool {
    e.ctl.fase() != Fase::Parado
}

fn lista(e: &Estado) -> Value {
    let raiz = e.raiz();
    let atual = e.slug_atual();
    let cfg = config_gui::ler(&e.config_json());
    let itens: Vec<Value> = jogos::listar(&raiz)
        .iter()
        .map(|j| {
            let n = (!j.geral()).then(|| botoes::listar_pngs(&jogos::pasta_do(&j.slug, &raiz).join("botoes")).len());
            json!({"slug": j.slug, "nome": j.nome, "ids": j.ids, "assinatura": j.assinatura, "botoes": n, "geral": j.geral(), "opcoes": j.opcoes.len()})
        })
        .collect();
    json!({"atual": atual, "nome_atual": jogos::nome_de(&atual, &raiz), "jogos": itens, "detectar_jogo": config_gui::booleano(&cfg, "detectar_jogo", true)})
}

/// Troca o jogo em uso: guarda no arquivo de configuração, aplica as opções do jogo e avisa a tela.
pub(crate) fn usar_jogo(app: &AppHandle, e: &Estado, slug: &str, motivo: &str) -> Result<(), String> {
    let slug = if slug.is_empty() { jogos::GERAL } else { slug };
    if slug == e.slug_atual() {
        return Ok(());
    }
    if rodando(e) {
        return Err("Pare a função atual antes de trocar de jogo.".into());
    }
    let raiz = e.raiz();
    let j = jogos::ler(slug, &raiz).ok_or("Esse jogo não existe.")?;
    if !j.geral() {
        std::fs::create_dir_all(jogos::pasta_do(slug, &raiz).join("botoes")).map_err(|x| format!("Não consegui preparar a pasta do jogo: {x}"))?;
    }
    let arq = e.config_json();
    config_gui::definir(&arq, "jogo", json!(if j.geral() { "" } else { slug }))?;
    for (k, v) in &j.opcoes {
        let _ = config_gui::definir(&arq, k, v.clone()); // opção que esta versão não conhece: ignora
    }
    e.trocar_slug(slug);
    if let Ok(mut h) = e.botoes_hist.lock() {
        *h = Default::default();
    }
    avisar(app, &format!("🎮 Jogo: {}{}", j.nome, if motivo.is_empty() { String::new() } else { format!(" ({motivo})") }));
    let _ = app.emit("motor", json!({"tipo": "jogo", "nome": j.nome}));
    Ok(())
}

#[tauri::command]
pub fn jogos_listar(e: State<Estado>) -> Value {
    lista(&e)
}

#[tauri::command]
pub fn jogos_usar(app: AppHandle, e: State<Estado>, slug: String) -> Result<Value, String> {
    usar_jogo(&app, &e, &slug, "")?;
    Ok(lista(&e))
}

#[tauri::command]
pub fn jogos_novo(app: AppHandle, e: State<Estado>, nome: String, ids: Option<Vec<String>>) -> Result<Value, String> {
    if rodando(&e) {
        return Err("Pare a função atual antes de criar e trocar de jogo.".into());
    }
    let j = jogos::criar(&nome, &e.raiz(), &ids.unwrap_or_default()).map_err(|x| format!("Não consegui criar o jogo: {x}"))?;
    usar_jogo(&app, &e, &j.slug, "novo")?;
    Ok(lista(&e))
}

/// Move a pasta do jogo para `jogos/_apagados` (dá para recuperar à mão).
#[tauri::command]
pub fn jogos_apagar(app: AppHandle, e: State<Estado>, slug: String) -> Result<Value, String> {
    if slug == jogos::GERAL {
        return Err("O Roblox (geral) não pode ser apagado.".into());
    }
    if rodando(&e) {
        return Err("Pare a função atual antes de apagar um jogo.".into());
    }
    if slug == e.slug_atual() {
        usar_jogo(&app, &e, jogos::GERAL, "")?;
    }
    let nome = jogos::nome_de(&slug, &e.raiz());
    let onde = jogos::mover_para_lixeira(&slug, &e.raiz()).map_err(|x| format!("Não consegui apagar: {x}"))?;
    avisar(&app, &format!("✔ “{nome}” foi para {} (apague essa pasta se quiser liberar espaço).", onde.display()));
    Ok(lista(&e))
}

/// "Salvar minhas opções neste jogo": guarda no jogo em uso o intervalo, a variação, o rigor, o som…
#[tauri::command]
pub fn jogos_opcoes_salvar(app: AppHandle, e: State<Estado>) -> Result<(), String> {
    let raiz = e.raiz();
    let mut j = jogos::ler(&e.slug_atual(), &raiz).ok_or("Jogo não encontrado.")?;
    let cfg = config_gui::ler(&e.config_json());
    j.opcoes = jogos::OPCOES_DO_JOGO.iter().filter_map(|k| cfg.get(*k).map(|v| (k.to_string(), v.clone()))).collect();
    jogos::salvar(&j, &raiz).map_err(|x| format!("Não consegui salvar: {x}"))?;
    avisar(&app, &format!("✔ Opções guardadas em “{}” (intervalo, variação, rigor, som…).", j.nome));
    Ok(())
}

#[tauri::command]
pub fn jogos_ids_salvar(e: State<Estado>, slug: String, ids: String, assinatura: String) -> Result<Value, String> {
    if slug == jogos::GERAL {
        return Err("O Roblox (geral) não tem ids nem assinatura.".into());
    }
    let raiz = e.raiz();
    let mut j = jogos::ler(&slug, &raiz).ok_or("Jogo não encontrado.")?;
    j.ids = jogos::lista_de_texto(&ids);
    j.assinatura = jogos::lista_de_texto(&assinatura);
    jogos::salvar(&j, &raiz).map_err(|x| format!("Não consegui salvar: {x}"))?;
    Ok(lista(&e))
}

/// Olha os logs do Roblox: (jogo reconhecido, último id visto, ids do jogo atual). Aprende ids novos do jogo reconhecido.
fn olhar_logs(e: &Estado) -> (Option<String>, String, Vec<String>) {
    let raiz = e.raiz();
    let todos = jogos::listar(&raiz);
    let (slug, id) = jogos::detectar_por_logs(&todos, None);
    let ids = if id.is_empty() { vec![] } else { jogos::ids_recentes(None) };
    if let Some(s) = &slug {
        if let Some(mut j) = todos.into_iter().find(|j| &j.slug == s && !j.geral()) {
            let novos: Vec<String> = ids.iter().filter(|x| !j.ids.contains(x)).cloned().collect();
            if !novos.is_empty() {
                j.ids.extend(novos);
                let _ = jogos::salvar(&j, &raiz);
            }
        }
    }
    (slug, id, ids)
}

#[tauri::command]
pub fn jogos_detectar_logs(app: AppHandle, e: State<Estado>) -> Result<Value, String> {
    let (slug, id, _) = olhar_logs(&e);
    let mensagem = if let Some(s) = &slug {
        let nome = jogos::nome_de(s, &e.raiz());
        usar_jogo(&app, &e, s, "detectado pelos logs")?;
        format!("Reconhecido: {nome} (id {id}).")
    } else if !id.is_empty() {
        format!("Os logs mostram o id {id}, que nenhum jogo cadastrado tem. Use “Cadastrar o jogo detectado”.")
    } else {
        format!("Não achei o jogo nos logs: {}. A detecção é experimental; use a assinatura visual ou escolha à mão.", jogos::motivo_sem_ids(None))
    };
    Ok(json!({"mensagem": mensagem, "lista": lista(&e)}))
}

fn capturar(janela: &str) -> Result<png::Img, String> {
    let r = if janela.is_empty() { autoclick_win::captura::capturar_tudo() } else { autoclick_win::captura::capturar_janela(janela) };
    r.map(|(img, _)| img).ok_or_else(|| if janela.is_empty() { "Não consegui capturar a tela.".to_string() } else { format!("Não achei a janela “{janela}” (aberta e sem minimizar).") })
}

/// Olha a tela uma vez e diz qual jogo cadastrado aparece (pelos PNGs da assinatura).
#[tauri::command]
pub async fn jogos_detectar_tela(app: AppHandle, e: State<'_, Estado>) -> Result<Value, String> {
    let cfg = config_gui::ler(&e.config_json());
    let confianca = config_gui::numero(&cfg, "confianca", 0.8).clamp(0.3, 1.0);
    let janela = config_gui::livre(&cfg, "janela").trim().to_string();
    let raiz = e.raiz();
    let achado = tauri::async_runtime::spawn_blocking(move || -> Result<Option<(String, String, usize)>, String> {
        let captura = capturar(&janela)?;
        let todos = jogos::listar(&raiz);
        let mut esc = ConfigEscala::default();
        Ok(jogos::reconhecer_pela_tela(&todos, |j| {
            let pasta = jogos::pasta_do(&j.slug, &raiz).join("botoes");
            let tpls: Vec<(String, png::Img)> = j
                .assinatura
                .iter()
                .filter_map(|n| {
                    let b = std::fs::read(botoes::caminho_png(&pasta, n)?).ok()?;
                    Some((n.clone(), png::ler(&b).ok()?))
                })
                .collect();
            if tpls.is_empty() {
                return vec![];
            }
            detectar_imagens(captura.clone(), &tpls, confianca, &mut esc, 0.0).into_iter().map(|h| (h.rotulo, h.score)).collect()
        }))
    })
    .await
    .map_err(|x| x.to_string())??;
    let mensagem = match achado {
        Some((slug, nome, n)) => {
            usar_jogo(&app, &e, &slug, "reconhecido pela tela")?;
            format!("Reconhecido pela tela: {nome} ({n} sinal(is)).")
        }
        None => "Nenhum jogo cadastrado foi reconhecido pela tela (ponha PNGs da pasta do jogo na “assinatura”).".into(),
    };
    Ok(json!({"mensagem": mensagem, "lista": lista(&e)}))
}

fn pegar(url: &str) -> Option<String> {
    String::from_utf8(rede::baixar(url, 200_000, &mut |_, _| {}, &|| false).ok()?).ok()
}

/// Pergunta ao Roblox o nome do jogo a partir dos ids (place e/ou universe).
fn nome_pela_web(ids: &[String]) -> Option<String> {
    let mut candidatos: Vec<String> = vec![];
    for i in ids {
        let u = pegar(&jogos::url_universo(i)).and_then(|t| jogos::universo_da_resposta(&t)).unwrap_or_else(|| i.clone());
        if !candidatos.contains(&u) {
            candidatos.push(u);
        }
    }
    candidatos.iter().find_map(|u| pegar(&jogos::url_jogos(u)).and_then(|t| jogos::nome_da_resposta(&t)))
}

/// Passo 1 de "Cadastrar o jogo detectado": ids dos logs e, se der, o nome sugerido pelo Roblox.
#[tauri::command]
pub async fn jogos_nome_sugerido(e: State<'_, Estado>) -> Result<Value, String> {
    let (slug, id, ids) = olhar_logs(&e);
    if let Some(s) = slug {
        return Err(format!("Esse jogo já está cadastrado: {}.", jogos::nome_de(&s, &e.raiz())));
    }
    if id.is_empty() || ids.is_empty() {
        return Err(format!("Nenhum id novo nos logs agora: {}.", jogos::motivo_sem_ids(None)));
    }
    let alvo = ids.clone();
    let nome = tauri::async_runtime::spawn_blocking(move || nome_pela_web(&alvo)).await.map_err(|x| x.to_string())?;
    Ok(json!({"ids": ids, "nome": nome}))
}

/// Só as linhas úteis dos logs, gravadas em `pistas_roblox.txt` ao lado do programa.
#[tauri::command]
pub fn jogos_pistas(e: State<Estado>) -> Result<Value, String> {
    let texto = jogos::coletar_pistas(None, 40);
    let arq = e.base.join("pistas_roblox.txt");
    std::fs::write(&arq, format!("{texto}\n")).map_err(|x| format!("Não consegui salvar as pistas: {x}"))?;
    let linhas: Vec<&str> = texto.lines().collect();
    let resumo = linhas.get(1).or(linhas.first()).copied().unwrap_or("");
    Ok(json!({"arquivo": arq.display().to_string(), "resumo": resumo}))
}

fn sessoes(e: &Estado) -> Vec<Value> {
    historico::ler(&historico::arquivo(&e.base)).into_iter().map(Value::Object).collect()
}

fn nomes(e: &Estado) -> HashMap<String, String> {
    jogos::listar(&e.raiz()).into_iter().map(|j| (j.slug, j.nome)).collect()
}

#[tauri::command]
pub fn jogos_estatisticas(e: State<Estado>) -> Value {
    let nomes = nomes(&e);
    let atual = e.slug_atual();
    let mut top: Vec<(String, i64)> = vec![];
    let linhas: Vec<Value> = jogos::estatisticas(&sessoes(&e))
        .into_iter()
        .map(|mut r| {
            let slug = r["jogo"].as_str().unwrap_or("").to_string();
            if slug == atual {
                if let Some(b) = r["botoes"].as_object() {
                    top = b.iter().map(|(k, v)| (k.clone(), v.as_i64().unwrap_or(0))).collect();
                }
            }
            r["nome"] = json!(nomes.get(&slug).cloned().unwrap_or(slug));
            if let Some(o) = r.as_object_mut() {
                o.remove("botoes");
            }
            r
        })
        .collect();
    top.sort_by_key(|a| std::cmp::Reverse(a.1));
    top.truncate(6);
    json!({"linhas": linhas, "top": top})
}

#[tauri::command]
pub async fn jogos_exportar(app: AppHandle, e: State<'_, Estado>) -> Result<Option<String>, String> {
    let Some(f) = app.dialog().file().add_filter("Planilha (.csv)", &["csv"]).set_file_name("estatisticas.csv").blocking_save_file() else { return Ok(None) };
    let caminho = f.into_path().map_err(|x| x.to_string())?;
    let texto = jogos::csv_estatisticas(&sessoes(&e), &nomes(&e));
    std::fs::write(&caminho, format!("\u{feff}{texto}")).map_err(|x| x.to_string())?;
    avisar(&app, &format!("✔ Estatísticas salvas em {}", caminho.display()));
    Ok(Some(caminho.display().to_string()))
}

/// Com "Trocar de jogo sozinho" ligado, olha os logs do Roblox a cada 10 s (só com o programa parado).
pub fn vigiar(app: AppHandle) {
    std::thread::spawn(move || {
        let (mut visto, mut avisado) = (String::new(), String::new());
        loop {
            std::thread::sleep(std::time::Duration::from_secs(10));
            let e = app.state::<Estado>();
            if !config_gui::booleano(&config_gui::ler(&e.config_json()), "detectar_jogo", true) || rodando(&e) {
                continue;
            }
            let (slug, id, ids) = olhar_logs(&e);
            let novo = !id.is_empty() && id != visto;
            if !id.is_empty() {
                visto = id.clone();
            }
            match slug {
                Some(s) if novo && s != e.slug_atual() => {
                    let _ = usar_jogo(&app, &e, &s, "detectado pelos logs do Roblox");
                }
                None if !id.is_empty() && id != avisado => {
                    avisado = id.clone();
                    let quais = if ids.is_empty() { id } else { ids.join(", ") };
                    avisar(&app, &format!("ℹ Jogo novo nos logs do Roblox (ids {quais}). Cadastre em Jogos › “Cadastrar o jogo detectado”."));
                }
                _ => {}
            }
        }
    });
}
