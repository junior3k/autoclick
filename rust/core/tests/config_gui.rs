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

#[test]
fn atalhos_validos_e_sem_repeticao() {
    let d = std::env::temp_dir().join(format!("ac_cfg_at_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let arq = d.join("autoclick_gui.json");
    assert_eq!(atalho(&ler(&arq), "pausar"), "F8");
    assert_eq!(atalho(&ler(&arq), "parar"), "F9");
    assert!(definir(&arq, "atalho_parar", json!("")).is_err());
    assert!(definir(&arq, "atalho_parar", json!(5)).is_err());
    assert!(definir(&arq, "atalho_parar", json!("F8")).is_err(), "F8 já é Pausar");
    assert!(definir(&arq, "atalho_parar", json!("Ctrl")).is_err(), "só modificador");
    assert!(definir(&arq, "atalho_parar", json!("ctrl+c")).unwrap_err().contains("reservado"));
    let c = definir(&arq, "atalho_parar", json!("shift+ctrl+g")).unwrap();
    assert_eq!(atalho(&c, "parar"), "Ctrl+Shift+G");
    assert!(definir(&arq, "atalho_pausar", json!("Ctrl+Shift+G")).is_err(), "igual ao Parar");
    definir(&arq, "atalho_parar", json!("F9")).unwrap();
    let c = definir(&arq, "atalho_parar", json!("F5")).unwrap();
    assert_eq!(atalho(&c, "parar"), "F5");
    let c = definir(&arq, "atalho_pausar", json!("F9")).unwrap();
    assert_eq!(atalho(&c, "pausar"), "F9");
    assert!(definir(&arq, "atalho_pausar", json!("F5")).is_err());
}

#[test]
fn atalhos_de_gravar_e_reproduzir() {
    let d = std::env::temp_dir().join(format!("ac_cfg_gr_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let arq = d.join("autoclick_gui.json");
    assert_eq!((atalho(&ler(&arq), "gravar"), atalho(&ler(&arq), "reproduzir")), ("F10", "F11"));
    assert!(definir(&arq, "atalho_gravar", json!("F11")).is_err(), "F11 já é Reproduzir");
    assert!(definir(&arq, "atalho_reproduzir", json!("F8")).is_err(), "F8 já é Pausar");
    let c = definir(&arq, "atalho_gravar", json!("F2")).unwrap();
    assert_eq!(atalho(&c, "gravar"), "F2");
    assert!(definir(&arq, "atalho_reproduzir", json!("F2")).is_err());
}

#[test]
fn icone_da_bandeja_e_booleano() {
    let dir = std::env::temp_dir().join(format!("ac_bandeja_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let arq = dir.join("c.json");
    assert!(definir(&arq, "icone_bandeja", serde_json::json!("sim")).is_err());
    let c = definir(&arq, "icone_bandeja", serde_json::json!(false)).unwrap();
    assert_eq!(c["icone_bandeja"], serde_json::json!(false));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn atalho_do_proximo_passo_e_contagem() {
    let d = std::env::temp_dir().join(format!("ac_cfg_passo_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let arq = d.join("autoclick_gui.json");
    assert_eq!(atalho(&ler(&arq), "passo"), "F6");
    assert!(definir(&arq, "atalho_passo", json!("F9")).is_err(), "F9 já é Parar");
    assert!(definir(&arq, "atalho_parar", json!("F6")).is_err(), "F6 já é o Próximo passo");
    let c = definir(&arq, "atalho_passo", json!("F7")).unwrap();
    assert_eq!(atalho(&c, "passo"), "F7");
    assert!(definir(&arq, "passo_contagem", json!(5)).is_ok());
    assert!(definir(&arq, "passo_contagem", json!(61)).is_err());
    assert!(definir(&arq, "passo_contagem", json!(-1)).is_err());
}
