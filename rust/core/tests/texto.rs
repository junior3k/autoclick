use autoclick_core::texto::{normalizar, parecido, procurar, Palavra};
use serde_json::Value;

fn golden() -> Value {
    serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/texto.json")).unwrap()).unwrap()
}

#[test]
fn normaliza_e_compara_como_o_python() {
    let g = golden();
    for c in g["normas"].as_array().unwrap() {
        assert_eq!(normalizar(c[0].as_str().unwrap()), c[1].as_str().unwrap(), "{c}");
    }
    for c in g["pares"].as_array().unwrap() {
        assert_eq!(parecido(c[0].as_str().unwrap(), c[1].as_str().unwrap()), c[2].as_bool().unwrap(), "{c}");
    }
}

#[test]
fn procura_nas_linhas_como_o_python() {
    let g = golden();
    let linhas: Vec<Vec<Palavra>> = g["linhas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_array().unwrap().iter().filter_map(|p| Palavra::nova(p[0].as_str().unwrap(), p[1].as_i64().unwrap(), p[2].as_i64().unwrap(), p[3].as_i64().unwrap(), p[4].as_i64().unwrap())).collect())
        .collect();
    let alvos: Vec<String> = g["alvos"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect();
    let hits = procurar(&linhas, &alvos);
    let esperado = g["hits"].as_array().unwrap();
    assert_eq!(hits.len(), esperado.len(), "{hits:?}");
    for (h, e) in hits.iter().zip(esperado) {
        assert_eq!((h.x, h.y, h.w, h.h, h.rotulo.as_str()), (e[0].as_i64().unwrap(), e[1].as_i64().unwrap(), e[2].as_i64().unwrap(), e[3].as_i64().unwrap(), e[4].as_str().unwrap()));
    }
}
