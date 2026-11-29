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
    assert!(definir(&arq, "pasta", json!("x")).is_err(), "só chaves conhecidas");
    let c = definir(&arq, "janela", json!("Roblox")).unwrap();
    assert_eq!(livre(&c, "janela"), "Roblox");
    assert!(definir(&arq, "janela", json!("x".repeat(201))).is_err());
    let c = definir(&arq, "velocidade", json!(1.5)).unwrap();
    assert_eq!(numero(&c, "velocidade", 1.0), 1.5);
    assert!(definir(&arq, "velocidade", json!(9.0)).is_err() && definir(&arq, "velocidade", json!(0.0)).is_err());
    assert!(definir(&arq, "atraso", json!(61)).is_err() && definir(&arq, "atraso", json!(2.5)).is_err());
    let c = definir(&arq, "atraso", json!(5)).unwrap();
    assert_eq!(numero(&c, "atraso", 3.0), 5.0);
    let c = definir(&arq, "checar_janela", json!(false)).unwrap();
    assert!(!booleano(&c, "checar_janela", true));
    assert!(definir(&arq, "teclado", json!("sim")).is_err());
    assert!(booleano(&ler(&d.join("nada.json")), "teclado", true));
    assert!(definir(&arq, "tema", json!(3)).is_err());
    let c = definir(&arq, "tema", json!("claro")).unwrap();
    assert_eq!(texto(&c, "tema", "escuro"), "claro");
    assert_eq!(texto(&ler(&d.join("nada.json")), "coordenadas", "topo"), "topo");
    let _ = fs::remove_dir_all(&d);
}
