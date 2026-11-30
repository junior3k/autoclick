use autoclick_core::botoes::*;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;

fn golden() -> Value {
    serde_json::from_str(&fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/botoes.json")).unwrap()).unwrap()
}

fn campos(v: &Value) -> Campos {
    v.as_object().unwrap().iter().map(|(k, x)| (k.clone(), x.as_str().unwrap().to_string())).collect::<BTreeMap<_, _>>()
}

fn mapa(v: &Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

/// Mesmo conteúdo e mesma ordem das chaves.
fn igual(a: &Map<String, Value>, b: &Map<String, Value>) -> bool {
    a.iter().map(|(k, v)| (k.as_str(), v)).collect::<Vec<_>>() == b.iter().map(|(k, v)| (k.as_str(), v)).collect::<Vec<_>>()
}

#[test]
fn regra_para_campos_e_de_volta_igual_ao_python() {
    for c in golden()["regras"].as_array().unwrap() {
        let orig = mapa(&c["original"]);
        assert_eq!(regra_para_campos(&orig), campos(&c["campos"]), "campos de {orig:?}");
        let (r, erros) = campos_para_regra(&orig, &campos(&c["campos"]));
        let esp = mapa(&c["regra"]);
        assert!(igual(&r, &esp), "regra de {orig:?}: {r:?} != {esp:?}");
        let esp_erros: Vec<String> = c["erros"].as_array().unwrap().iter().map(|e| e.as_str().unwrap().to_string()).collect();
        assert_eq!(erros, esp_erros);
    }
}

#[test]
fn campos_editados_igual_ao_python() {
    let original = mapa(&json!({"extra": 1, "acao": "clicar", "vezes": 9}));
    for c in golden()["campos"].as_array().unwrap() {
        let (r, erros) = campos_para_regra(&original, &campos(&c["campos"]));
        let esp_erros: Vec<String> = c["erros"].as_array().unwrap().iter().map(|e| e.as_str().unwrap().to_string()).collect();
        assert_eq!(erros, esp_erros, "erros de {:?}", c["campos"]);
        let esp = mapa(&c["regra"]);
        assert!(igual(&r, &esp), "regra de {:?}: {r:?} != {esp:?}", c["campos"]);
    }
}

#[test]
fn etapas_igual_ao_python() {
    for c in golden()["etapas"].as_array().unwrap() {
        assert_eq!(etapa_para_campos(&mapa(&c["etapa"])), campos(&c["campos"]));
    }
    for c in golden()["etapas_edit"].as_array().unwrap() {
        let (e, erros) = campos_para_etapa(&campos(&c["campos"]));
        let esp_erros: Vec<String> = c["erros"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
        assert_eq!(erros, esp_erros, "{:?}", c["campos"]);
        assert!(igual(&e, &mapa(&c["etapa"])), "{e:?}");
    }
}

#[test]
fn arquivos_desfazer_e_problemas() {
    let dir = std::env::temp_dir().join(format!("ac_botoes_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let pasta = dir.join("botoes");
    fs::create_dir_all(&pasta).unwrap();
    // PNG mínimo (cabeçalho com 4×3) e um sem regra
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R'];
    png.extend([0, 0, 0, 4, 0, 0, 0, 3]);
    png.extend([0u8; 8]);
    fs::write(pasta.join("a.png"), &png).unwrap();
    fs::write(pasta.join("b.png"), &png).unwrap();
    assert_eq!(tamanho_png(&png), Some((4, 3)));
    assert_eq!(listar_pngs(&pasta), vec!["a", "b"]);
    assert!(caminho_png(&pasta, "a").is_some() && caminho_png(&pasta, "zz").is_none());

    let cfg = dir.join("botoes.json");
    assert!(problemas(&cfg, &pasta)[0].1.contains("não existe"));
    let mut d = ler(&cfg).unwrap();
    d.insert("_janela".into(), json!("Roblox"));
    d.insert("a".into(), json!({"acao": "clicar", "requer": ["fantasma"], "etapa": "e1"}));
    d.insert("c".into(), json!({"acao": "arrastar", "destino": {"ancora": "nada", "offset": [0, 0]}}));
    let mut h = Desfazer::default();
    h.guardar(&cfg);
    gravar(&cfg, &d).unwrap();
    let p = problemas(&cfg, &pasta);
    let msgs: Vec<&str> = p.iter().map(|(_, m)| m.as_str()).collect();
    assert!(msgs.iter().any(|m| m.contains("'b' não tem regra") || m.contains("imagem 'b'")), "{msgs:?}");
    assert!(msgs.iter().any(|m| m.contains("fantasma")));
    assert!(msgs.iter().any(|m| m.contains("etapa 'e1'")));
    assert!(p.iter().any(|(n, m)| n == "erro" && m.contains("âncora do destino 'nada'")));
    assert!(msgs.iter().any(|m| m.contains("'c' tem regra mas não há imagem")));
    assert_eq!(regras_de(&ler(&cfg).unwrap()).len(), 2);
    assert!(fs::read_to_string(&cfg).unwrap().ends_with("}\n"));
    // desfazer/refazer
    assert!(h.pode_desfazer() && !h.pode_refazer());
    assert!(h.desfazer(&cfg).unwrap());
    assert!(!cfg.exists());
    assert!(h.refazer(&cfg).unwrap());
    assert!(cfg.exists() && !h.pode_refazer());
    // JSON quebrado vira erro
    fs::write(&cfg, "{ruim").unwrap();
    assert_eq!(problemas(&cfg, &pasta)[0].0, "erro");
    assert!(ler(&cfg).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn resumo_e_base64() {
    assert_eq!(resumo(&mapa(&json!({"acao": "clicar", "auto_detect": true, "intervalo": 2}))), "clica · sozinho · a cada 2 s");
    assert_eq!(resumo(&mapa(&json!({"acao": "arrastar"}))), "arrasta e solta");
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
}
