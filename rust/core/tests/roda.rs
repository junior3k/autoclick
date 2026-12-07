//! Reprodução da roda do mouse e como o editor descreve o evento.

use autoclick_core::edicao::descrever;
use autoclick_core::regras::Regiao;
use autoclick_core::reproducao::{reproduzir, reproduzir_trecho, Mundo, Opcoes};
use serde_json::{json, Map, Value};

#[derive(Default)]
struct Falso {
    t: f64,
    giros: Vec<i64>,
    movido: Vec<(i64, i64)>,
    teclas: Vec<(i64, bool)>,
    esperou: f64,
}

impl Mundo for Falso {
    fn agora(&mut self) -> f64 {
        self.t
    }
    fn dormir(&mut self, s: f64) {
        self.t += s.max(0.0);
        self.esperou += s.max(0.0);
    }
    fn abortar(&mut self) -> bool {
        false
    }
    fn pausado(&mut self) -> bool {
        false
    }
    fn esperar_pausa(&mut self) -> Option<f64> {
        Some(0.0)
    }
    fn janela_ativa(&mut self, _t: &str) -> bool {
        true
    }
    fn achar_janela(&mut self, _t: &str) -> bool {
        true
    }
    fn focar_janela(&mut self, _t: &str) {}
    fn rect_janela(&mut self, _t: Option<&str>) -> Option<Regiao> {
        Some((100, 100, 800, 600))
    }
    fn mover_suave(&mut self, x: i64, y: i64, d: f64, _p: i64) {
        self.movido.push((x, y));
        self.t += d;
    }
    fn mouse(&mut self, _d: bool, _b: bool) {}
    fn tecla(&mut self, vk: i64, b: bool) {
        self.teclas.push((vk, b));
    }
    fn roda(&mut self, lado: i64) {
        self.giros.push(lado);
    }
    fn aguardar_marcador(&mut self, _e: &Value, _t: Option<&str>) -> (Option<bool>, f64) {
        (Some(true), 0.0)
    }
    fn alerta(&mut self, _t: &str, _d: &str) {}
    fn conferir_resolucao(&mut self, _d: &Map<String, Value>, _t: Option<&str>) -> Vec<String> {
        vec![]
    }
    fn som(&mut self, _e: &str) {}
    fn log(&mut self, _t: &str) {}
}

fn dados(eventos: Value) -> Map<String, Value> {
    json!({"eventos": eventos}).as_object().unwrap().clone()
}

#[test]
fn reproduz_a_roda_passo_a_passo_no_ponto_gravado() {
    let mut m = Falso::default();
    let d = dados(json!([
        {"t": 0.0, "tipo": "roda", "passos": 3, "x": 10, "y": 20, "fx": 0.25, "fy": 0.5, "duracao": 0.4},
        {"t": 1.0, "tipo": "roda", "passos": -2, "x": 10, "y": 20, "duracao": 0.0},
    ]));
    let op = Opcoes { checar_janela: false, ..Opcoes::default() };
    reproduzir(&d, &op, &mut m).unwrap();
    assert_eq!(m.giros, vec![1, 1, 1, -1, -1]);
    assert_eq!(m.movido[0], (300, 400)); // pela fração da janela
    assert_eq!(m.movido[1], (10, 20)); // sem fração: ponto absoluto
}

#[test]
fn editor_descreve_a_roda() {
    let (tipo, det) = descrever(&json!({"t": 1, "tipo": "roda", "passos": -3, "x": 5, "y": 6}));
    assert_eq!(tipo, "Roda");
    assert_eq!(det, "↓ para baixo ×3 em (5, 6)");
    assert!(descrever(&json!({"tipo": "roda", "passos": 2, "x": 1, "y": 2})).1.starts_with("↑ para cima ×2"));
}

#[test]
fn passo_a_passo_executa_so_o_trecho_pedido_sem_esperar_o_tempo_gravado() {
    let d = dados(json!([
        {"t": 0.0, "tipo": "clique", "mouse": "esquerdo", "x": 5, "y": 6, "duracao": 0.08},
        {"t": 40.0, "tipo": "tecla", "tecla": "E", "vk": 69, "estado": "baixo"},
        {"t": 40.2, "tipo": "tecla", "tecla": "E", "vk": 69, "estado": "cima"},
    ]));
    let op = Opcoes { checar_janela: false, som: false, manter_teclas: true, ..Opcoes::default() };

    // só o E↓ (40 s depois do início): roda na hora e a tecla continua apertada para o passo seguinte
    let mut m = Falso::default();
    reproduzir_trecho(&d, 1, 1, &op, &mut m).unwrap();
    assert_eq!(m.teclas, vec![(69, true)]);
    assert!(m.esperou < 1.0, "esperou {}", m.esperou);

    // o passo seguinte solta
    let mut m = Falso::default();
    reproduzir_trecho(&d, 2, 2, &op, &mut m).unwrap();
    assert_eq!(m.teclas, vec![(69, false)]);

    // trecho de dois eventos mantém o ritmo entre eles (0,2 s) e, sem `manter_teclas`, nada fica preso
    let mut m = Falso::default();
    let normal = Opcoes { manter_teclas: false, ..op.clone() };
    reproduzir_trecho(&d, 1, 2, &normal, &mut m).unwrap();
    assert_eq!(m.teclas, vec![(69, true), (69, false)]);
    assert!(m.esperou >= 0.2 && m.esperou < 1.0);

    // tecla apertada e interrompida no meio: sem manter_teclas, é solta no fim
    let mut m = Falso::default();
    reproduzir_trecho(&d, 1, 1, &normal, &mut m).unwrap();
    assert_eq!(m.teclas, vec![(69, true), (69, false)]);

    assert!(reproduzir_trecho(&d, 5, 6, &op, &mut Falso::default()).is_err());
    assert!(reproduzir_trecho(&d, 2, 1, &op, &mut Falso::default()).is_err());
}
