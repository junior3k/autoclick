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
    let linhas: Vec<Value> = eventos
        .iter()
        .map(|e| {
            let (tipo, det) = descrever(e);
            let classe = match e.get("tipo").and_then(Value::as_str) {
                Some("aguardar") => "marcador",
                Some("tecla") => "tecla",
                _ => "",
            };
            json!({"t": format!("{:.2}", t_de(e)), "tipo": tipo, "det": det, "classe": classe})
        })
        .collect();
    json!({"eventos": eventos, "linhas": linhas, "duracao": duracao(eventos), "problemas": problemas(eventos)})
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
}
