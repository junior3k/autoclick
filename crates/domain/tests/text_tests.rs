use autoclick_domain::text::{
    OcrWord, find_text_exact_words, find_text_in_line, is_similar, normalize_text,
};
use serde_json::Value;

fn golden() -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/golden/texto.json"
        ))
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn normaliza_e_compara_como_o_python() {
    let g = golden();
    for c in g["normas"].as_array().unwrap() {
        assert_eq!(
            normalize_text(c[0].as_str().unwrap()),
            c[1].as_str().unwrap(),
            "{c}"
        );
    }
    for c in g["pares"].as_array().unwrap() {
        assert_eq!(
            is_similar(c[0].as_str().unwrap(), c[1].as_str().unwrap()),
            c[2].as_bool().unwrap(),
            "{c}"
        );
    }
}

#[test]
fn procura_nas_linhas_como_o_python() {
    let g = golden();
    let linhas: Vec<Vec<OcrWord>> = g["linhas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            l.as_array()
                .unwrap()
                .iter()
                .filter_map(|p| {
                    OcrWord::new(
                        p[0].as_str().unwrap(),
                        p[1].as_i64().unwrap(),
                        p[2].as_i64().unwrap(),
                        p[3].as_i64().unwrap(),
                        p[4].as_i64().unwrap(),
                    )
                })
                .collect()
        })
        .collect();
    let alvos: Vec<String> = g["alvos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().to_string())
        .collect();
    let hits = find_text_exact_words(&linhas, &alvos);
    let esperado = g["hits"].as_array().unwrap();
    assert_eq!(hits.len(), esperado.len(), "{hits:?}");
    for (h, e) in hits.iter().zip(esperado) {
        assert_eq!(
            (h.x, h.y, h.w, h.h, h.label.as_str()),
            (
                e[0].as_i64().unwrap(),
                e[1].as_i64().unwrap(),
                e[2].as_i64().unwrap(),
                e[3].as_i64().unwrap(),
                e[4].as_str().unwrap()
            )
        );
    }
}

#[test]
fn modo_auto_acha_o_texto_dentro_da_linha() {
    let linha = vec![
        OcrWord::new("Clique", 10, 20, 50, 12).unwrap(),
        OcrWord::new("AQUI,", 70, 20, 40, 12).unwrap(),
        OcrWord::new("para", 120, 20, 30, 12).unwrap(),
        OcrWord::new("Continuar!", 160, 20, 80, 12).unwrap(),
    ];
    let outra = vec![OcrWord::new("Sair", 10, 100, 30, 12).unwrap()];
    let hits = find_text_in_line(
        &[linha, outra],
        &[
            "continuar".to_string(),
            "aqui para".to_string(),
            "entrar".to_string(),
        ],
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(
        (hits[0].x, hits[0].y, hits[0].w, hits[0].h),
        (10, 20, 230, 12)
    );
}
