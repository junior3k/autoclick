use autoclick_domain::playback::RunOutcome;
use autoclick_domain::routine::*;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

fn golden() -> Value {
    serde_json::from_str(include_str!("golden/core.json")).expect("core.json")
}

#[test]
fn rotina_nome_valido() {
    for c in golden()["rotina"]["nome_valido"].as_array().unwrap() {
        assert_eq!(
            valid_script_name(c[0].as_str().unwrap()),
            c[1].as_str().unwrap()
        );
    }
}

#[test]
fn rotina_validar() {
    for c in golden()["rotina"]["validar"].as_array().unwrap() {
        let rot = c["rot"].as_object().cloned().unwrap();
        let scripts: Option<HashSet<String>> = c["scripts"]
            .as_array()
            .map(|a| a.iter().map(|s| s.as_str().unwrap().to_string()).collect());
        let esperado: Vec<&str> = c["saida"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect();
        assert_eq!(validate_routine(&rot, scripts.as_ref()), esperado);
    }
}

#[test]
fn rotina_descrever() {
    for c in golden()["rotina"]["descrever"].as_array().unwrap() {
        assert_eq!(
            describe_routine_item(c["item"].as_object().unwrap()),
            c["saida"].as_str().unwrap()
        );
    }
}

#[test]
fn rotina_simular() {
    for c in golden()["rotina"]["simular"].as_array().unwrap() {
        let dur: BTreeMap<String, f64> = c["duracoes"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, x)| (k.clone(), x.as_f64().unwrap()))
            .collect();
        let rot = c["rot"].as_object().cloned().unwrap();
        let r = simulate_routine(
            &rot,
            &dur,
            c["limite"].as_f64().unwrap(),
            c["max_linhas"].as_u64().unwrap() as usize,
        );
        let esp = c["saida"].as_array().unwrap();
        assert_eq!(r.len(), esp.len());
        for (a, b) in r.iter().zip(esp) {
            assert!((a.0 - b[0].as_f64().unwrap()).abs() < 1e-6);
            assert_eq!(a.1, b[1].as_str().unwrap());
        }
    }
}

#[derive(Default)]
struct FakeStage {
    t: f64,
    log: Vec<String>,
    ran: Vec<(String, Option<String>)>,
    window_ok: bool,
    abort_after_ticks: Option<usize>,
    ticks: usize,
}

impl RoutineEnv for FakeStage {
    fn run_script(&mut self, _: &str) -> RunOutcome {
        RunOutcome::Completed
    }
    fn wait_button(&mut self, _: &str, _: f64, _: &str) -> Option<bool> {
        Some(true)
    }
    fn aborted(&mut self) -> bool {
        self.abort_after_ticks.is_some_and(|n| self.ticks >= n)
    }
    fn alert(&mut self, _: &str, _: &str) {}
    fn now(&mut self) -> f64 {
        self.t
    }
    fn sleep(&mut self, s: f64) {
        self.t += s;
        self.ticks += 1;
    }
    fn log(&mut self, t: &str) {
        self.log.push(t.into());
    }
}

impl RoutineStage for FakeStage {
    fn script_window_title(&mut self, c: &Path) -> Option<String> {
        if c.ends_with("a.json") {
            Some("Jogo A".into())
        } else {
            None
        }
    }
    fn ensure_window(&mut self, _: &str, _: f64) -> bool {
        self.window_ok
    }
    fn play_script(&mut self, c: &Path, j: Option<&str>) -> Result<RunOutcome, String> {
        self.ran.push((
            c.file_stem().unwrap().to_string_lossy().into(),
            j.map(String::from),
        ));
        Ok(RunOutcome::Completed)
    }
    fn sound(&mut self, _: &str) {}
    fn stop_key_name(&self) -> String {
        "F9".into()
    }
}

#[test]
fn roda_scripts_e_aborta_na_contagem() {
    let mut rot: Map<String, Value> = default_routine();
    rot.insert("voltas".into(), json!(1));
    rot.insert("pausa_entre_scripts".into(), json!(0));
    rot.insert(
        "itens".into(),
        json!([
            {"tipo": "script", "script": "a"},
            {"tipo": "script", "script": "b"}
        ]),
    );
    let scripts = vec![
        ("a".into(), PathBuf::from("a.json")),
        ("b".into(), PathBuf::from("b.json")),
    ];

    let mut f = FakeStage {
        window_ok: true,
        ..FakeStage::default()
    };
    let op = RoutineRunOptions {
        atraso: 2.0,
        janela: None,
        checar_janela: true,
        espera_janela: 5.0,
    };
    assert_eq!(
        run_routine(&rot, scripts.clone(), &op, &mut f).unwrap(),
        RunOutcome::Completed
    );
    assert_eq!(
        f.ran,
        vec![
            ("a".into(), Some("Jogo A".into())),
            ("b".into(), Some("Jogo A".into()))
        ]
    );
    assert_eq!(f.log.last().unwrap(), "Rotina concluída.");

    // Abort during countdown
    let mut f_abort = FakeStage {
        window_ok: true,
        abort_after_ticks: Some(1),
        ..FakeStage::default()
    };
    let op_abort = RoutineRunOptions {
        atraso: 5.0,
        janela: None,
        checar_janela: true,
        espera_janela: 5.0,
    };
    assert_eq!(
        run_routine(&rot, scripts, &op_abort, &mut f_abort).unwrap(),
        RunOutcome::Interrupted
    );
    assert!(f_abort.ran.is_empty());
}
