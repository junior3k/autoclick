use autoclick_domain::history::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;

#[test]
fn agregado_igual_ao_python() {
    let g: Value = serde_json::from_str(
        &fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/golden/historico.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let sessoes: Vec<_> = g["sessoes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_object().unwrap().clone())
        .collect();
    let a = aggregate_history(&sessoes, g["dias"].as_i64().unwrap(), g["hoje"].as_str());
    let e = &g["esperado"];
    assert_eq!(a.sessoes, e["sessoes"].as_i64().unwrap());
    assert_eq!(a.acoes, e["acoes"].as_i64().unwrap());
    assert_eq!(a.partidas, e["partidas"].as_i64().unwrap());
    assert_eq!(a.falhas, e["falhas"].as_i64().unwrap());
    assert!((a.segundos - e["segundos"].as_f64().unwrap()).abs() < 1e-6);
    let dias: Vec<(String, i64)> = e["por_dia"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_i64().unwrap()))
        .collect();
    assert_eq!(a.por_dia, dias);
}

#[test]
fn session_record_preserves_real_telemetry_and_exports_csv() {
    let rec = SessionRecord {
        modo: "automatico".into(),
        motivo: "concluído".into(),
        jogo: "tds".into(),
        segundos: 45.67,
        pausado_seg: 5.25,
        acoes: 12,
        partidas: 3,
        cliques: BTreeMap::from([("play".into(), 3), ("upgrade".into(), 7)]),
        arrastos: BTreeMap::from([("torre".into(), 2)]),
        falhas: BTreeMap::from([("torre".into(), 1)]),
    };
    let val = rec.to_json_value();
    assert_eq!(val["partidas"], json!(3));
    assert_eq!(val["pausado_seg"], json!(5.3));
    assert_eq!(val["cliques"]["play"], json!(3));
    assert_eq!(val["arrastos"]["torre"], json!(2));
    assert_eq!(val["falhas"]["torre"], json!(1));
    let csv = export_history_csv(&[val.as_object().unwrap().clone()]);
    assert!(csv.contains(";automatico;45.7;12;3;1;concluído;tds"));
}
