use autoclick_domain::rules::*;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;

fn golden() -> Value {
    serde_json::from_str(
        &fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/golden/botoes.json"
        ))
        .unwrap(),
    )
    .unwrap()
}

fn campos(v: &Value) -> FormFields {
    v.as_object()
        .unwrap()
        .iter()
        .map(|(k, x)| (k.clone(), x.as_str().unwrap().to_string()))
        .collect::<BTreeMap<_, _>>()
}

fn mapa(v: &Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn igual(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
    a.iter().map(|(k, v)| (k.as_str(), v)).collect::<Vec<_>>()
        == b.iter().map(|(k, v)| (k.as_str(), v)).collect::<Vec<_>>()
}

#[test]
fn regra_para_campos_e_de_volta_igual_ao_python() {
    for c in golden()["regras"].as_array().unwrap() {
        let orig = mapa(&c["original"]);
        assert_eq!(
            rule_to_fields(&orig),
            campos(&c["campos"]),
            "campos de {orig:?}"
        );
        let (r, erros) = fields_to_rule(&orig, &campos(&c["campos"]));
        let esp = mapa(&c["regra"]);
        assert!(igual(&r, &esp), "regra de {orig:?}: {r:?} != {esp:?}");
        let esp_erros: Vec<String> = c["erros"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e.as_str().unwrap().to_string())
            .collect();
        assert_eq!(erros, esp_erros);
    }
}

#[test]
fn campos_editados_igual_ao_python() {
    let original = mapa(&json!({"extra": 1, "acao": "clicar", "vezes": 9}));
    for c in golden()["campos"].as_array().unwrap() {
        let (r, erros) = fields_to_rule(&original, &campos(&c["campos"]));
        let esp_erros: Vec<String> = c["erros"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e.as_str().unwrap().to_string())
            .collect();
        assert_eq!(erros, esp_erros, "erros de {:?}", c["campos"]);
        let esp = mapa(&c["regra"]);
        assert!(
            igual(&r, &esp),
            "regra de {:?}: {r:?} != {esp:?}",
            c["campos"]
        );
    }
}

#[test]
fn etapas_igual_ao_python() {
    for c in golden()["etapas"].as_array().unwrap() {
        assert_eq!(stage_to_fields(&mapa(&c["etapa"])), campos(&c["campos"]));
    }
    for c in golden()["etapas_edit"].as_array().unwrap() {
        let (e, erros) = fields_to_stage(&campos(&c["campos"]));
        let esp_erros: Vec<String> = c["erros"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect();
        assert_eq!(erros, esp_erros, "{:?}", c["campos"]);
        assert!(igual(&e, &mapa(&c["etapa"])), "{e:?}");
    }
}
