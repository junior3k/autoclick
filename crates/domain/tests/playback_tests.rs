use autoclick_domain::playback::*;
use autoclick_domain::vision_types::Region;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const T0: f64 = 1000.0;

struct GoldenWorld {
    t: f64,
    cfg: Value,
    trace: Vec<Value>,
    log: Vec<String>,
    markers: HashMap<String, Vec<Value>>,
    free: Vec<(f64, f64)>,
    restarts: Vec<(f64, String)>,
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

impl GoldenWorld {
    fn new(cfg: Value) -> Self {
        let markers = cfg["marcador"]
            .as_object()
            .map(|o| {
                o.iter()
                    .map(|(k, v)| (k.clone(), v.as_array().unwrap().clone()))
                    .collect()
            })
            .unwrap_or_default();
        let v = &cfg["vigia"];
        let par = |k: &str| -> Vec<Value> { v[k].as_array().cloned().unwrap_or_default() };
        let free = par("livre_em")
            .iter()
            .map(|a| (a[0].as_f64().unwrap(), a[1].as_f64().unwrap()))
            .collect();
        let restarts = par("reinicio")
            .iter()
            .map(|a| (a[0].as_f64().unwrap(), a[1].as_str().unwrap().to_string()))
            .collect();
        Self {
            t: T0,
            cfg,
            trace: vec![],
            log: vec![],
            markers,
            free,
            restarts,
        }
    }

    fn now_r(&self) -> f64 {
        r3(self.t - T0)
    }

    fn reg(&mut self, rest: Vec<Value>) {
        let mut v = vec![json!(self.now_r())];
        v.extend(rest);
        self.trace.push(Value::Array(v));
    }
}

impl PlaybackWorld for GoldenWorld {
    fn now(&mut self) -> f64 {
        self.t
    }
    fn sleep(&mut self, s: f64) {
        self.t += s.max(0.0);
    }
    fn abort(&mut self) -> bool {
        self.cfg["abortar_em"]
            .as_f64()
            .is_some_and(|a| self.t - T0 >= a)
    }
    fn paused(&mut self) -> bool {
        false
    }
    fn wait_pause(&mut self) -> Option<f64> {
        Some(0.0)
    }
    fn is_window_active(&mut self, _: &str) -> bool {
        self.t - T0 >= self.cfg["ativa_em"].as_f64().unwrap_or(0.0)
    }
    fn find_window(&mut self, t: &str) -> bool {
        self.reg(vec![json!("achar"), json!(t)]);
        self.cfg["achar"].as_bool().unwrap_or(true)
    }
    fn focus_window(&mut self, _: &str) {
        self.reg(vec![json!("focar")]);
    }
    fn window_rect(&mut self, _: Option<&str>) -> Option<Region> {
        self.cfg["rect"].as_array().map(|a| {
            (
                a[0].as_i64().unwrap(),
                a[1].as_i64().unwrap(),
                a[2].as_i64().unwrap(),
                a[3].as_i64().unwrap(),
            )
        })
    }
    fn move_smooth(&mut self, x: i64, y: i64, d: f64, p: i64) {
        self.reg(vec![
            json!("mover"),
            json!(x),
            json!(y),
            json!(r3(d)),
            json!(p),
        ]);
        self.t += d;
    }
    fn mouse(&mut self, right: bool, down: bool) {
        let flags = match (right, down) {
            (false, true) => 2,
            (false, false) => 4,
            (true, true) => 8,
            (true, false) => 16,
        };
        self.reg(vec![json!("mouse"), json!(flags)]);
    }
    fn key(&mut self, vk: i64, down: bool) {
        self.reg(vec![json!("tecla"), json!(vk), json!(down)]);
    }
    fn wait_marker(&mut self, ev: &Value, _: Option<&str>) -> (Option<bool>, f64) {
        let btn = ev["botao"].as_str().unwrap_or("").to_string();
        let seq = self
            .markers
            .entry(btn.clone())
            .or_insert_with(|| vec![json!([true, 0.0])]);
        let a = if seq.len() > 1 {
            seq.remove(0)
        } else {
            seq[0].clone()
        };
        let (ok, seg) = (a[0].as_bool(), a[1].as_f64().unwrap());
        self.reg(vec![
            json!("marcador"),
            json!(btn),
            a[0].clone(),
            json!(seg),
        ]);
        self.t += seg;
        (ok, seg)
    }
    fn alert(&mut self, title: &str, _: &str) {
        self.reg(vec![json!("alerta"), json!(title)]);
    }
    fn check_resolution(&mut self, _: &Map<String, Value>, _: Option<&str>) -> Vec<String> {
        self.cfg["resolucao"]
            .as_array()
            .map(|a| a.iter().map(|s| s.as_str().unwrap().to_string()).collect())
            .unwrap_or_default()
    }
    fn sound(&mut self, e: &str) {
        self.reg(vec![json!("som"), json!(e)]);
    }
    fn log(&mut self, t: &str) {
        self.log.push(t.to_string());
    }
    fn watcher_names(&mut self) -> Vec<String> {
        if self.cfg["vigia"].is_null() {
            vec![]
        } else {
            vec!["x".into()]
        }
    }
    fn watcher_start(&mut self) {
        self.reg(vec![json!("vigia_iniciar")]);
    }
    fn watcher_stop(&mut self) {
        self.reg(vec![json!("vigia_parar")]);
    }
    fn watcher_wait_free(&mut self) -> Option<f64> {
        let ini = self.t;
        for a in self.free.clone() {
            if self.t - T0 >= a.0 {
                self.t += a.1;
                self.free.retain(|x| *x != a);
                self.reg(vec![json!("livre"), json!(a.1)]);
            }
        }
        Some(self.t - ini)
    }
    fn watcher_take_restart(&mut self) -> Option<String> {
        let pos = self.restarts.iter().position(|a| self.t - T0 >= a.0)?;
        let (_, name) = self.restarts.remove(pos);
        self.reg(vec![json!("reinicio"), json!(name)]);
        Some(name)
    }
}

fn approx_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1.5e-3
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| approx_eq(p, q))
        }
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
        let mundo = if c["mundo"].is_null() {
            json!({})
        } else {
            c["mundo"].clone()
        };
        let op = PlaybackOptions {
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
            nome_parar: "F9".into(),
            ..PlaybackOptions::default()
        };
        let dados = c["grav"].as_object().unwrap();
        let mut f = GoldenWorld::new(mundo);
        let r = play_recording(dados, &op, &mut f);
        match (&c["erro"], r) {
            (Value::String(e), Err(m)) => assert_eq!(&m, e, "{nome}"),
            (Value::Null, Ok(res)) => {
                let esp = c["resultado"].as_str().unwrap();
                let txt = match res {
                    RunOutcome::Completed => "ok",
                    RunOutcome::Interrupted => "interrompida",
                    RunOutcome::Failed => "falhou",
                };
                assert_eq!(txt, esp, "{nome}: resultado");
            }
            (e, r) => panic!("{nome}: erro esperado {e}, obtido {r:?}"),
        }
        let esp_log: Vec<&str> = c["log"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect();
        assert_eq!(f.log, esp_log, "{nome}: log");
        let esp_traco = c["traco"].as_array().unwrap();
        for (i, (a, b)) in f.trace.iter().zip(esp_traco).enumerate() {
            assert!(approx_eq(a, b), "{nome}: ação {i}: rust {a} vs python {b}");
        }
        assert_eq!(f.trace.len(), esp_traco.len(), "{nome}: número de ações");
        assert!(
            (r3(f.t - T0) - c["fim"].as_f64().unwrap()).abs() < 2e-3,
            "{nome}: fim {} vs {}",
            f.t - T0,
            c["fim"]
        );
    }
}

#[test]
fn aborts_during_countdown() {
    #[derive(Default)]
    struct AbortWorld {
        t: f64,
        sleeps: usize,
        clicks: usize,
    }
    impl PlaybackWorld for AbortWorld {
        fn now(&mut self) -> f64 {
            self.t
        }
        fn sleep(&mut self, s: f64) {
            self.t += s;
            self.sleeps += 1;
        }
        fn abort(&mut self) -> bool {
            self.sleeps >= 1
        }
        fn paused(&mut self) -> bool {
            false
        }
        fn wait_pause(&mut self) -> Option<f64> {
            Some(0.0)
        }
        fn is_window_active(&mut self, _: &str) -> bool {
            true
        }
        fn find_window(&mut self, _: &str) -> bool {
            true
        }
        fn focus_window(&mut self, _: &str) {}
        fn window_rect(&mut self, _: Option<&str>) -> Option<Region> {
            None
        }
        fn move_smooth(&mut self, _: i64, _: i64, _: f64, _: i64) {}
        fn mouse(&mut self, _: bool, _: bool) {
            self.clicks += 1;
        }
        fn key(&mut self, _: i64, _: bool) {}
        fn wait_marker(&mut self, _: &Value, _: Option<&str>) -> (Option<bool>, f64) {
            (Some(true), 0.0)
        }
        fn alert(&mut self, _: &str, _: &str) {}
        fn check_resolution(&mut self, _: &Map<String, Value>, _: Option<&str>) -> Vec<String> {
            vec![]
        }
        fn sound(&mut self, _: &str) {}
        fn log(&mut self, _: &str) {}
    }

    let data: Map<String, Value> = serde_json::from_value(json!({
        "eventos": [{"t": 0.1, "tipo": "clique", "mouse": "esquerdo", "x": 10, "y": 10}]
    }))
    .unwrap();
    let op = PlaybackOptions {
        atraso: 5.0,
        checar_janela: false,
        ..PlaybackOptions::default()
    };
    let mut w = AbortWorld::default();
    assert_eq!(
        play_recording(&data, &op, &mut w).unwrap(),
        RunOutcome::Interrupted
    );
    assert_eq!(w.clicks, 0);
}
