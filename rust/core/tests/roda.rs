//! Reprodução da roda do mouse e como o editor descreve o evento.

use autoclick_core::edicao::descrever;
use autoclick_core::regras::Regiao;
use autoclick_core::reproducao::{reproduzir, Mundo, Opcoes};
use serde_json::{json, Map, Value};

#[derive(Default)]
struct Falso {
    t: f64,
    giros: Vec<i64>,
    movido: Vec<(i64, i64)>,
}

impl Mundo for Falso {
    fn agora(&mut self) -> f64 {
        self.t
    }
    fn dormir(&mut self, s: f64) {
        self.t += s.max(0.0);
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
    fn tecla(&mut self, _vk: i64, _b: bool) {}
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
