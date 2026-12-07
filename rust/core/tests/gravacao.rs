//! O gravador em Rust gera a mesma gravação e as mesmas mensagens que o Python (tests/golden/gravacao.json).

use autoclick_core::gravacao::{gerar_regras, gravar, Entrada, Params};
use autoclick_core::py;
use autoclick_core::regras::{Ancora, Regiao};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;

const T0: f64 = 5000.0;

struct Falso<'a> {
    t: f64,
    caso: &'a Value,
    pos: Vec<(f64, i64, i64)>,
    pend: Vec<(f64, bool, i64)>,
    premidas: Vec<i64>,
    log: Vec<String>,
}

impl Falso<'_> {
    fn rel(&self) -> f64 {
        self.t - T0
    }
}

impl Entrada for Falso<'_> {
    fn agora(&mut self) -> f64 {
        self.t
    }
    fn dormir(&mut self, s: f64) {
        self.t += s.max(0.0);
    }
    fn pedido_de_parar(&mut self) -> bool {
        self.rel() >= self.caso["parar_em"].as_f64().unwrap()
    }
    fn botao_premido(&mut self, direito: bool) -> bool {
        let nome = if direito { "direito" } else { "esquerdo" };
        self.caso["mouse"].as_array().unwrap().iter().any(|m| {
            m["botao"] == nome && m["t0"].as_f64().unwrap() <= self.rel() && self.rel() < m["t1"].as_f64().unwrap()
        })
    }
    fn posicao(&mut self) -> (i64, i64) {
        let mut p = (0, 0);
        for (t, x, y) in &self.pos {
            if self.rel() >= *t {
                p = (*x, *y);
            }
        }
        p
    }
    fn titulo_sob_ponto(&mut self, _x: i64, _y: i64) -> Option<String> {
        self.caso["sob_ponto"].as_str().map(String::from)
    }
    fn titulo_ativo(&mut self) -> Option<String> {
        self.caso["ativo"].as_str().map(String::from)
    }
    fn rect_janela(&mut self, titulo: Option<&str>) -> Option<Regiao> {
        let a = self.caso["rect"].as_array()?;
        titulo.filter(|t| !t.is_empty())?;
        Some((a[0].as_i64()?, a[1].as_i64()?, a[2].as_i64()?, a[3].as_i64()?))
    }
    fn varrer_teclas(&mut self, _agora: f64) -> Vec<(bool, i64)> {
        let mut out = vec![];
        for e in self.pend.clone() {
            if self.rel() >= e.0 {
                self.pend.retain(|x| *x != e);
                if e.1 {
                    self.premidas.push(e.2);
                } else {
                    self.premidas.retain(|v| *v != e.2);
                }
                out.push((e.1, e.2));
            }
        }
        // o mundo falso do Python mantém as teclas "presas" ao pedir para parar
        if self.rel() >= self.caso["parar_em"].as_f64().unwrap() {
            for vk in self.caso["premidas_no_fim"].as_array().cloned().unwrap_or_default() {
                let vk = vk.as_i64().unwrap();
                if !self.premidas.contains(&vk) {
                    self.premidas.push(vk);
                }
            }
        }
        out
    }
    fn teclas_premidas(&mut self) -> Vec<i64> {
        self.premidas.clone()
    }
    fn nome_tecla(&mut self, vk: i64) -> String {
        // mesma regra do Python para letras e dígitos; o resto do golden usa F9 (0x78)=F9 etc.
        match vk {
            0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk as u32).unwrap().to_string(),
            0x70..=0x87 => format!("F{}", vk - 0x6F),
            _ => format!("VK_{vk:02X}"),
        }
    }
    fn identificar(&mut self, x: i64, y: i64) -> Option<String> {
        self.caso["identificar"][format!("{x},{y}")].as_str().map(String::from)
    }
    fn ancora(&mut self, _n: &str) -> Option<Ancora> {
        None
    }
    fn modificadores_de_parar(&mut self) -> BTreeSet<i64> {
        self.caso["mods"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect()
    }
    fn tela(&mut self) -> Value {
        self.caso["tela"].clone()
    }
    fn criado(&mut self) -> String {
        "2026-01-02T03:04:05".into()
    }
    fn log(&mut self, t: &str) {
        self.log.push(t.to_string());
    }
    fn som(&mut self, _evento: &str) {}
}

fn golden() -> Value {
    serde_json::from_str(include_str!("golden/gravacao.json")).unwrap()
}

#[test]
fn gravador_igual_ao_python() {
    let g = golden();
    for c in g["gravacoes"].as_array().unwrap() {
        let nome = c["nome"].as_str().unwrap();
        let caso = &c["caso"];
        let a = &caso["args"];
        let mut pos = vec![(0.0, 0, 0)];
        for m in caso["mouse"].as_array().unwrap() {
            pos.push((m["t0"].as_f64().unwrap(), m["p0"][0].as_i64().unwrap(), m["p0"][1].as_i64().unwrap()));
            pos.push((m["t1"].as_f64().unwrap(), m["p1"][0].as_i64().unwrap(), m["p1"][1].as_i64().unwrap()));
        }
        pos.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
        let pend = caso["teclas"].as_array().unwrap().iter().map(|e| (e[0].as_f64().unwrap(), e[1] == "baixo", e[2].as_i64().unwrap())).collect();
        let mut f = Falso { t: T0, caso, pos, pend, premidas: vec![], log: vec![] };
        let p = Params {
            arquivo: "<tmp>/g.json".into(),
            pasta: "<tmp>/botoes".into(),
            n_pngs: 0,
            ancora: a["ancora"].as_str().map(String::from),
            ancora_existe: false,
            duracao: a["duracao"].as_f64().unwrap_or(0.0),
            atraso: a["atraso"].as_f64().unwrap_or(0.0),
            janela: a["janela"].as_str().map(String::from),
            teclado: a["teclado"].as_bool().unwrap_or(true),
            ..Params::default()
        };
        let dados = gravar(&p, &mut f);
        // mensagens
        let log: Vec<String> = f.log.join("\n").lines().map(String::from).collect();
        let esp: Vec<&str> = c["log"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        assert_eq!(log, esp, "{nome}: mensagens");
        // conteúdo e texto do arquivo, byte a byte
        let d = std::env::temp_dir().join(format!("ac_grav_{}_{nome}", std::process::id()));
        let arq = d.join("g.json");
        py::gravar_json(&arq, &Value::Object(dados.clone())).unwrap();
        assert_eq!(fs::read_to_string(&arq).unwrap(), c["texto"].as_str().unwrap(), "{nome}: arquivo");
        assert_eq!(Value::Object(dados), c["dados"], "{nome}: dados");
        let _ = fs::remove_dir_all(&d);
    }
}

#[test]
fn gerar_regras_igual_ao_python() {
    for c in golden()["regras"].as_array().unwrap() {
        let nome = c["nome"].as_str().unwrap();
        let d = std::env::temp_dir().join(format!("ac_gr_{}_{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let arq = d.join("botoes.json");
        if !c["atual"].is_null() {
            fs::write(&arq, c["atual"].to_string()).unwrap();
        }
        let eventos = c["eventos"].as_array().unwrap();
        let linhas = gerar_regras(eventos, &arq, c["sobrescrever"].as_bool().unwrap(), c["janela"].as_str()).unwrap();
        let linhas: Vec<String> = linhas.join("\n").replace(&d.display().to_string(), "<tmp>").replace('\\', "/").lines().map(String::from).collect();
        let esp: Vec<&str> = c["log"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        assert_eq!(linhas, esp, "{nome}: mensagens");
        assert_eq!(fs::read_to_string(&arq).unwrap(), c["texto"].as_str().unwrap(), "{nome}: arquivo");
        let _ = fs::remove_dir_all(&d);
    }
    // arquivo atual inválido
    let d = std::env::temp_dir().join(format!("ac_gr_ruim_{}", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    let arq = d.join("botoes.json");
    fs::write(&arq, "{nao").unwrap();
    assert!(gerar_regras(&[], &arq, false, None).unwrap_err().contains("JSON inválido"));
    let _ = fs::remove_dir_all(&d);
}


/// Mundo falso só com a roda: giros rápidos viram um evento; outro lado ou pausa longa, outro evento.
struct SoRoda {
    t: f64,
    giros: Vec<(f64, i64, i64, i64)>,
    log: Vec<String>,
    ligou: bool,
    desligou: bool,
}

impl Entrada for SoRoda {
    fn agora(&mut self) -> f64 {
        self.t
    }
    fn dormir(&mut self, s: f64) {
        self.t += s.max(0.0);
    }
    fn pedido_de_parar(&mut self) -> bool {
        self.t >= 3.0
    }
    fn botao_premido(&mut self, _d: bool) -> bool {
        false
    }
    fn posicao(&mut self) -> (i64, i64) {
        (0, 0)
    }
    fn titulo_sob_ponto(&mut self, _x: i64, _y: i64) -> Option<String> {
        Some("Jogo".into())
    }
    fn titulo_ativo(&mut self) -> Option<String> {
        None
    }
    fn rect_janela(&mut self, _t: Option<&str>) -> Option<Regiao> {
        Some((100, 100, 800, 600))
    }
    fn varrer_teclas(&mut self, _a: f64) -> Vec<(bool, i64)> {
        vec![]
    }
    fn teclas_premidas(&mut self) -> Vec<i64> {
        vec![]
    }
    fn nome_tecla(&mut self, vk: i64) -> String {
        vk.to_string()
    }
    fn identificar(&mut self, _x: i64, _y: i64) -> Option<String> {
        None
    }
    fn ancora(&mut self, _n: &str) -> Option<Ancora> {
        None
    }
    fn modificadores_de_parar(&mut self) -> BTreeSet<i64> {
        BTreeSet::new()
    }
    fn tela(&mut self) -> Value {
        serde_json::json!({})
    }
    fn criado(&mut self) -> String {
        "2026-01-01T00:00:00".into()
    }
    fn log(&mut self, t: &str) {
        self.log.push(t.to_string());
    }
    fn som(&mut self, _e: &str) {}
    fn mouse_ligar(&mut self) -> bool {
        self.ligou = true;
        true
    }
    fn varrer_roda(&mut self) -> Vec<(i64, i64, i64)> {
        let t = self.t;
        let (prontos, resto): (Vec<_>, Vec<_>) = self.giros.drain(..).partition(|g| g.0 <= t);
        self.giros = resto;
        prontos.into_iter().map(|g| (g.1, g.2, g.3)).collect()
    }
    fn mouse_desligar(&mut self) {
        self.desligou = true;
    }
}

fn gravar_giros(roda: bool) -> (serde_json::Map<String, Value>, SoRoda) {
    let giros = vec![(0.5, 1, 300, 200), (0.6, 1, 300, 200), (0.7, 2, 300, 200), (1.0, -1, 300, 200), (2.5, 1, 400, 250)];
    let mut f = SoRoda { t: 0.0, giros, log: vec![], ligou: false, desligou: false };
    let p = Params { roda, ..Params::default() };
    let d = gravar(&p, &mut f);
    (d, f)
}

#[test]
fn grava_a_roda_juntando_giros_seguidos() {
    let (d, f) = gravar_giros(true);
    assert!(f.ligou && f.desligou);
    let ev = d["eventos"].as_array().unwrap();
    let rodas: Vec<&Value> = ev.iter().filter(|e| e["tipo"] == "roda").collect();
    assert_eq!(rodas.len(), 3, "{ev:?}");
    assert_eq!(rodas[0]["passos"], 4); // 1 + 1 + 2 em menos de 0,35 s entre si
    assert_eq!(rodas[1]["passos"], -1); // outro lado
    assert_eq!(rodas[2]["passos"], 1); // depois de uma pausa longa
    assert!(rodas[0]["duracao"].as_f64().unwrap() > 0.0);
    assert!((rodas[0]["fx"].as_f64().unwrap() - 0.25).abs() < 1e-6); // (300-100)/800
    assert!(f.log.iter().any(|l| l.contains("3 rolagem(ns) da roda")), "{:?}", f.log);
}

#[test]
fn roda_desligada_nao_grava_a_roda() {
    let (d, f) = gravar_giros(false);
    // o gancho do mouse liga sempre (posição exata dos cliques), mas a roda não vira evento
    assert!(f.ligou && f.desligou);
    assert!(d["eventos"].as_array().unwrap().is_empty());
}
