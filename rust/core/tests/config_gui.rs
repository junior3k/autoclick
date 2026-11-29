use autoclick_core::config_gui::*;
use serde_json::json;
use std::fs;

#[test]
fn preserva_campos_desconhecidos_e_valida() {
    let d = std::env::temp_dir().join(format!("ac_cfg_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let arq = d.join("autoclick_gui.json");
    assert!(ler(&arq).is_empty());
    fs::write(&arq, r#"{"janela":"Jogo","atraso":3,"tema":"escuro"}"#).unwrap();
    let c = definir(&arq, "coordenadas", json!("rodape")).unwrap();
    assert_eq!(texto(&c, "coordenadas", "topo"), "rodape");
    let t = fs::read_to_string(&arq).unwrap();
    assert!(t.contains("\"janela\": \"Jogo\"") && t.contains("\"atraso\": 3") && t.contains("\"coordenadas\": \"rodape\""));
    assert!(definir(&arq, "tema", json!("roxo")).is_err());
    assert!(definir(&arq, "janela", json!("x")).is_err(), "só chaves conhecidas");
    assert!(definir(&arq, "tema", json!(3)).is_err());
    let c = definir(&arq, "tema", json!("claro")).unwrap();
    assert_eq!(texto(&c, "tema", "escuro"), "claro");
    assert_eq!(texto(&ler(&d.join("nada.json")), "coordenadas", "topo"), "topo");
    let _ = fs::remove_dir_all(&d);
}
