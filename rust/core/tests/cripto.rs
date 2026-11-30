use autoclick_core::cripto::*;
use serde_json::Value;

fn golden() -> Value {
    serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/cripto.json")).unwrap()).unwrap()
}

#[test]
fn hashes_iguais_ao_python() {
    for c in golden()["hashes"].as_array().unwrap() {
        let d = de_hex(c["dado"].as_str().unwrap()).unwrap();
        assert_eq!(hex(&sha256(&d)), c["sha256"].as_str().unwrap(), "sha256 de {} bytes", d.len());
        assert_eq!(hex(&sha512(&d)), c["sha512"].as_str().unwrap(), "sha512 de {} bytes", d.len());
    }
}

#[test]
fn assinaturas_iguais_ao_python() {
    let g = golden();
    let casos = g["assinaturas"].as_array().unwrap();
    assert!(casos.len() >= 30);
    for (i, c) in casos.iter().enumerate() {
        let (p, m, s) = (c["pub"].as_str().unwrap(), de_hex(c["msg"].as_str().unwrap()).unwrap(), c["sig"].as_str().unwrap());
        assert_eq!(ed25519_verificar_hex(p, &m, s), c["ok"].as_bool().unwrap(), "caso {i}");
    }
}

#[test]
fn entradas_invalidas_sao_recusadas() {
    assert!(!ed25519_verificar(&[0; 31], b"x", &[0; 64]));
    assert!(!ed25519_verificar(&[0; 32], b"x", &[0; 63]));
    assert!(!ed25519_verificar_hex("zz", b"x", "00"));
    assert!(de_hex("abc").is_none() && de_hex("zz").is_none() && de_hex(" 0aFf ").unwrap() == [10, 255]);
}
