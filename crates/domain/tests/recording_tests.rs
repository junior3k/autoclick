use autoclick_domain::playback::*;
use autoclick_domain::recording::*;
use autoclick_domain::rules::Anchor;
use autoclick_domain::vision_types::Region;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

const T0: f64 = 5000.0;

struct FakeRec<'a> {
    t: f64,
    caso: &'a Value,
    pos: Vec<(f64, i64, i64)>,
    pend: Vec<(f64, bool, i64)>,
    held: Vec<i64>,
    log: Vec<String>,
}

impl FakeRec<'_> {
    fn rel(&self) -> f64 {
        self.t - T0
    }
}

impl RecordingInput for FakeRec<'_> {
    fn now(&mut self) -> f64 {
        self.t
    }
    fn sleep(&mut self, s: f64) {
        self.t += s.max(0.0);
    }
    fn stop_requested(&mut self) -> bool {
        self.rel() >= self.caso["parar_em"].as_f64().unwrap()
    }
    fn mouse_button_down(&mut self, right: bool) -> bool {
        let name = if right { "direito" } else { "esquerdo" };
        self.caso["mouse"].as_array().unwrap().iter().any(|m| {
            m["botao"] == name
                && m["t0"].as_f64().unwrap() <= self.rel()
                && self.rel() < m["t1"].as_f64().unwrap()
        })
    }
    fn cursor_pos(&mut self) -> (i64, i64) {
        let mut p = (0, 0);
        for (t, x, y) in &self.pos {
            if self.rel() >= *t {
                p = (*x, *y);
            }
        }
        p
    }
    fn window_title_at(&mut self, _: i64, _: i64) -> Option<String> {
        self.caso["sob_ponto"].as_str().map(String::from)
    }
    fn active_window_title(&mut self) -> Option<String> {
        self.caso["ativo"].as_str().map(String::from)
    }
    fn window_rect(&mut self, title: Option<&str>) -> Option<Region> {
        let a = self.caso["rect"].as_array()?;
        title.filter(|t| !t.is_empty())?;
        Some((
            a[0].as_i64()?,
            a[1].as_i64()?,
            a[2].as_i64()?,
            a[3].as_i64()?,
        ))
    }
    fn poll_keys(&mut self, _: f64) -> Vec<(bool, i64)> {
        let mut out = vec![];
        for e in self.pend.clone() {
            if self.rel() >= e.0 {
                self.pend.retain(|x| *x != e);
                if e.1 {
                    self.held.push(e.2);
                } else {
                    self.held.retain(|v| *v != e.2);
                }
                out.push((e.1, e.2));
            }
        }
        if self.rel() >= self.caso["parar_em"].as_f64().unwrap() {
            for vk in self.caso["premidas_no_fim"]
                .as_array()
                .cloned()
                .unwrap_or_default()
            {
                let vk = vk.as_i64().unwrap();
                if !self.held.contains(&vk) {
                    self.held.push(vk);
                }
            }
        }
        out
    }
    fn pressed_keys(&mut self) -> Vec<i64> {
        self.held.clone()
    }
    fn key_name(&mut self, vk: i64) -> String {
        match vk {
            0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk as u32).unwrap().to_string(),
            0x70..=0x87 => format!("F{}", vk - 0x6F),
            _ => format!("VK_{vk:02X}"),
        }
    }
    fn identify_button(&mut self, x: i64, y: i64) -> Option<String> {
        self.caso["identificar"][format!("{x},{y}")]
            .as_str()
            .map(String::from)
    }
    fn anchor(&mut self, _: &str) -> Option<Anchor> {
        None
    }
    fn stop_modifiers(&mut self) -> BTreeSet<i64> {
        self.caso["mods"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect()
    }
    fn screen_size(&mut self) -> Value {
        self.caso["tela"].clone()
    }
    fn created_iso(&mut self) -> String {
        "2026-01-02T03:04:05".into()
    }
    fn log(&mut self, t: &str) {
        self.log.push(t.to_string());
    }
    fn sound(&mut self, _: &str) {}
}

#[test]
fn gravador_igual_ao_python() {
    let g: Value = serde_json::from_str(include_str!("golden/gravacao.json")).unwrap();
    for c in g["gravacoes"].as_array().unwrap() {
        let nome = c["nome"].as_str().unwrap();
        let caso = &c["caso"];
        let a = &caso["args"];
        let mut pos = vec![(0.0, 0, 0)];
        for m in caso["mouse"].as_array().unwrap() {
            pos.push((
                m["t0"].as_f64().unwrap(),
                m["p0"][0].as_i64().unwrap(),
                m["p0"][1].as_i64().unwrap(),
            ));
            pos.push((
                m["t1"].as_f64().unwrap(),
                m["p1"][0].as_i64().unwrap(),
                m["p1"][1].as_i64().unwrap(),
            ));
        }
        pos.sort_by(|x, y| x.0.total_cmp(&y.0));
        let pend = caso["teclas"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e[0].as_f64().unwrap(),
                    e[1] == "baixo",
                    e[2].as_i64().unwrap(),
                )
            })
            .collect();
        let mut f = FakeRec {
            t: T0,
            caso,
            pos,
            pend,
            held: vec![],
            log: vec![],
        };
        let p = RecordParams {
            arquivo: "<tmp>/g.json".into(),
            pasta: "<tmp>/botoes".into(),
            n_pngs: 0,
            ancora: a["ancora"].as_str().map(String::from),
            ancora_existe: false,
            duracao: a["duracao"].as_f64().unwrap_or(0.0),
            atraso: a["atraso"].as_f64().unwrap_or(0.0),
            janela: a["janela"].as_str().map(String::from),
            teclado: a["teclado"].as_bool().unwrap_or(true),
            ..RecordParams::default()
        };
        let dados = record_session(&p, &mut f);
        let log: Vec<String> = f.log.join("\n").lines().map(String::from).collect();
        let esp: Vec<&str> = c["log"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect();
        assert_eq!(log, esp, "{nome}: mensagens");
        assert_eq!(Value::Object(dados), c["dados"], "{nome}: dados");
    }
}

#[test]
fn editor_descreve_edita_encurta_e_inverte() {
    let (tipo, det) =
        describe_event(&json!({"t": 1, "tipo": "roda", "passos": -3, "x": 5, "y": 6}));
    assert_eq!(tipo, "Roda");
    assert_eq!(det, "↓ para baixo ×3 em (5, 6)");

    let evs = vec![
        json!({"t": 0.5, "tipo": "tecla", "tecla": "W", "vk": 0x57, "estado": "baixo"}),
        json!({"t": 2.0, "tipo": "tecla", "tecla": "W", "vk": 0x57, "estado": "cima"}),
        json!({"t": 10.0, "tipo": "clique", "mouse": "esquerdo", "x": 10, "y": 20}),
    ];
    let (shortened, n, saved) = shorten_waits(&evs, 5.0, 1.0);
    assert_eq!(n, 1);
    assert!((saved - 7.0).abs() < 1e-6);
    assert!((shortened[2]["t"].as_f64().unwrap() - 3.0).abs() < 1e-6);

    let (inv, msg) =
        inverse_event(&evs, 1, &|vk| (vk == 0x57).then(|| (0x53, "S".to_string()))).unwrap();
    assert_eq!(inv.len(), 2);
    assert_eq!(inv[0]["tecla"], json!("S"));
    assert!(msg.unwrap().contains("oposta de W"));

    let dup = duplicate_events(&evs, &[0, 1]);
    assert_eq!(dup.len(), 5);
    assert_eq!(delete_events(&evs, &[2]).len(), 2);
    assert_eq!(trim_before(&evs, 1).len(), 2);
    assert_eq!(trim_after(&evs, 1).len(), 2);
    assert!(
        recording_problems(&evs[..1])
            .iter()
            .any(|p| p.contains("nunca solta"))
    );
}

#[test]
fn roda_passo_a_passo() {
    #[derive(Default)]
    struct WheelWorld {
        t: f64,
        giros: Vec<i64>,
        movido: Vec<(i64, i64)>,
    }
    impl PlaybackWorld for WheelWorld {
        fn now(&mut self) -> f64 {
            self.t
        }
        fn sleep(&mut self, s: f64) {
            self.t += s.max(0.0);
        }
        fn abort(&mut self) -> bool {
            false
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
            Some((100, 100, 800, 600))
        }
        fn move_smooth(&mut self, x: i64, y: i64, d: f64, _: i64) {
            self.movido.push((x, y));
            self.t += d;
        }
        fn mouse(&mut self, _: bool, _: bool) {}
        fn key(&mut self, _: i64, _: bool) {}
        fn wheel(&mut self, lado: i64) {
            self.giros.push(lado);
        }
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

    let mut m = WheelWorld::default();
    let d: Map<String, Value> = serde_json::from_value(json!({
        "eventos": [
            {"t": 0.0, "tipo": "roda", "passos": 3, "x": 10, "y": 20, "fx": 0.25, "fy": 0.5, "duracao": 0.4},
            {"t": 1.0, "tipo": "roda", "passos": -2, "x": 10, "y": 20, "duracao": 0.0},
        ]
    })).unwrap();
    let op = PlaybackOptions {
        checar_janela: false,
        ..PlaybackOptions::default()
    };
    play_recording(&d, &op, &mut m).unwrap();
    assert_eq!(m.giros, vec![1, 1, 1, -1, -1]);
    assert_eq!(m.movido[0], (300, 400));
    assert_eq!(m.movido[1], (10, 20));
}
