use autoclick_core::historico::*;
use serde_json::{json, Value};
use std::fs;

#[test]
fn agregado_igual_ao_python() {
    let g: Value = serde_json::from_str(&fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/historico.json")).unwrap()).unwrap();
    let sessoes: Vec<_> = g["sessoes"].as_array().unwrap().iter().map(|s| s.as_object().unwrap().clone()).collect();
    let a = agregar(&sessoes, g["dias"].as_i64().unwrap(), g["hoje"].as_str());
    let e = &g["esperado"];
    assert_eq!(a.sessoes, e["sessoes"].as_i64().unwrap());
    assert_eq!(a.acoes, e["acoes"].as_i64().unwrap());
    assert_eq!(a.partidas, e["partidas"].as_i64().unwrap());
    assert_eq!(a.falhas, e["falhas"].as_i64().unwrap());
    assert!((a.segundos - e["segundos"].as_f64().unwrap()).abs() < 1e-6);
    let dias: Vec<(String, i64)> = e["por_dia"].as_array().unwrap().iter().map(|p| (p[0].as_str().unwrap().to_string(), p[1].as_i64().unwrap())).collect();
    assert_eq!(a.por_dia, dias);
}

#[test]
fn registra_le_exporta_e_limpa() {
    let d = std::env::temp_dir().join(format!("ac_hist_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let arq = arquivo(&d);
    assert!(ler(&arq).is_empty());
    registrar(&arq, &Sessao { modo: "reproduzir", motivo: "concluído", jogo: "geral", segundos: 12.34, acoes: 7 }).unwrap();
    registrar(&arq, &Sessao { modo: "gravar", motivo: "parado", jogo: "geral", segundos: 1.0, acoes: 0 }).unwrap();
    fs::OpenOptions::new().append(true).open(&arq).unwrap();
    fs::write(&arq, format!("{}lixo quebrado\n", fs::read_to_string(&arq).unwrap())).unwrap();
    let s = ler(&arq);
    assert_eq!(s.len(), 2, "linha quebrada ignorada");
    assert_eq!(s[0]["total_acoes"], json!(7));
    assert_eq!(s[0]["duracao_seg"], json!(12.3));
    assert_eq!(s[0]["modo"], json!("reproduzir"));
    let hoje = chrono::Local::now().format("%Y-%m-%d").to_string();
    assert!(s[0]["fim"].as_str().unwrap().starts_with(&hoje));
    let a = agregar(&s, 7, None);
    assert_eq!((a.sessoes, a.acoes, a.por_dia.last().unwrap().1), (2, 7, 7));
    let csv = csv(&s);
    assert!(csv.starts_with("inicio;fim;modo;") && csv.lines().count() == 3 && csv.contains(";reproduzir;12.3;7;0;0;concluído;geral"));
    limpar(&arq).unwrap();
    limpar(&arq).unwrap();
    assert!(ler(&arq).is_empty());
}
