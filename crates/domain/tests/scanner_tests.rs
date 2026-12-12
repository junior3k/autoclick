use autoclick_domain::rules::{Rule, Rules};
use autoclick_domain::scanner::*;
use autoclick_domain::vision_types::{LabeledHit, Region};
use std::collections::VecDeque;

type RecordedClick = (String, (i64, i64), Option<(i64, i64)>);

struct FakeScene {
    t: f64,
    frames: VecDeque<Vec<LabeledHit>>,
    total: usize,
    captures: usize,
    img: FrameImage,
    img_after_click: Option<FrameImage>,
    clicks: Vec<RecordedClick>,
    logs: Vec<String>,
}

impl FakeScene {
    fn new(frames: Vec<Vec<LabeledHit>>) -> Self {
        let total = frames.len();
        Self {
            t: 1000.0,
            frames: frames.into(),
            total,
            captures: 0,
            img: FrameImage {
                w: 100,
                h: 100,
                bgr: vec![0; 100 * 100 * 3],
            },
            img_after_click: None,
            clicks: vec![],
            logs: vec![],
        }
    }
}

impl ScannerScene for FakeScene {
    fn now(&mut self) -> f64 {
        self.t
    }
    fn sleep(&mut self, s: f64) {
        self.t += s;
    }
    fn stop_requested(&mut self) -> bool {
        self.captures >= self.total
    }
    fn wait_pause(&mut self) -> Option<f64> {
        Some(0.0)
    }
    fn window_rect(&mut self, _: &str) -> Option<Region> {
        None
    }
    fn capture(&mut self, _: Option<Region>) -> Result<(FrameImage, (i64, i64)), String> {
        Ok((self.img.clone(), (0, 0)))
    }
    fn detect(&mut self, _: &FrameImage, _: f64) -> Result<Vec<LabeledHit>, String> {
        self.captures += 1;
        Ok(self.frames.pop_front().unwrap_or_default())
    }
    fn inside_screen(&mut self, _: (i64, i64)) -> bool {
        true
    }
    fn click(&mut self, req: &ClickRequest) -> Result<bool, String> {
        self.clicks
            .push((req.hit.label.clone(), req.alvo, req.arrastar_para));
        if let Some(i) = self.img_after_click.take() {
            self.img = i;
        }
        Ok(true)
    }
    fn log(&mut self, text: &str) {
        self.logs.push(text.into());
    }
}

fn hit(name: &str, x: i64, y: i64) -> LabeledHit {
    LabeledHit {
        x,
        y,
        w: 20,
        h: 10,
        label: name.into(),
        score: 1.0,
        scale: 1.0,
    }
}

fn solid_bgr(w: usize, h: usize, px: [u8; 3]) -> FrameImage {
    let mut bgr = Vec::with_capacity(w * h * 3);
    for _ in 0..(w * h) {
        bgr.extend_from_slice(&px);
    }
    FrameImage { w, h, bgr }
}

#[test]
fn clica_uma_vez_e_respeita_o_cooldown() {
    let frames = (0..5).map(|_| vec![hit("ok", 10, 10)]).collect();
    let mut c = FakeScene::new(frames);
    let op = ScannerOptions {
        intervalo: 1.0,
        cooldown: 10.0,
        ..ScannerOptions::default()
    };
    let out = AutoScanner::new(op, Rules::new(), None, 1000.0, Some(7)).run(&mut c);
    assert_eq!(out.acoes, 1);
    assert_eq!(c.clicks.len(), 1);
}

#[test]
fn confirmar_cinza_works_on_clicar_rules() {
    let mut rules = Rules::new();
    rules.insert(
        "play".into(),
        Rule {
            acao: "clicar".into(),
            confirmar_cinza: true,
            queda_saturacao: 0.5,
            tentativas: 2,
            espera_confirmacao: 0.1,
            ..Rule::default()
        },
    );
    let frames = vec![vec![hit("play", 10, 10)], vec![hit("play", 10, 10)]];
    let mut c = FakeScene::new(frames);
    // Saturated blue button stays saturated after click -> gray confirmation fails!
    c.img = solid_bgr(100, 100, [255, 0, 0]);
    c.img_after_click = Some(solid_bgr(100, 100, [255, 0, 0]));

    let op = ScannerOptions {
        intervalo: 2.0,
        cooldown: 0.0,
        ..ScannerOptions::default()
    };
    let out = AutoScanner::new(op, rules, None, 1000.0, Some(7)).run(&mut c);
    assert_eq!(
        out.acoes, 0,
        "unconfirmed gray click must not count as completed"
    );
    assert_eq!(out.telemetria.falhas.get("play").copied(), Some(2));
}

#[test]
fn match_start_resets_vezes_and_escolha_picks_one_per_group() {
    let mut rules = Rules::new();
    rules.insert(
        "start".into(),
        Rule {
            acao: "inicio".into(),
            ..Rule::default()
        },
    );
    rules.insert(
        "card_a".into(),
        Rule {
            acao: "clicar".into(),
            vezes: 1,
            escolha: Some("primeiro".into()),
            grupo: Some("cards".into()),
            ..Rule::default()
        },
    );
    rules.insert(
        "card_b".into(),
        Rule {
            acao: "clicar".into(),
            vezes: 1,
            escolha: Some("primeiro".into()),
            grupo: Some("cards".into()),
            ..Rule::default()
        },
    );

    let frames = vec![
        vec![
            hit("start", 0, 0),
            hit("card_b", 80, 10),
            hit("card_a", 20, 10),
        ],
        vec![],
        vec![hit("start", 0, 0), hit("card_b", 80, 10)],
    ];
    let mut c = FakeScene::new(frames);
    let op = ScannerOptions {
        intervalo: 3.0,
        cooldown: 0.0,
        ..ScannerOptions::default()
    };
    let out = AutoScanner::new(op, rules, None, 1000.0, Some(7)).run(&mut c);
    assert_eq!(out.telemetria.partidas, 2);
    assert_eq!(c.clicks.len(), 2);
    assert_eq!(c.clicks[0].0, "card_a");
    assert_eq!(c.clicks[1].0, "card_b");
}

#[test]
fn requer_ignorar_se_and_error_screen_stop() {
    let mut rules = Rules::new();
    rules.insert(
        "confirm".into(),
        Rule {
            acao: "clicar".into(),
            requer: vec!["ready".into()],
            ignorar_se: vec!["busy".into()],
            ..Rule::default()
        },
    );
    rules.insert(
        "ready".into(),
        Rule {
            acao: "marcador".into(),
            ..Rule::default()
        },
    );
    rules.insert(
        "busy".into(),
        Rule {
            acao: "marcador".into(),
            ..Rule::default()
        },
    );
    rules.insert(
        "disconnect".into(),
        Rule {
            acao: "erro".into(),
            ao_ver: "parar".into(),
            ..Rule::default()
        },
    );

    let frames = vec![
        vec![
            hit("confirm", 10, 10),
            hit("ready", 20, 20),
            hit("busy", 30, 30),
        ],
        vec![hit("confirm", 10, 10), hit("ready", 20, 20)],
        vec![hit("disconnect", 50, 50)],
        vec![hit("confirm", 10, 10), hit("ready", 20, 20)],
    ];
    let mut c = FakeScene::new(frames);
    let op = ScannerOptions {
        intervalo: 2.0,
        cooldown: 0.0,
        ..ScannerOptions::default()
    };
    let out = AutoScanner::new(op, rules, None, 1000.0, Some(7)).run(&mut c);
    assert_eq!(out.motivo, "tela de erro");
    assert_eq!(c.clicks.len(), 1);
}
