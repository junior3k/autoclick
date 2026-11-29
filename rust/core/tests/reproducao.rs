//! O reprodutor em Rust faz exatamente o que o Python fez (tests/golden/reproducao.json).

use autoclick_core::regras::Regiao;
use autoclick_core::reproducao::{reproduzir, Mundo, Opcoes};
use autoclick_core::rotina::Resultado;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

const T0: f64 = 1000.0;

struct Falso {
    t: f64,
    cfg: Value,
    traco: Vec<Value>,
    log: Vec<String>,
    marcadores: HashMap<String, Vec<Value>>,
    livre: Vec<(f64, f64)>,
    reinicio: Vec<(f64, String)>,
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

impl Falso {
    fn novo(cfg: Value) -> Falso {
        let marcadores = cfg["marcador"]
            .as_object()
            .map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_array().unwrap().clone())).collect())
            .unwrap_or_default();
        let v = &cfg["vigia"];
        let par = |k: &str| -> Vec<Value> { v[k].as_array().cloned().unwrap_or_default() };
        let livre = par("livre_em").iter().map(|a| (a[0].as_f64().unwrap(), a[1].as_f64().unwrap())).collect();
        let reinicio = par("reinicio").iter().map(|a| (a[0].as_f64().unwrap(), a[1].as_str().unwrap().to_string())).collect();
        Falso { t: T0, cfg, traco: vec![], log: vec![], marcadores, livre, reinicio }
    }
    fn agora_r(&self) -> f64 {
        r3(self.t - T0)
    }
    fn reg(&mut self, resto: Vec<Value>) {
        let mut v = vec![json!(self.agora_r())];
        v.extend(resto);
        self.traco.push(Value::Array(v));
    }
}

impl Mundo for Falso {
    fn agora(&mut self) -> f64 {
        self.t
    }
    fn dormir(&mut self, s: f64) {
        self.t += s.max(0.0);
    }
    fn abortar(&mut self) -> bool {
        self.cfg["abortar_em"].as_f64().is_some_and(|a| self.t - T0 >= a)
    }
    fn pausado(&mut self) -> bool {
        false
    }
    fn esperar_pausa(&mut self) -> Option<f64> {
        Some(0.0)
    }
    fn janela_ativa(&mut self, _t: &str) -> bool {
        self.t - T0 >= self.cfg["ativa_em"].as_f64().unwrap_or(0.0)
    }
    fn achar_janela(&mut self, t: &str) -> bool {
        self.reg(vec![json!("achar"), json!(t)]);
        self.cfg["achar"].as_bool().unwrap_or(true)
    }
    fn focar_janela(&mut self, _t: &str) {
        self.reg(vec![json!("focar")]);
    }
    fn rect_janela(&mut self, _t: Option<&str>) -> Option<Regiao> {
        self.cfg["rect"].as_array().map(|a| (a[0].as_i64().unwrap(), a[1].as_i64().unwrap(), a[2].as_i64().unwrap(), a[3].as_i64().unwrap()))
    }
    fn mover_suave(&mut self, x: i64, y: i64, d: f64, p: i64) {
        self.reg(vec![json!("mover"), json!(x), json!(y), json!(r3(d)), json!(p)]);
        self.t += d;
    }
    fn mouse(&mut self, direito: bool, baixo: bool) {
        let flags = match (direito, baixo) {
            (false, true) => 2,
            (false, false) => 4,
            (true, true) => 8,
            (true, false) => 16,
        };
        self.reg(vec![json!("mouse"), json!(flags)]);
    }
    fn tecla(&mut self, vk: i64, baixo: bool) {
        self.reg(vec![json!("tecla"), json!(vk), json!(baixo)]);
    }
    fn aguardar_marcador(&mut self, ev: &Value, _t: Option<&str>) -> (Option<bool>, f64) {
        let botao = ev["botao"].as_str().unwrap_or("").to_string();
        let seq = self.marcadores.entry(botao.clone()).or_insert_with(|| vec![json!([true, 0.0])]);
        let a = if seq.len() > 1 { seq.remove(0) } else { seq[0].clone() };
        let (ok, seg) = (a[0].as_bool(), a[1].as_f64().unwrap());
        self.reg(vec![json!("marcador"), json!(botao), a[0].clone(), json!(seg)]);
        self.t += seg;
        (ok, seg)
    }
    fn alerta(&mut self, titulo: &str, _d: &str) {
        self.reg(vec![json!("alerta"), json!(titulo)]);
    }
    fn conferir_resolucao(&mut self, _d: &Map<String, Value>, _t: Option<&str>) -> Vec<String> {
        self.cfg["resolucao"].as_array().map(|a| a.iter().map(|s| s.as_str().unwrap().to_string()).collect()).unwrap_or_default()
    }
    fn som(&mut self, e: &str) {
        self.reg(vec![json!("som"), json!(e)]);
    }
    fn log(&mut self, t: &str) {
        self.log.push(t.to_string());
    }
    fn vigia_nomes(&mut self) -> Vec<String> {
        if self.cfg["vigia"].is_null() { vec![] } else { vec!["x".into()] }
    }
    fn vigia_iniciar(&mut self) {
        self.reg(vec![json!("vigia_iniciar")]);
    }
    fn vigia_parar(&mut self) {
        self.reg(vec![json!("vigia_parar")]);
    }
    fn vigia_aguardar_livre(&mut self) -> Option<f64> {
        let ini = self.t;
        for a in self.livre.clone() {
            if self.t - T0 >= a.0 {
                self.t += a.1;
                self.livre.retain(|x| *x != a);
                self.reg(vec![json!("livre"), json!(a.1)]);
            }
        }
        Some(self.t - ini)
    }
    fn vigia_pegar_reinicio(&mut self) -> Option<String> {
        let pos = self.reinicio.iter().position(|a| self.t - T0 >= a.0)?;
        let (_, nome) = self.reinicio.remove(pos);
        self.reg(vec![json!("reinicio"), json!(nome)]);
        Some(nome)
    }
}

fn igual(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1.5e-3,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| igual(p, q)),
        _ => a == b,
    }
}

#[test]
fn reprodutor_igual_ao_python() {
    let golden: Vec<Value> = serde_json::from_str(include_str!("golden/reproducao.json")).unwrap();
    assert!(golden.len() >= 20);
    let pasta = std::env::temp_dir();
    for c in &golden {
        let nome = c["nome"].as_str().unwrap();
        let a = &c["args"];
        let mundo = if c["mundo"].is_null() { json!({}) } else { c["mundo"].clone() };
        let mut op = Opcoes {
            velocidade: a["velocidade"].as_f64().unwrap_or(1.0),
            atraso: a["atraso"].as_f64().unwrap_or(0.0),
            loop_: a["loop"].as_i64(),
            pausa_loop: a["pausa_loop"].as_f64().unwrap_or(1.0),
            janela: a["janela"].as_str().map(String::from),
            checar_janela: a["checar_janela"].as_bool().unwrap_or(true),
            espera_janela: a["espera_janela"].as_f64().unwrap_or(60.0),
            teclas: a["teclas"].as_bool().unwrap_or(true),
            pasta: pasta.display().to_string(),
            auto_detect: !mundo["vigia"].is_null(),
            som: a["som"].as_bool().unwrap_or(true),
            ..Opcoes::default()
        };
        op.nome_parar = "F9".into();
        let dados = c["grav"].as_object().unwrap();
        let mut f = Falso::novo(mundo);
        let r = reproduzir(dados, &op, &mut f);
        match (&c["erro"], r) {
            (Value::String(e), Err(m)) => assert_eq!(&m, e, "{nome}"),
            (Value::Null, Ok(res)) => {
                let esp = c["resultado"].as_str().unwrap();
                assert_eq!(res.como_texto(), esp, "{nome}: resultado");
                let _ = Resultado::Ok;
            }
            (e, r) => panic!("{nome}: erro esperado {e}, obtido {r:?}"),
        }
        let esp_log: Vec<&str> = c["log"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        assert_eq!(f.log, esp_log, "{nome}: log");
        let esp_traco = c["traco"].as_array().unwrap();
        for (i, (a, b)) in f.traco.iter().zip(esp_traco).enumerate() {
            assert!(igual(a, b), "{nome}: ação {i}: rust {a} vs python {b}");
        }
        assert_eq!(f.traco.len(), esp_traco.len(), "{nome}: número de ações");
        assert!((r3(f.t - T0) - c["fim"].as_f64().unwrap()).abs() < 2e-3, "{nome}: fim {} vs {}", f.t - T0, c["fim"]);
    }
}
