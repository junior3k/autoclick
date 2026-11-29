//! Compara o Rust com o Python: `tests/golden/core.json` é gerado por `tools/golden_core.py`.

use autoclick_core::regras::{self, Escolhedor, Hit, Regra, Regras};
use autoclick_core::rotina::{self, Ambiente, Executor, Resultado, Rot};
use autoclick_core::{jogos, py};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;

fn golden() -> Value {
    serde_json::from_str(include_str!("golden/core.json")).expect("core.json")
}

fn rot_de(v: &Value) -> Rot {
    v.as_object().cloned().unwrap()
}

fn duracoes(v: &Value) -> BTreeMap<String, f64> {
    v.as_object().unwrap().iter().map(|(k, x)| (k.clone(), x.as_f64().unwrap())).collect()
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

// ---------------------------------------------------------------- rotina

#[test]
fn rotina_nome_valido() {
    for c in golden()["rotina"]["nome_valido"].as_array().unwrap() {
        assert_eq!(rotina::nome_valido(c[0].as_str().unwrap()), c[1].as_str().unwrap(), "{c}");
    }
}

#[test]
fn rotina_validar() {
    for c in golden()["rotina"]["validar"].as_array().unwrap() {
        let rot = rot_de(&c["rot"]);
        let scripts: Option<HashSet<String>> =
            c["scripts"].as_array().map(|a| a.iter().map(|s| s.as_str().unwrap().to_string()).collect());
        let esperado: Vec<&str> = c["saida"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        assert_eq!(rotina::validar(&rot, scripts.as_ref()), esperado, "{}", c["rot"]);
    }
}

#[test]
fn rotina_descrever() {
    for c in golden()["rotina"]["descrever"].as_array().unwrap() {
        assert_eq!(rotina::descrever(c["item"].as_object().unwrap()), c["saida"].as_str().unwrap());
    }
}

#[test]
fn rotina_simular() {
    for c in golden()["rotina"]["simular"].as_array().unwrap() {
        let r = rotina::simular(&rot_de(&c["rot"]), &duracoes(&c["duracoes"]), c["limite"].as_f64().unwrap(), c["max_linhas"].as_u64().unwrap() as usize);
        let esp = c["saida"].as_array().unwrap();
        assert_eq!(r.len(), esp.len(), "{} {}", c["nome"], c["limite"]);
        for (a, b) in r.iter().zip(esp) {
            assert!(perto(a.0, b[0].as_f64().unwrap()), "tempo {} vs {} ({})", a.0, b[0], c["nome"]);
            assert_eq!(a.1, b[1].as_str().unwrap(), "{}", c["nome"]);
        }
    }
}

/// Ambiente com relógio falso, igual ao do gerador em Python.
struct Falso<'a> {
    t: f64,
    esp: &'a Value,
    chamadas: HashMap<String, usize>,
    log: Vec<String>,
    avisos: Vec<(String, String)>,
    ini: Vec<u32>,
    fim: Vec<u32>,
}

impl Ambiente for Falso<'_> {
    fn rodar(&mut self, nome: &str) -> Resultado {
        self.t += self.esp["duracoes"].get(nome).and_then(Value::as_f64).unwrap_or(1.0);
        match self.esp["resultado"].get(nome).and_then(Value::as_str).unwrap_or("ok") {
            "ok" => Resultado::Ok,
            "interrompida" => Resultado::Interrompida,
            _ => Resultado::Falhou,
        }
    }
    fn esperar_botao(&mut self, botao: &str, timeout: f64, _ate: &str) -> Option<bool> {
        let vazio = vec![json!(true)];
        let seq = self.esp["botoes"].get(botao).and_then(Value::as_array).unwrap_or(&vazio);
        let i = *self.chamadas.entry(botao.to_string()).and_modify(|n| *n += 1).or_insert(0);
        // o Python incrementa depois de ler: a primeira chamada lê o índice 0
        let i = if i == 0 && !self.chamadas.is_empty() { 0 } else { i };
        let r = &seq[i.min(seq.len() - 1)];
        let ok = !r.is_null() && r.as_bool().unwrap_or(false);
        self.t += if ok { 0.5 } else { timeout };
        if r.is_null() { None } else { Some(r.as_bool().unwrap()) }
    }
    fn abortou(&mut self) -> bool {
        self.esp["abortar_em"].as_f64().is_some_and(|a| self.t - 1000.0 >= a)
    }
    fn avisar(&mut self, m: &str, t: &str) {
        self.avisos.push((m.into(), t.into()));
    }
    fn agora(&mut self) -> f64 {
        self.t
    }
    fn dormir(&mut self, s: f64) {
        self.t += s;
    }
    fn inicio_de_volta(&mut self, n: u32) {
        self.ini.push(n);
    }
    fn fim_de_volta(&mut self, n: u32) {
        self.fim.push(n);
    }
    fn log(&mut self, t: &str) {
        self.log.push(t.into());
    }
}

#[test]
fn rotina_executor() {
    for (n, c) in golden()["rotina"]["executor"].as_array().unwrap().iter().enumerate() {
        let esp = &c["cenario"];
        let rot = rot_de(&esp["rot"]);
        let mut amb = Falso { t: 1000.0, esp, chamadas: HashMap::new(), log: vec![], avisos: vec![], ini: vec![], fim: vec![] };
        let (res, exec) = {
            let mut ex = Executor::novo(&rot, &mut amb);
            let r = ex.executar();
            (r, ex.execucoes.clone())
        };
        assert_eq!(res.como_texto(), c["resultado"].as_str().unwrap(), "cenário {n}");
        let lista = |k: &str| -> Vec<String> { c[k].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect() };
        assert_eq!(exec, lista("execucoes"), "execucoes {n}");
        assert_eq!(amb.log, lista("log"), "log {n}");
        let avisos: Vec<(String, String)> =
            c["avisos"].as_array().unwrap().iter().map(|a| (a[0].as_str().unwrap().into(), a[1].as_str().unwrap().into())).collect();
        assert_eq!(amb.avisos, avisos, "avisos {n}");
        let nums = |k: &str| -> Vec<u32> { c[k].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect() };
        assert_eq!(amb.ini, nums("voltas_ini"));
        assert_eq!(amb.fim, nums("voltas_fim"));
        assert!(perto(amb.t - 1000.0, c["fim"].as_f64().unwrap()), "fim {n}: {} vs {}", amb.t - 1000.0, c["fim"]);
    }
}

#[test]
fn rotina_arquivos() {
    let g = &golden()["rotina"]["arquivos"];
    let d = std::env::temp_dir().join(format!("ac_core_rot_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("gravacoes")).unwrap();
    let arq = d.join("rotina.json");
    rotina::salvar(&arq, &rot_de(&g["rot"])).unwrap();
    // o texto salvo é idêntico, byte a byte, ao do Python
    assert_eq!(fs::read_to_string(&arq).unwrap(), g["texto_salvo"].as_str().unwrap());
    fs::write(d.join("gravacao.json"), "[]").unwrap();
    for n in ["plantar", "colher", "x.bak"] {
        fs::write(d.join("gravacoes").join(format!("{n}.json")), "[]").unwrap();
    }
    let mut nomes: Vec<String> = rotina::listar_scripts(&arq).into_iter().map(|(n, _)| n).collect();
    nomes.sort();
    let esp: Vec<&str> = g["listar"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
    assert_eq!(nomes, esp);
    assert_eq!(rotina::usa_script(&arq, "plantar"), g["usa_plantar"].as_bool().unwrap());
    assert_eq!(rotina::usa_script(&arq, "colher"), g["usa_colher"].as_bool().unwrap());
    assert_eq!(rotina::renomear_em(&arq, "plantar", "plantio"), g["renomear_mudou"].as_bool().unwrap());
    assert_eq!(fs::read_to_string(&arq).unwrap(), g["depois_renomear"].as_str().unwrap());
    assert_eq!(Value::Object(rotina::ler(&d.join("nao.json"))), g["ler_inexistente"]);
    fs::write(d.join("ruim.json"), "{nao é json").unwrap();
    assert_eq!(Value::Object(rotina::ler(&d.join("ruim.json"))), g["ler_ruim"]);
    let _ = fs::remove_dir_all(&d);
}

// ---------------------------------------------------------------- regras

fn regra_json(r: &Regra) -> Value {
    serde_json::to_value(r).unwrap()
}

fn escreve(nome: &str, txt: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ac_core_reg_{}_{nome}", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    let p = d.join("botoes.json");
    fs::write(&p, txt).unwrap();
    p
}

#[test]
fn regras_ok() {
    for (nome, c) in golden()["regras"]["ok"].as_object().unwrap() {
        let p = escreve(nome, &c["entrada"].to_string());
        let r = regras::regras_do_arquivo(&p).unwrap();
        let saida: Map<String, Value> = r.iter().map(|(k, v)| (k.clone(), regra_json(v))).collect();
        assert_eq!(Value::Object(saida), c["saida"], "{nome}");
    }
}

#[test]
fn regras_erros_iguais_ao_python() {
    for (nome, c) in golden()["regras"]["erro"].as_object().unwrap() {
        let txt = match &c["entrada"] {
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        let p = escreve(&format!("e_{nome}"), &txt);
        let e = regras::regras_do_arquivo(&p).unwrap_err().replace(&p.display().to_string(), "<arq>");
        let esp = c["mensagem"].as_str().unwrap();
        if nome == "json_ruim" {
            // o texto do erro do analisador de JSON muda de uma biblioteca para outra
            assert!(e.starts_with("<arq>: JSON inválido (") && e.ends_with(")."), "{e}");
        } else {
            assert_eq!(e, esp, "{nome}");
        }
    }
}

#[test]
fn regras_janela_e_destino() {
    let g = golden();
    for c in g["regras"]["janela"].as_array().unwrap() {
        let p = escreve("janela", &c["entrada"].to_string());
        assert_eq!(regras::carregar_janela_config(&p).map(Value::from).unwrap_or(Value::Null), c["saida"]);
    }
    for c in g["regras"]["destino"].as_array().unwrap() {
        let m: Map<String, Value> = c["regra"].as_object().unwrap().clone();
        let r = Regra {
            destino: m["destino"].as_array().map(|a| (a[0].as_i64().unwrap(), a[1].as_i64().unwrap())),
            destino_janela: m["destino_janela"].as_array().map(|a| (a[0].as_f64().unwrap(), a[1].as_f64().unwrap())),
            destino_ancora: m["destino_ancora"].as_array().map(|a| (a[0].as_str().unwrap().into(), a[1].as_i64().unwrap(), a[2].as_i64().unwrap())),
            ..Regra::default()
        };
        let janela = c["janela"].as_array().map(|a| (a[0].as_i64().unwrap(), a[1].as_i64().unwrap(), a[2].as_i64().unwrap(), a[3].as_i64().unwrap()));
        let anc: HashMap<String, regras::Ancora> = c["ancoras"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| {
                let a = v.as_array().unwrap();
                (k.clone(), (a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap(), a[3].as_f64().unwrap(), a[4].as_f64().unwrap()))
            })
            .collect();
        let saida = regras::resolver_destino(&r, janela, &anc, c["agora"].as_f64().unwrap(), 5.0);
        let esp = &c["saida"];
        match saida {
            Ok((x, y)) => {
                assert_eq!(esp[0], json!([x, y]));
                assert_eq!(esp[1], "");
            }
            Err(m) => {
                assert!(esp[0].is_null());
                assert_eq!(esp[1].as_str().unwrap(), m);
            }
        }
    }
}

#[test]
fn regras_escolhedor() {
    let g = golden();
    let mut rg = Regras::new();
    for (k, v) in g["regras"]["escolhedor_regras"].as_object().unwrap() {
        rg.insert(
            k.clone(),
            Regra {
                escolha: v["escolha"].as_str().map(String::from),
                grupo: v["grupo"].as_str().map(String::from),
                ..Regra::default()
            },
        );
    }
    let mut esc = Escolhedor::novo(2.0, 8.0);
    for c in g["regras"]["escolhedor"].as_array().unwrap() {
        let hits: Vec<Hit> = c["hits"].as_array().unwrap().iter().map(|h| Hit::novo(h[1].as_i64().unwrap(), h[2].as_i64().unwrap(), 10, 10, h[0].as_str().unwrap())).collect();
        let agora = c["agora"].as_f64().unwrap();
        let res: Vec<String> = esc.filtrar(&hits, &rg, agora).into_iter().map(|h| h.rotulo).collect();
        let esp: Vec<&str> = c["saida"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        assert_eq!(res, esp, "agora={agora}");
        if let Some(a) = c["travar"].as_str().and_then(|t| t.strip_prefix("travar:")) {
            let alvo = hits.iter().find(|h| h.rotulo == a).unwrap();
            esc.travar(alvo, &rg, agora);
        }
    }
}

#[test]
fn regras_registro_csv() {
    let d = std::env::temp_dir().join(format!("ac_core_csv_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let p = d.join("sub").join("log.csv");
    let mut r = regras::Registro::novo(Some(&p), || "2026-01-01T00:00:00.000".into()).unwrap();
    r.log("clique", "ok, \"botão\"", Some(1), Some(2), None, None, "linha\nnova");
    r.fechar();
    let txt = fs::read_to_string(&p).unwrap();
    assert!(txt.starts_with("horario,t_seg,tipo,botao,x,y,x2,y2,detalhe\r\n"));
    assert!(txt.ends_with(",clique,\"ok, \"\"botão\"\"\",1,2,,,\"linha\nnova\"\r\n"), "{txt:?}");
    // reabrir não repete o cabeçalho
    let mut r = regras::Registro::novo(Some(&p), || "x".into()).unwrap();
    r.log("t", "", None, None, None, None, "");
    assert_eq!(fs::read_to_string(&p).unwrap().matches("horario").count(), 1);
    let _ = fs::remove_dir_all(&d);
}

// ---------------------------------------------------------------- jogos

#[test]
fn jogos_texto() {
    let g = golden();
    for c in g["jogos"]["slugificar"].as_array().unwrap() {
        assert_eq!(jogos::slugificar(c[0].as_str().unwrap()), c[1].as_str().unwrap(), "{c}");
    }
    for c in g["jogos"]["ids_no_texto"].as_array().unwrap() {
        let esp: Vec<&str> = c[1].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        assert_eq!(jogos::ids_no_texto(c[0].as_str().unwrap()), esp);
    }
}

fn sessoes() -> Vec<Value> {
    json!([
        {"jogo": "caramel", "duracao_seg": 3600, "pausado_seg": 600, "partidas": 15, "total_acoes": 100, "cliques": {"a": 3, "b": 4}},
        {"jogo": "caramel", "duracao_seg": 1800, "partidas": 5, "total_acoes": 10, "cliques": {"a": 1}},
        {"jogo": "outro", "duracao_seg": 100, "partidas": 0, "total_acoes": 1},
        {"duracao_seg": 50, "partidas": 1}
    ])
    .as_array()
    .unwrap()
    .clone()
}

#[test]
fn jogos_estatisticas() {
    let g = golden();
    assert_eq!(Value::Array(jogos::estatisticas(&sessoes())), g["jogos"]["estatisticas"]);
    let nomes = HashMap::from([("caramel".to_string(), "Caramel".to_string())]);
    assert_eq!(jogos::csv_estatisticas(&sessoes(), &nomes), g["jogos"]["csv"].as_str().unwrap());
}

#[test]
fn jogos_arquivos() {
    let g = &golden()["jogos"];
    let d = std::env::temp_dir().join(format!("ac_core_jogos_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let raiz = d.join("jogos");
    let ids = vec!["111".to_string(), "222".to_string()];
    let mut j = jogos::criar("Caramel Tycoon", &raiz, &ids).unwrap();
    j.opcoes = json!({"intervalo": 2.5, "modo_auto": "varredura"}).as_object().unwrap().clone();
    jogos::salvar(&j, &raiz).unwrap();
    let j2 = jogos::criar("Caramel Tycoon", &raiz, &[]).unwrap();
    jogos::criar("Ábaco", &raiz, &[]).unwrap();
    let c = &g["criar"];
    assert_eq!(j.slug, c["slug1"].as_str().unwrap());
    assert_eq!(j2.slug, c["slug2"].as_str().unwrap());
    assert_eq!(fs::read_to_string(raiz.join(&j.slug).join("jogo.json")).unwrap(), c["texto"].as_str().unwrap());
    let lista: Vec<Value> = jogos::listar(&raiz).iter().map(|x| json!([x.slug, x.nome])).collect();
    assert_eq!(Value::Array(lista), c["listar"]);
    assert_eq!(raiz.join("geral").join("jogo.json").exists(), c["geral_existe"].as_bool().unwrap());
    let a = jogos::arquivos_do("geral", &raiz);
    assert_eq!(a["gravacao"], Path::new("gravacao.json"));
    assert_eq!(a["rotina"], Path::new("rotina.json"));
    let norm = |p: &Path| p.display().to_string().replace(&raiz.display().to_string(), "<raiz>").replace('\\', "/");
    for (k, v) in jogos::arquivos_do(&j.slug, &raiz) {
        assert_eq!(norm(&v), c["arquivos_jogo"][k].as_str().unwrap(), "{k}");
    }
    let nomes = [jogos::nome_de(&j.slug, &raiz), jogos::nome_de("", &raiz), jogos::nome_de("zzz", &raiz)];
    assert_eq!(json!(nomes), c["nome_de"]);
    let ap = [jogos::apagar(&j2.slug, &raiz), jogos::apagar("geral", &raiz), jogos::apagar("zzz", &raiz)];
    assert_eq!(json!(ap), c["apagar"]);
    // logs do Roblox
    let logs = d.join("logs");
    fs::create_dir_all(&logs).unwrap();
    fs::write(logs.join("a.log"), "x PlaceId: 12345 y\nuniverse_id=987654 /games/55555\nplace 77777").unwrap();
    let lista = jogos::listar(&raiz);
    let (slug, id) = jogos::detectar_por_logs(&lista, Some(&logs));
    assert_eq!(json!([slug, id]), g["detectar"]["com_id"]);
    assert_eq!(json!(jogos::ids_recentes(Some(&logs))), g["detectar"]["ids_recentes"]);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn python_helpers() {
    assert_eq!(py::fmt_g(20.0), "20");
    assert_eq!(py::fmt_g(2.5), "2.5");
    assert_eq!(py::fmt_g(30.5), "30.5");
    assert_eq!(py::fmt_g(1234567.0), "1.23457e+06");
    assert_eq!(py::fmt_g(0.00001), "1e-05");
    assert_eq!(py::fmt_g(0.1 + 0.2), "0.3");
    assert_eq!(py::repr_float(25.0), "25.0");
    assert_eq!(py::repr_float(0.1 + 0.2), "0.30000000000000004");
    assert_eq!(py::arredondar(2.5), 2);
    assert_eq!(py::arredondar(3.5), 4);
    assert_eq!(py::arredondar(-0.5), 0);
}
