use autoclick_domain::crypto::*;
use serde_json::Value;

fn golden() -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/golden/cripto.json"
        ))
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn hashes_iguais_ao_python() {
    for c in golden()["hashes"].as_array().unwrap() {
        let d = hex_decode(c["dado"].as_str().unwrap()).unwrap();
        assert_eq!(
            sha256_hex(&d),
            c["sha256"].as_str().unwrap(),
            "sha256 de {} bytes",
            d.len()
        );
    }
}

#[test]
fn assinaturas_iguais_ao_python() {
    let g = golden();
    let casos = g["assinaturas"].as_array().unwrap();
    assert!(casos.len() >= 30);
    for (i, c) in casos.iter().enumerate() {
        let (p, m, s) = (
            c["pub"].as_str().unwrap(),
            hex_decode(c["msg"].as_str().unwrap()).unwrap(),
            c["sig"].as_str().unwrap(),
        );
        assert_eq!(
            verify_ed25519(p, &m, s).unwrap_or(false),
            c["ok"].as_bool().unwrap(),
            "caso {i}"
        );
    }
}

#[test]
fn entradas_invalidas_sao_recusadas() {
    assert!(verify_ed25519("00", b"x", "00").is_err());
    assert!(hex_decode("abc").is_err());
    assert!(hex_decode("zz").is_err());
    assert_eq!(hex_decode(" 0aFf ").unwrap(), [10, 255]);
}
