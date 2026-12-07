//! Edição de gravações (porta de `interface/edicao.py`, sem tela): apagar, mexer em tempos, inserir
//! marcadores, cortar. Uma gravação é `{"eventos": [{"t": segundos, "tipo": "clique"|"arrasto"|"roda"|"tecla"|"aguardar", ...}]}`.
//! Todas as funções devolvem uma lista NOVA; o desfazer/refazer fica na tela, que guarda cópias.

use crate::py::{arredondar_n, como_f64, fmt_g, gravar_json, texto};
use serde_json::{json, Map, Value};
use std::path::Path;

pub type Evento = Value;

pub const AO_ESTOURAR: [&str; 3] = ["avisar", "parar", "pular"];

fn t_de(e: &Evento) -> f64 {
    e.get("t").and_then(como_f64).unwrap_or(0.0)
}

fn definir_t(e: &mut Evento, t: f64) {
    if let Some(o) = e.as_object_mut() {
        o.insert("t".into(), json!(arredondar_n(t, 4)));
    }
}

fn campo(e: &Evento, k: &str) -> String {
    e.get(k).map_or_else(|| "?".to_string(), |v| texto(Some(v)))
}

/// (tipo legível, detalhes) de um evento, para a lista do editor.
pub fn descrever(ev: &Evento) -> (String, String) {
    let tipo = ev.get("tipo").map_or_else(|| "?".to_string(), |v| texto(Some(v)));
    let botao = match ev.get("botao") {
        Some(b) if crate::py::verdadeiro(b) => format!(" [{}]", texto(Some(b))),
        _ => String::new(),
    };
    match tipo.as_str() {
        "clique" => {
            let lado = if ev.get("mouse").and_then(Value::as_str) == Some("direito") { "direito" } else { "esquerdo" };
            ("Clique".into(), format!("{lado} em ({}, {}){botao}", campo(ev, "x"), campo(ev, "y")))
        }
        "arrasto" => ("Arrasto".into(), format!("({}, {}) até ({}, {}){botao}", campo(ev, "x"), campo(ev, "y"), campo(ev, "x2"), campo(ev, "y2"))),
        "roda" => {
            let passos = ev.get("passos").and_then(como_f64).unwrap_or(0.0) as i64;
            let seta = if passos < 0 { "↓ para baixo" } else { "↑ para cima" };
            ("Roda".into(), format!("{seta} ×{} em ({}, {})", passos.abs(), campo(ev, "x"), campo(ev, "y")))
        }
        "tecla" => {
            let nome = ev.get("tecla").or_else(|| ev.get("vk")).map_or_else(|| "?".to_string(), |v| texto(Some(v)));
            let seta = if ev.get("estado").and_then(Value::as_str) == Some("baixo") { "↓" } else { "↑" };
            ("Tecla".into(), format!("{nome} {seta}"))
        }
        "aguardar" => {
            let verbo = if ev.get("ate").map(|v| texto(Some(v))).as_deref() == Some("sumir") { "sumir" } else { "aparecer" };
            let tempo = ev.get("timeout").and_then(como_f64).unwrap_or(30.0);
            let estourar = ev.get("ao_estourar").map_or_else(|| "avisar".to_string(), |v| texto(Some(v)));
            ("Marcador".into(), format!("esperar [{}] {verbo} (até {}s; se estourar: {estourar})", campo(ev, "botao"), fmt_g(tempo)))
        }
        outro => {
            let mut resto = ev.as_object().cloned().unwrap_or_default();
            resto.remove("t");
            resto.remove("tipo");
            let mut c = outro.chars();
            let cap = c.next().map(|p| p.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default();
            // como o json.dumps do Python: `{"a": 1, "b": 2}`
            let corpo: Vec<String> = resto.iter().map(|(k, v)| format!("{}: {v}", Value::String(k.clone()))).collect();
            (cap, format!("{{{}}}", corpo.join(", ")))
        }
    }
}

pub fn duracao(eventos: &[Evento]) -> f64 {
    eventos.iter().map(t_de).fold(0.0, f64::max)
}

fn ordenar(mut e: Vec<Evento>) -> Vec<Evento> {
    e.sort_by(|a, b| t_de(a).partial_cmp(&t_de(b)).unwrap_or(std::cmp::Ordering::Equal)); // estável: empates mantêm a ordem
    e
}

pub fn apagar(eventos: &[Evento], indices: &[usize]) -> Vec<Evento> {
    eventos.iter().enumerate().filter(|(i, _)| !indices.contains(i)).map(|(_, e)| e.clone()).collect()
}

/// Soma `delta` segundos ao tempo do evento `indice` e de todos os seguintes (negativo encurta, sem passar do
/// evento anterior). Devolve (nova lista, delta realmente aplicado).
pub fn deslocar(eventos: &[Evento], indice: usize, delta: f64) -> (Vec<Evento>, f64) {
    let mut novos = eventos.to_vec();
    if indice >= novos.len() {
        return (novos, 0.0);
    }
    let anterior = if indice > 0 { t_de(&novos[indice - 1]) } else { 0.0 };
    let aplicado = delta.max(anterior - t_de(&novos[indice]));
    for e in &mut novos[indice..] {
        let t = t_de(e) + aplicado;
        definir_t(e, t);
    }
    (novos, aplicado)
}

/// Muda o instante de UM evento (a lista é reordenada se ele ultrapassar os vizinhos).
pub fn definir_tempo(eventos: &[Evento], indice: usize, novo_t: f64) -> Vec<Evento> {
    let mut novos = eventos.to_vec();
    if let Some(e) = novos.get_mut(indice) {
        definir_t(e, novo_t.max(0.0));
    }
    ordenar(novos)
}

/// Insere, ANTES do evento `indice`, um marcador "espere o botão aparecer/sumir".
pub fn inserir_marcador(eventos: &[Evento], indice: usize, botao: &str, timeout: f64, ate: &str, ao_estourar: &str) -> Result<Vec<Evento>, String> {
    if ate != "aparecer" && ate != "sumir" {
        return Err("'ate' deve ser aparecer ou sumir".into());
    }
    if !AO_ESTOURAR.contains(&ao_estourar) {
        return Err(format!("ao_estourar deve ser {}", AO_ESTOURAR.join(", ")));
    }
    let mut novos = eventos.to_vec();
    let t = match novos.get(indice) {
        Some(e) => t_de(e),
        None => novos.last().map_or(0.0, t_de),
    };
    let pos = indice.min(novos.len());
    novos.insert(pos, json!({"t": t, "tipo": "aguardar", "botao": botao, "timeout": timeout, "ate": ate, "ao_estourar": ao_estourar}));
    Ok(novos)
}

/// Pares de teclas opostas escritos como "W↔S, A↔D, Cima↔Baixo". Cada par vale nos dois sentidos.
pub const OPOSTAS_PADRAO: &str = "W↔S, A↔D, Cima↔Baixo, Esquerda↔Direita";

pub fn parse_opostas(txt: &str) -> Vec<(String, String)> {
    txt.split([',', ';'])
        .filter_map(|par| {
            let (a, b) = par.split_once('↔').or_else(|| par.split_once('/'))?;
            let (a, b) = (a.trim(), b.trim());
            (!a.is_empty() && !b.is_empty()).then(|| (a.to_string(), b.to_string()))
        })
        .collect()
}

/// Eventos que desfazem, no jogo, o evento `indice` da lista (para o "Voltar" do passo a passo).
/// `oposta(vk)` devolve a tecla contrária (vk e nome). O segundo valor é um aviso quando não há o que fazer
/// ou quando o desfazer não é confiável (cliques).
pub fn inverso(eventos: &[Evento], indice: usize, oposta: &dyn Fn(i64) -> Option<(i64, String)>) -> Result<(Vec<Evento>, Option<String>), String> {
    let e = eventos.get(indice).ok_or("Não há evento para voltar.")?;
    let n = indice + 1;
    match texto_de(e, "tipo").unwrap_or("") {
        "tecla" => {
            let nome = texto_de(e, "tecla").unwrap_or("").to_string();
            if texto_de(e, "estado").unwrap_or("") != "cima" {
                return Ok((vec![], Some(format!("evento {n}: {nome} ↓ não tem o que desfazer (só a soltura move o personagem)."))));
            }
            let vk = e.get("vk").and_then(como_f64).unwrap_or(0.0) as i64;
            let Some(ini) = eventos[..indice].iter().rposition(|x| texto_de(x, "tipo").unwrap_or("") == "tecla" && texto_de(x, "estado").unwrap_or("") == "baixo" && x.get("vk").and_then(como_f64).unwrap_or(-1.0) as i64 == vk) else {
                return Ok((vec![], Some(format!("evento {n}: não achei quando {nome} foi apertada; nada desfeito."))));
            };
            let dur = (t_de(e) - t_de(&eventos[ini])).max(0.02);
            let Some((ovk, onome)) = oposta(vk) else {
                return Ok((vec![], Some(format!("evento {n}: {nome} não tem tecla oposta; cadastre o par em Configurações › Atalhos."))));
            };
            let mk = |t: f64, estado: &str| json!({"t": arredondar_n(t, 4), "tipo": "tecla", "tecla": onome, "vk": ovk, "estado": estado});
            Ok((vec![mk(0.0, "baixo"), mk(dur, "cima")], Some(format!("evento {n}: segurou {onome} por {} s (oposta de {nome}).", fmt_g(arredondar_n(dur, 2))))))
        }
        "roda" => {
            let passos = e.get("passos").and_then(como_f64).unwrap_or(0.0) as i64;
            let mut c = e.clone();
            if let Some(o) = c.as_object_mut() {
                o.insert("t".into(), json!(0.0));
                o.insert("passos".into(), json!(-passos));
            }
            Ok((vec![c], Some(format!("evento {n}: roda girada {} passo(s) para o outro lado.", passos.abs()))))
        }
        "clique" | "arrasto" => Ok((vec![], Some(format!("evento {n}: clique/arrasto não foi desfeito (o jogo pode ter aberto algo); ajeite à mão se precisar.")))),
        _ => Ok((vec![], Some(format!("evento {n}: nada a desfazer.")))),
    }
}

/// Descarta tudo antes do evento `indice`; o tempo recomeça em zero.
pub fn cortar_antes(eventos: &[Evento], indice: usize) -> Vec<Evento> {
    let mut resto: Vec<Evento> = eventos.get(indice..).unwrap_or(&[]).to_vec();
    let Some(primeiro) = resto.first() else { return vec![] };
    let base = t_de(primeiro);
    for e in &mut resto {
        let t = t_de(e) - base;
        definir_t(e, t);
    }
    resto
}

/// Mantém só até o evento `indice` (inclusive).
pub fn cortar_depois(eventos: &[Evento], indice: usize) -> Vec<Evento> {
    eventos.iter().take(indice + 1).cloned().collect()
}

/// Repete os eventos escolhidos logo depois do último deles (com o mesmo ritmo).
pub fn duplicar(eventos: &[Evento], indices: &[usize]) -> Vec<Evento> {
    let mut ordem: Vec<usize> = indices.iter().copied().filter(|i| *i < eventos.len()).collect();
    ordem.sort_unstable();
    ordem.dedup();
    let (Some(&primeiro), Some(&ultimo)) = (ordem.first(), ordem.last()) else { return eventos.to_vec() };
    let base = t_de(&eventos[primeiro]);
    let fim = t_de(&eventos[ultimo]);
    let folga = 0.3;
    let gasto = (t_de(&eventos[ultimo]) - base) + folga;
    let mut novos = eventos.to_vec();
    let mut depois = novos.split_off(ultimo + 1);
    for e in &mut depois {
        let t = t_de(e) + gasto;
        definir_t(e, t);
    }
    for i in &ordem {
        let mut c = eventos[*i].clone();
        let t = fim + folga + (t_de(&c) - base);
        definir_t(&mut c, t);
        novos.push(c);
    }
    novos.extend(depois);
    ordenar(novos)
}

/// Espera (s) acima da qual o editor destaca o intervalo em laranja.
pub const ESPERA_LONGA: f64 = 5.0;

/// Reordena por tempo e diz onde foi parar o evento que estava em `indice` (empates mantêm a ordem).
fn ordenar_seguindo(eventos: Vec<Evento>, indice: usize) -> (Vec<Evento>, usize) {
    let mut v: Vec<(usize, Evento)> = eventos.into_iter().enumerate().collect();
    v.sort_by(|a, b| t_de(&a.1).partial_cmp(&t_de(&b.1)).unwrap_or(std::cmp::Ordering::Equal));
    let nova = v.iter().position(|(i, _)| *i == indice).unwrap_or(0);
    (v.into_iter().map(|(_, e)| e).collect(), nova)
}

fn texto_de<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty())
}

fn inteiro_de(p: &Value, k: &str) -> Option<i64> {
    p.get(k).and_then(como_f64).filter(|n| n.is_finite()).map(|n| n.round() as i64)
}

/// Frações do ponto dentro da janela gravada (`rect` = [x, y, largura, altura]); sem janela, sem frações.
fn definir_ponto(o: &mut Map<String, Value>, sufixo: &str, x: i64, y: i64, rect: Option<[f64; 4]>) {
    o.insert(format!("x{sufixo}"), json!(x));
    o.insert(format!("y{sufixo}"), json!(y));
    match rect {
        Some(r) if r[2] > 0.0 && r[3] > 0.0 => {
            o.insert(format!("fx{sufixo}"), json!(arredondar_n((x as f64 - r[0]) / r[2], 5)));
            o.insert(format!("fy{sufixo}"), json!(arredondar_n((y as f64 - r[1]) / r[3], 5)));
        }
        _ => {
            o.remove(&format!("fx{sufixo}"));
            o.remove(&format!("fy{sufixo}"));
        }
    }
}

fn rect_de(p: &Value) -> Option<[f64; 4]> {
    let a = p.get("rect")?.as_array()?;
    if a.len() != 4 {
        return None;
    }
    let v: Vec<f64> = a.iter().filter_map(como_f64).collect();
    (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
}

fn tecla_de(p: &Value) -> Result<(i64, String), String> {
    let vk = inteiro_de(p, "vk").filter(|v| (1..=254).contains(v)).ok_or("Escolha a tecla.")?;
    let nome = texto_de(p, "tecla").map_or_else(|| format!("VK_{vk:02X}"), str::to_string);
    Ok((vk, nome))
}

/// Edita UM evento no lugar: só mexe nos campos que vieram em `p`. A lista é reordenada se o tempo mudar.
pub fn editar(eventos: &[Evento], indice: usize, p: &Value) -> Result<(Vec<Evento>, usize), String> {
    let mut novos = eventos.to_vec();
    let ev = novos.get_mut(indice).ok_or("Selecione o evento a editar.")?;
    let tipo = ev.get("tipo").and_then(Value::as_str).unwrap_or("").to_string();
    let rect = rect_de(p);
    let o = ev.as_object_mut().ok_or("evento inválido")?;
    match tipo.as_str() {
        "tecla" => {
            if p.get("vk").is_some() {
                let (vk, nome) = tecla_de(p)?;
                o.insert("vk".into(), json!(vk));
                o.insert("tecla".into(), json!(nome));
            }
            if let Some(e) = texto_de(p, "estado") {
                if e != "baixo" && e != "cima" {
                    return Err("O estado da tecla é baixo (apertar) ou cima (soltar).".into());
                }
                o.insert("estado".into(), json!(e));
            }
        }
        "clique" | "arrasto" => {
            if let Some(m) = texto_de(p, "mouse") {
                if m != "esquerdo" && m != "direito" {
                    return Err("O botão do mouse é esquerdo ou direito.".into());
                }
                o.insert("mouse".into(), json!(m));
            }
            let atual = |o: &Map<String, Value>, k: &str| o.get(k).and_then(como_f64).unwrap_or(0.0).round() as i64;
            if p.get("x").is_some() || p.get("y").is_some() {
                let (x, y) = (inteiro_de(p, "x").unwrap_or_else(|| atual(o, "x")), inteiro_de(p, "y").unwrap_or_else(|| atual(o, "y")));
                definir_ponto(o, "", x, y, rect);
            }
            if tipo == "arrasto" && (p.get("x2").is_some() || p.get("y2").is_some()) {
                let (x, y) = (inteiro_de(p, "x2").unwrap_or_else(|| atual(o, "x2")), inteiro_de(p, "y2").unwrap_or_else(|| atual(o, "y2")));
                definir_ponto(o, "2", x, y, rect);
            }
            if let Some(d) = p.get("duracao").and_then(como_f64) {
                o.insert("duracao".into(), json!(arredondar_n(d.clamp(0.0, 60.0), 3)));
            }
            if let Some(b) = p.get("botao").and_then(Value::as_str) {
                o.insert("botao".into(), if b.trim().is_empty() { Value::Null } else { json!(b.trim()) });
            }
        }
        "roda" => {
            if let Some(n) = inteiro_de(p, "passos") {
                if n == 0 || n.abs() > 1000 {
                    return Err("Os passos da roda vão de 1 a 1000 (negativo = para baixo).".into());
                }
                o.insert("passos".into(), json!(n));
            }
            if p.get("x").is_some() || p.get("y").is_some() {
                let atual = |o: &Map<String, Value>, k: &str| o.get(k).and_then(como_f64).unwrap_or(0.0).round() as i64;
                let (x, y) = (inteiro_de(p, "x").unwrap_or_else(|| atual(o, "x")), inteiro_de(p, "y").unwrap_or_else(|| atual(o, "y")));
                definir_ponto(o, "", x, y, rect);
            }
            if let Some(d) = p.get("duracao").and_then(como_f64) {
                o.insert("duracao".into(), json!(arredondar_n(d.clamp(0.0, 60.0), 3)));
            }
        }
        "aguardar" => {
            if let Some(b) = texto_de(p, "botao") {
                o.insert("botao".into(), json!(b));
            }
            if let Some(a) = texto_de(p, "ate") {
                if a != "aparecer" && a != "sumir" {
                    return Err("'ate' deve ser aparecer ou sumir".into());
                }
                o.insert("ate".into(), json!(a));
            }
            if let Some(a) = texto_de(p, "ao_estourar") {
                if !AO_ESTOURAR.contains(&a) {
                    return Err(format!("ao_estourar deve ser {}", AO_ESTOURAR.join(", ")));
                }
                o.insert("ao_estourar".into(), json!(a));
            }
            if let Some(t) = p.get("timeout").and_then(como_f64) {
                o.insert("timeout".into(), json!(t.max(1.0)));
            }
        }
        _ => {}
    }
    if let Some(t) = p.get("t").and_then(como_f64) {
        if !t.is_finite() || t < 0.0 {
            return Err("O tempo precisa ser um número maior ou igual a zero.".into());
        }
        definir_t(ev, t);
    }
    Ok(ordenar_seguindo(novos, indice))
}

/// Insere eventos novos. `tipo`: tecla | clique | roda. Devolve a lista e os índices dos eventos criados.
/// O tempo `t` (padrão: logo depois do evento `depois`, ou no fim) é o do primeiro evento criado.
pub fn inserir(eventos: &[Evento], depois: Option<usize>, p: &Value) -> Result<(Vec<Evento>, Vec<usize>), String> {
    let tipo = texto_de(p, "tipo").unwrap_or("tecla");
    let padrao_t = match depois.and_then(|i| eventos.get(i)) {
        Some(e) => t_de(e) + 0.1,
        None => duracao(eventos) + 0.5,
    };
    let t = p.get("t").and_then(como_f64).unwrap_or(padrao_t);
    if !t.is_finite() || t < 0.0 {
        return Err("O tempo precisa ser um número maior ou igual a zero.".into());
    }
    let rect = rect_de(p);
    let mut criar: Vec<Evento> = vec![];
    match tipo {
        "tecla" => {
            let (vk, nome) = tecla_de(p)?;
            let modo = texto_de(p, "modo").unwrap_or("apertar_soltar");
            let intervalo = p.get("intervalo").and_then(como_f64).unwrap_or(0.08).clamp(0.0, 60.0);
            let mk = |t: f64, estado: &str| json!({"t": arredondar_n(t, 4), "tipo": "tecla", "tecla": nome, "vk": vk, "estado": estado});
            match modo {
                "apertar_soltar" => {
                    criar.push(mk(t, "baixo"));
                    criar.push(mk(t + intervalo, "cima"));
                }
                "apertar" => criar.push(mk(t, "baixo")),
                "soltar" => criar.push(mk(t, "cima")),
                _ => return Err("O modo é apertar_soltar, apertar ou soltar.".into()),
            }
        }
        "clique" => {
            let mouse = texto_de(p, "mouse").unwrap_or("esquerdo");
            if mouse != "esquerdo" && mouse != "direito" {
                return Err("O botão do mouse é esquerdo ou direito.".into());
            }
            let (x, y) = (inteiro_de(p, "x").ok_or("Informe X e Y do clique.")?, inteiro_de(p, "y").ok_or("Informe X e Y do clique.")?);
            let mut o = Map::new();
            o.insert("t".into(), json!(arredondar_n(t, 4)));
            o.insert("tipo".into(), json!("clique"));
            o.insert("mouse".into(), json!(mouse));
            definir_ponto(&mut o, "", x, y, rect);
            definir_ponto(&mut o, "2", x, y, rect);
            o.insert("duracao".into(), json!(arredondar_n(p.get("duracao").and_then(como_f64).unwrap_or(0.08).clamp(0.0, 60.0), 3)));
            o.insert("botao".into(), texto_de(p, "botao").map_or(Value::Null, |b| json!(b)));
            criar.push(Value::Object(o));
        }
        "roda" => {
            let passos = inteiro_de(p, "passos").filter(|n| *n != 0 && n.abs() <= 1000).ok_or("Os passos da roda vão de 1 a 1000 (negativo = para baixo).")?;
            let (x, y) = (inteiro_de(p, "x").ok_or("Informe X e Y da roda.")?, inteiro_de(p, "y").ok_or("Informe X e Y da roda.")?);
            let mut o = Map::new();
            o.insert("t".into(), json!(arredondar_n(t, 4)));
            o.insert("tipo".into(), json!("roda"));
            o.insert("passos".into(), json!(passos));
            definir_ponto(&mut o, "", x, y, rect);
            o.insert("duracao".into(), json!(arredondar_n(p.get("duracao").and_then(como_f64).unwrap_or(0.0).clamp(0.0, 60.0), 3)));
            criar.push(Value::Object(o));
        }
        _ => return Err("Só dá para inserir tecla, clique ou roda (espera e marcador têm botão próprio).".into()),
    }
    let base = eventos.len();
    let mut todos = eventos.to_vec();
    todos.extend(criar);
    let n = todos.len() - base;
    // ordena seguindo os novos
    let mut v: Vec<(usize, Evento)> = todos.into_iter().enumerate().collect();
    v.sort_by(|a, b| t_de(&a.1).partial_cmp(&t_de(&b.1)).unwrap_or(std::cmp::Ordering::Equal));
    let novos_idx: Vec<usize> = v.iter().enumerate().filter(|(_, (i, _))| *i >= base).map(|(pos, _)| pos).collect();
    debug_assert_eq!(novos_idx.len(), n);
    Ok((v.into_iter().map(|(_, e)| e).collect(), novos_idx))
}

/// Define o intervalo ENTRE o evento `indice` e o anterior (o primeiro conta desde o início). Com `deslocar`,
/// os eventos seguintes acompanham (mesmo ritmo); sem ele, só este evento muda de lugar.
pub fn definir_espera(eventos: &[Evento], indice: usize, gap: f64, deslocar: bool) -> Result<(Vec<Evento>, usize), String> {
    if indice >= eventos.len() {
        return Err("Selecione o evento.".into());
    }
    if !gap.is_finite() || gap < 0.0 {
        return Err("A espera precisa ser um número maior ou igual a zero.".into());
    }
    let anterior = if indice > 0 { t_de(&eventos[indice - 1]) } else { 0.0 };
    let alvo = anterior + gap;
    if deslocar {
        let delta = alvo - t_de(&eventos[indice]);
        let mut novos = eventos.to_vec();
        for e in &mut novos[indice..] {
            let t = (t_de(e) + delta).max(0.0);
            definir_t(e, t);
        }
        Ok((novos, indice))
    } else {
        let mut novos = eventos.to_vec();
        definir_t(&mut novos[indice], alvo);
        Ok(ordenar_seguindo(novos, indice))
    }
}

/// Todo intervalo maior que `acima` segundos passa a durar `para` segundos; o resto acompanha.
/// Devolve a lista, quantas esperas foram encurtadas e quantos segundos sobraram.
pub fn encurtar_esperas(eventos: &[Evento], acima: f64, para: f64) -> (Vec<Evento>, usize, f64) {
    let mut novos = eventos.to_vec();
    let (mut n, mut ganho, mut t_ant_antigo, mut t_ant_novo) = (0usize, 0.0_f64, 0.0_f64, 0.0_f64);
    for e in &mut novos {
        let t_antigo = t_de(e);
        let gap = t_antigo - t_ant_antigo;
        let novo_gap = if gap > acima {
            n += 1;
            ganho += gap - para;
            para.min(gap)
        } else {
            gap
        };
        let t_novo = t_ant_novo + novo_gap;
        definir_t(e, t_novo);
        t_ant_antigo = t_antigo;
        t_ant_novo = t_novo;
    }
    (novos, n, ganho.max(0.0))
}

/// Avisos sobre a gravação editada (tecla apertada sem soltar, marcador sem botão...).
pub fn problemas(eventos: &[Evento]) -> Vec<String> {
    let mut out = Vec::new();
    let mut presas: Vec<(String, i64)> = Vec::new(); // ordem de chegada, como o dict do Python
    for (i, e) in eventos.iter().enumerate() {
        let tipo = e.get("tipo").and_then(Value::as_str);
        if tipo == Some("tecla") {
            let vk = texto(e.get("vk"));
            let passo = if e.get("estado").and_then(Value::as_str) == Some("baixo") { 1 } else { -1 };
            match presas.iter_mut().find(|(k, _)| *k == vk) {
                Some((_, n)) => *n += passo,
                None => presas.push((vk, passo)),
            }
        }
        if tipo == Some("aguardar") && !e.get("botao").is_some_and(crate::py::verdadeiro) {
            out.push(format!("evento {}: o marcador não tem botão", i + 1));
        }
    }
    for (vk, n) in presas {
        if n > 0 {
            out.push(format!("a tecla {vk} é apertada e nunca solta"));
        } else if n < 0 {
            out.push(format!("a tecla {vk} é solta sem ter sido apertada"));
        }
    }
    out
}

/// Lê a gravação: (dados do arquivo, eventos).
pub fn carregar(arq: &Path) -> Result<(Map<String, Value>, Vec<Evento>), String> {
    let texto = std::fs::read_to_string(arq).map_err(|e| format!("não consegui ler {}: {e}", arq.display()))?;
    let v: Value = serde_json::from_str(&texto).map_err(|e| format!("o arquivo não é um JSON válido: {e}"))?;
    let Value::Object(d) = v else { return Err("arquivo sem lista de eventos (não é uma gravação)".into()) };
    let Some(Value::Array(ev)) = d.get("eventos") else { return Err("arquivo sem lista de eventos (não é uma gravação)".into()) };
    let eventos = ev.iter().filter(|e| e.is_object()).cloned().collect();
    Ok((d, eventos))
}

/// Grava a gravação editada. Antes guarda o original em `NOME.bak.json`. `cauda` (espera final) só é mexida se vier.
/// Devolve o caminho da cópia de segurança, se criada.
pub fn salvar(arq: &Path, eventos: &[Evento], cauda: Option<f64>) -> Result<Option<String>, String> {
    let (mut dados, _) = carregar(arq)?;
    let bak = crate::scripts::copia_de_seguranca(arq).map(|p| p.display().to_string());
    dados.insert("eventos".into(), Value::Array(ordenar(eventos.to_vec())));
    dados.insert("editado".into(), json!(true));
    if let Some(c) = cauda {
        dados.insert("cauda".into(), json!(arredondar_n(c.max(0.0), 3)));
    }
    gravar_json(arq, &Value::Object(dados)).map_err(|e| format!("não consegui salvar: {e}"))?;
    Ok(bak)
}

/// O que a tela mostra: uma linha por evento, a duração e os avisos.
pub fn vista(eventos: &[Evento]) -> Value {
    let mut anterior = 0.0_f64;
    let linhas: Vec<Value> = eventos
        .iter()
        .map(|e| {
            let (tipo, det) = descrever(e);
            let gap = (t_de(e) - anterior).max(0.0);
            anterior = t_de(e);
            let classe = match e.get("tipo").and_then(Value::as_str) {
                Some("aguardar") => "marcador",
                Some("tecla") => "tecla",
                _ => "",
            };
            json!({"t": format!("{:.2}", t_de(e)), "espera": format!("{gap:.2}"), "longa": gap > ESPERA_LONGA, "tipo": tipo, "det": det, "classe": classe})
        })
        .collect();
    json!({"eventos": eventos, "linhas": linhas, "duracao": duracao(eventos), "problemas": problemas(eventos),
          "longas": linhas.iter().filter(|l| l["longa"] == true).count()})
}

pub struct Resultado {
    pub eventos: Vec<Evento>,
    pub selecao: Vec<usize>,
    pub aviso: Option<String>,
}

fn num(p: &Value, k: &str) -> Result<f64, String> {
    p.get(k).and_then(como_f64).ok_or_else(|| "Digite um número (ex.: 2,5).".to_string())
}

/// Uma operação da barra do editor. `indices` são os eventos marcados (em ordem crescente).
pub fn operar(op: &str, eventos: &[Evento], indices: &[usize], p: &Value) -> Result<Resultado, String> {
    let mut idx: Vec<usize> = indices.iter().copied().filter(|i| *i < eventos.len()).collect();
    idx.sort_unstable();
    idx.dedup();
    let primeiro = idx.first().copied();
    let r = |eventos: Vec<Evento>, selecao: Vec<usize>| Ok(Resultado { eventos, selecao, aviso: None });
    match op {
        "ver" => r(eventos.to_vec(), idx),
        "apagar" => match primeiro {
            Some(m) => r(apagar(eventos, &idx), vec![m]),
            None => Err("Marque os eventos a apagar.".into()),
        },
        "duplicar" => {
            if idx.is_empty() {
                return Err("Marque os eventos a duplicar.".into());
            }
            r(duplicar(eventos, &idx), vec![])
        }
        "espera" => {
            let i = primeiro.ok_or("Selecione o evento ANTES do qual a espera entra.")?;
            let v = num(p, "valor")?;
            let (novos, ap) = deslocar(eventos, i, v);
            let aviso = ((ap - v).abs() > 1e-6).then(|| format!("Encurtei só {}s (não dá para passar do evento anterior).", fmt_g(ap.abs())));
            Ok(Resultado { eventos: novos, selecao: vec![i], aviso })
        }
        "ajustar" => {
            let i = primeiro.ok_or("Selecione o evento a ajustar.")?;
            r(definir_tempo(eventos, i, num(p, "valor")?), vec![i])
        }
        "marcador" => {
            let botao = p.get("botao").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if botao.is_empty() {
                return Err("Escolha o botão a verificar.".into());
            }
            let tempo = num(p, "timeout").map_err(|_| "O tempo máximo precisa ser um número.".to_string())?.max(1.0);
            let ate = p.get("ate").and_then(Value::as_str).unwrap_or("aparecer");
            let estourar = p.get("ao_estourar").and_then(Value::as_str).unwrap_or("avisar");
            let pos = primeiro.unwrap_or(eventos.len());
            r(inserir_marcador(eventos, pos, &botao, tempo, ate, estourar)?, vec![pos])
        }
        "editar" => {
            let i = primeiro.ok_or("Selecione o evento a editar.")?;
            let (novos, onde) = editar(eventos, i, p)?;
            r(novos, vec![onde])
        }
        "inserir" => {
            let (novos, criados) = inserir(eventos, primeiro.map(|_| idx[idx.len() - 1]), p)?;
            r(novos, criados)
        }
        "espera_antes" => {
            let i = primeiro.ok_or("Selecione o evento.")?;
            let v = num(p, "valor")?;
            let deslocar = p.get("deslocar").and_then(Value::as_bool).unwrap_or(true);
            let (novos, onde) = definir_espera(eventos, i, v, deslocar)?;
            r(novos, vec![onde])
        }
        "encurtar_esperas" => {
            let acima = p.get("acima").and_then(como_f64).unwrap_or(ESPERA_LONGA).max(0.0);
            let para = p.get("para").and_then(como_f64).unwrap_or(1.0).max(0.0);
            if para >= acima {
                return Err("O novo valor precisa ser menor que o limite.".into());
            }
            let (novos, n, ganho) = encurtar_esperas(eventos, acima, para);
            if n == 0 {
                return Err(format!("Não há esperas acima de {} s.", fmt_g(acima)));
            }
            Ok(Resultado { eventos: novos, selecao: idx, aviso: Some(format!("{n} espera(s) encurtada(s); o script ficou {} s mais curto.", fmt_g(arredondar_n(ganho, 2)))) })
        }
        "cortar_antes" => match primeiro {
            Some(i) if i > 0 => r(cortar_antes(eventos, i), vec![0]),
            _ => Err("Selecione um evento que não seja o primeiro.".into()),
        },
        "cortar_depois" => match idx.last() {
            Some(&u) if u + 1 < eventos.len() => r(cortar_depois(eventos, u), vec![]),
            _ => Err("Selecione um evento que não seja o último.".into()),
        },
        outro => Err(format!("operação desconhecida: {outro}")),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ev() -> Vec<Evento> {
        vec![
            json!({"t": 0.0, "tipo": "clique", "x": 10, "y": 20, "mouse": "esquerdo"}),
            json!({"t": 1.0, "tipo": "tecla", "tecla": "e", "vk": 69, "estado": "baixo"}),
            json!({"t": 1.5, "tipo": "tecla", "tecla": "e", "vk": 69, "estado": "cima"}),
            json!({"t": 3.0, "tipo": "arrasto", "x": 1, "y": 2, "x2": 3, "y2": 4, "botao": "torre"}),
        ]
    }
    fn ts(e: &[Evento]) -> Vec<f64> {
        e.iter().map(t_de).collect()
    }

    #[test]
    fn descreve_como_o_python() {
        let e = ev();
        assert_eq!(descrever(&e[0]), ("Clique".into(), "esquerdo em (10, 20)".into()));
        assert_eq!(descrever(&e[1]), ("Tecla".into(), "e ↓".into()));
        assert_eq!(descrever(&e[3]), ("Arrasto".into(), "(1, 2) até (3, 4) [torre]".into()));
        let m = json!({"t": 0, "tipo": "aguardar", "botao": "maximo", "timeout": 30.0, "ao_estourar": "parar"});
        assert_eq!(descrever(&m), ("Marcador".into(), "esperar [maximo] aparecer (até 30s; se estourar: parar)".into()));
        assert_eq!(descrever(&json!({"t": 1, "tipo": "estranho", "a": 1})), ("Estranho".into(), "{\"a\": 1}".into()));
        assert_eq!(descrever(&json!({"tipo": "clique"})).1, "esquerdo em (?, ?)");
    }

    #[test]
    fn apagar_e_cortar() {
        let e = ev();
        assert_eq!(ts(&apagar(&e, &[1, 2])), vec![0.0, 3.0]);
        assert_eq!(ts(&cortar_antes(&e, 1)), vec![0.0, 0.5, 2.0]);
        assert_eq!(ts(&cortar_depois(&e, 1)), vec![0.0, 1.0]);
        assert!(cortar_antes(&e, 9).is_empty());
    }

    #[test]
    fn deslocar_insere_ou_encurta_sem_passar_do_anterior() {
        let e = ev();
        let (n, ap) = deslocar(&e, 1, 2.0);
        assert_eq!((ts(&n), ap), (vec![0.0, 3.0, 3.5, 5.0], 2.0));
        let (n, ap) = deslocar(&e, 3, -10.0);
        assert_eq!((ts(&n), ap), (vec![0.0, 1.0, 1.5, 1.5], -1.5));
    }

    #[test]
    fn definir_tempo_reordena() {
        let n = definir_tempo(&ev(), 0, 2.0);
        assert_eq!(ts(&n), vec![1.0, 1.5, 2.0, 3.0]);
        assert_eq!(t_de(&definir_tempo(&ev(), 1, -5.0)[0]), 0.0);
    }

    #[test]
    fn marcador_entra_antes_do_evento() {
        let n = inserir_marcador(&ev(), 1, "maximo", 20.0, "sumir", "pular").unwrap();
        assert_eq!(n.len(), 5);
        assert_eq!(n[1]["tipo"], "aguardar");
        assert_eq!(t_de(&n[1]), 1.0);
        let fim = inserir_marcador(&ev(), 99, "x", 5.0, "aparecer", "avisar").unwrap();
        assert_eq!((fim.len(), t_de(&fim[4])), (5, 3.0));
        assert!(inserir_marcador(&ev(), 0, "x", 5.0, "nunca", "avisar").is_err());
        assert!(inserir_marcador(&ev(), 0, "x", 5.0, "aparecer", "talvez").is_err());
    }

    #[test]
    fn duplicar_repete_depois_com_o_mesmo_ritmo() {
        let n = duplicar(&ev(), &[1, 2]);
        assert_eq!(ts(&n), vec![0.0, 1.0, 1.5, 1.8, 2.3, 3.8]);
        assert_eq!(n[3]["estado"], "baixo");
        assert_eq!(n[5]["tipo"], "arrasto");
        assert_eq!(duplicar(&ev(), &[]), ev());
    }

    #[test]
    fn problemas_de_tecla_presa_e_marcador_sem_botao() {
        assert!(problemas(&ev()).is_empty());
        let mut e = ev();
        e.remove(2);
        e.push(json!({"t": 4, "tipo": "aguardar"}));
        assert_eq!(problemas(&e), vec!["evento 4: o marcador não tem botão".to_string(), "a tecla 69 é apertada e nunca solta".to_string()]);
        let solta = vec![json!({"t": 0, "tipo": "tecla", "vk": 13, "estado": "cima"})];
        assert_eq!(problemas(&solta), vec!["a tecla 13 é solta sem ter sido apertada".to_string()]);
    }

    #[test]
    fn operacoes_da_barra() {
        let e = ev();
        assert!(operar("apagar", &e, &[], &json!({})).is_err());
        let r = operar("apagar", &e, &[2, 1], &json!({})).unwrap();
        assert_eq!((r.eventos.len(), r.selecao), (2, vec![1]));
        let r = operar("espera", &e, &[3], &json!({"valor": -10})).unwrap();
        assert_eq!(r.aviso.as_deref(), Some("Encurtei só 1.5s (não dá para passar do evento anterior)."));
        assert!(operar("espera", &e, &[3], &json!({"valor": "x"})).is_err());
        assert!(operar("cortar_antes", &e, &[0], &json!({})).is_err());
        assert!(operar("cortar_depois", &e, &[3], &json!({})).is_err());
        assert_eq!(operar("cortar_depois", &e, &[1], &json!({})).unwrap().eventos.len(), 2);
        let m = operar("marcador", &e, &[], &json!({"botao": " b ", "timeout": 0.2})).unwrap();
        assert_eq!((m.eventos.len(), m.selecao, t_de(&m.eventos[4]), m.eventos[4]["timeout"].as_f64()), (5, vec![4], 3.0, Some(1.0)));
        assert!(operar("marcador", &e, &[], &json!({"botao": ""})).is_err());
    }

    #[test]
    fn salvar_guarda_o_original_e_marca_como_editado() {
        let pasta = std::env::temp_dir().join(format!("ac_edicao_{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let arq = pasta.join("coleta.json");
        std::fs::write(&arq, r#"{"eventos":[{"t":2,"tipo":"clique","x":1,"y":1},{"t":0,"tipo":"clique","x":2,"y":2}],"janela":"Roblox","cauda":1.5}"#).unwrap();
        let (d, e) = carregar(&arq).unwrap();
        assert_eq!((e.len(), d["janela"].as_str()), (2, Some("Roblox")));
        let bak = salvar(&arq, &e, Some(1.23456)).unwrap().unwrap();
        assert!(Path::new(&bak).is_file());
        let (d2, e2) = carregar(&arq).unwrap();
        assert_eq!((ts(&e2), d2["cauda"].as_f64(), d2["editado"].as_bool(), d2["janela"].as_str()), (vec![0.0, 2.0], Some(1.235), Some(true), Some("Roblox")));
        salvar(&arq, &e2, None).unwrap();
        assert_eq!(carregar(&arq).unwrap().0["cauda"].as_f64(), Some(1.235));
        std::fs::write(&arq, "[1,2]").unwrap();
        assert!(carregar(&arq).is_err());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    fn gravacao() -> Vec<Evento> {
        vec![
            json!({"t": 0.5, "tipo": "clique", "mouse": "esquerdo", "x": 300, "y": 200, "x2": 300, "y2": 200, "fx": 0.25, "fy": 0.2, "duracao": 0.08, "botao": "jogar"}),
            json!({"t": 1.3, "tipo": "tecla", "tecla": "E", "vk": 69, "estado": "baixo"}),
            json!({"t": 1.4, "tipo": "tecla", "tecla": "E", "vk": 69, "estado": "cima"}),
            json!({"t": 48.9, "tipo": "tecla", "tecla": "W", "vk": 87, "estado": "baixo"}),
            json!({"t": 49.0, "tipo": "tecla", "tecla": "W", "vk": 87, "estado": "cima"}),
        ]
    }

    #[test]
    fn editar_a_tecla_existente_nao_cria_outra() {
        let ev = gravacao();
        let (novos, onde) = editar(&ev, 1, &json!({"vk": 81, "tecla": "Q"})).unwrap();
        assert_eq!(novos.len(), ev.len());
        assert_eq!(onde, 1);
        assert_eq!(novos[1]["tecla"], "Q");
        assert_eq!(novos[1]["vk"], 81);
        assert_eq!(novos[1]["estado"], "baixo");
        assert_eq!(novos[1]["t"], 1.3); // o tempo não mudou
        assert_eq!(novos[2], ev[2]);
    }

    #[test]
    fn editar_o_tempo_reordena_e_a_selecao_acompanha() {
        let ev = gravacao();
        let (novos, onde) = editar(&ev, 1, &json!({"t": 48.95})).unwrap();
        assert_eq!(novos.len(), 5);
        assert_eq!(onde, 3); // passou do E↑ (1,4) e do W↓ (48,9)
        assert_eq!(novos[3]["tecla"], "E");
        assert!(ts(&novos).windows(2).all(|w| w[0] <= w[1]));
        assert!(editar(&ev, 1, &json!({"estado": "meio"})).is_err());
        assert!(editar(&ev, 1, &json!({"t": -1})).is_err());
        assert!(editar(&ev, 9, &json!({})).is_err());
    }

    #[test]
    fn editar_clique_recalcula_a_fracao_da_janela() {
        let ev = gravacao();
        let (novos, _) = editar(&ev, 0, &json!({"x": 500, "y": 300, "rect": [100, 100, 800, 400], "mouse": "direito"})).unwrap();
        assert_eq!((novos[0]["x"].as_i64(), novos[0]["y"].as_i64()), (Some(500), Some(300)));
        assert_eq!(novos[0]["fx"], 0.5);
        assert_eq!(novos[0]["fy"], 0.5);
        assert_eq!(novos[0]["mouse"], "direito");
        // sem a janela, a fração antiga sai (senão a reprodução usaria o ponto velho)
        let (sem, _) = editar(&ev, 0, &json!({"x": 10})).unwrap();
        assert!(sem[0].get("fx").is_none() && sem[0].get("fy").is_none());
        assert_eq!(sem[0]["y"], 200);
    }

    #[test]
    fn inserir_tecla_apertar_e_soltar_logo_depois_do_selecionado() {
        let ev = gravacao();
        let (novos, criados) = inserir(&ev, Some(0), &json!({"tipo": "tecla", "vk": 32, "tecla": "Espaço", "intervalo": 0.2})).unwrap();
        assert_eq!(novos.len(), 7);
        assert_eq!(criados, vec![1, 2]);
        assert_eq!((novos[1]["estado"].as_str(), novos[2]["estado"].as_str()), (Some("baixo"), Some("cima")));
        assert_eq!(novos[1]["t"], 0.6);
        assert_eq!(novos[2]["t"], 0.8);
        let (fim, c) = inserir(&ev, None, &json!({"tipo": "tecla", "vk": 32, "modo": "soltar"})).unwrap();
        assert_eq!((fim.len(), c), (6, vec![5]));
        assert_eq!(fim[5]["t"], 49.5);
        assert!(inserir(&ev, None, &json!({"tipo": "tecla"})).is_err());
        assert!(inserir(&ev, None, &json!({"tipo": "roda", "passos": 0, "x": 1, "y": 1})).is_err());
        let (r, _) = inserir(&ev, Some(0), &json!({"tipo": "roda", "passos": -3, "x": 10, "y": 20, "t": 0.9})).unwrap();
        assert_eq!(r[1]["tipo"], "roda");
    }

    #[test]
    fn espera_antes_com_e_sem_deslocar() {
        let ev = gravacao();
        // a espera antes do W↓ (47,6 s) vira 1 s; o W↑ acompanha
        let (n, i) = definir_espera(&ev, 3, 1.0, true).unwrap();
        assert_eq!(i, 3);
        assert_eq!(ts(&n), vec![0.5, 1.3, 1.4, 2.4, 2.5]);
        // sem deslocar: só o W↓ muda e o W↑ (49,0) passa a vir antes dele? não: 1,4 + 1 = 2,4 < 49
        let (m, i2) = definir_espera(&ev, 3, 1.0, false).unwrap();
        assert_eq!((ts(&m), i2), (vec![0.5, 1.3, 1.4, 2.4, 49.0], 3));
        let (p, _) = definir_espera(&ev, 0, 0.0, true).unwrap();
        assert_eq!(p[0]["t"], 0.0);
        assert!(definir_espera(&ev, 0, -1.0, true).is_err());
    }

    #[test]
    fn encurtar_esperas_longas() {
        let ev = gravacao();
        let (n, qtos, ganho) = encurtar_esperas(&ev, 5.0, 1.0);
        assert_eq!(qtos, 1);
        assert!((ganho - 46.5).abs() < 1e-6, "{ganho}");
        assert_eq!(ts(&n), vec![0.5, 1.3, 1.4, 2.4, 2.5]);
        let r = operar("encurtar_esperas", &ev, &[], &json!({"acima": 5, "para": 1})).unwrap();
        assert!(r.aviso.unwrap().contains("1 espera(s)"));
        assert!(operar("encurtar_esperas", &ev, &[], &json!({"acima": 100, "para": 1})).is_err());
        assert!(operar("encurtar_esperas", &ev, &[], &json!({"acima": 1, "para": 2})).is_err());
    }

    #[test]
    fn vista_mostra_a_espera_e_destaca_as_longas() {
        let v = vista(&gravacao());
        let l = v["linhas"].as_array().unwrap();
        assert_eq!(l[0]["espera"], "0.50");
        assert_eq!(l[3]["espera"], "47.50");
        assert_eq!((l[2]["longa"].as_bool(), l[3]["longa"].as_bool()), (Some(false), Some(true)));
        assert_eq!(v["longas"], 1);
    }

    #[test]
    fn operar_editar_e_inserir_pela_barra() {
        let ev = gravacao();
        let r = operar("editar", &ev, &[2], &json!({"estado": "baixo"})).unwrap();
        assert_eq!(r.eventos[2]["estado"], "baixo");
        assert_eq!(r.eventos.len(), 5);
        let r = operar("inserir", &ev, &[4], &json!({"tipo": "tecla", "vk": 69, "tecla": "E"})).unwrap();
        assert_eq!((r.eventos.len(), r.selecao.clone()), (7, vec![5, 6]));
        let r = operar("espera_antes", &ev, &[3], &json!({"valor": 2.0, "deslocar": true})).unwrap();
        assert_eq!(ts(&r.eventos)[3], 3.4);
    }

    #[test]
    fn voltar_segura_a_tecla_oposta_pelo_mesmo_tempo() {
        let ev = vec![
            json!({"t": 0.0, "tipo": "tecla", "tecla": "W", "vk": 87, "estado": "baixo"}),
            json!({"t": 0.8, "tipo": "tecla", "tecla": "W", "vk": 87, "estado": "cima"}),
        ];
        let op = |vk: i64| (vk == 87).then(|| (83, "S".to_string()));
        let (v, aviso) = inverso(&ev, 1, &op).unwrap();
        assert_eq!((v[0]["vk"].as_i64(), v[0]["estado"].as_str(), v[1]["t"].as_f64(), v[1]["estado"].as_str()), (Some(83), Some("baixo"), Some(0.8), Some("cima")));
        assert!(aviso.unwrap().contains("segurou S"));
        assert!(inverso(&ev, 0, &op).unwrap().0.is_empty());
        let (v, a) = inverso(&ev, 1, &|_| None).unwrap();
        assert!(v.is_empty() && a.unwrap().contains("oposta"));
    }

    #[test]
    fn voltar_inverte_a_roda_e_avisa_nos_cliques() {
        let ev = vec![json!({"t": 1.0, "tipo": "roda", "passos": -3, "x": 5, "y": 6}), json!({"t": 2.0, "tipo": "clique", "x": 1, "y": 2})];
        let (v, _) = inverso(&ev, 0, &|_| None).unwrap();
        assert_eq!((v[0]["passos"].as_i64(), v[0]["t"].as_f64()), (Some(3), Some(0.0)));
        let (v, a) = inverso(&ev, 1, &|_| None).unwrap();
        assert!(v.is_empty() && a.unwrap().contains("não foi desfeito"));
        assert!(inverso(&ev, 9, &|_| None).is_err());
    }

    #[test]
    fn opostas_lidas_do_texto() {
        let p = parse_opostas("W↔S, A↔D;  Cima ↔ Baixo, lixo");
        assert_eq!(p, vec![("W".into(), "S".into()), ("A".into(), "D".into()), ("Cima".into(), "Baixo".into())]);
    }
}
