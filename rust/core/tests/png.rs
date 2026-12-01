use autoclick_core::png::{ler, escrever, Img};
use serde_json::Value;
use std::fs;

#[test]
fn le_png_igual_ao_opencv() {
    let base = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/png/");
    let casos: Vec<Value> = serde_json::from_str(&fs::read_to_string(format!("{base}casos.json")).unwrap()).unwrap();
    for c in casos {
        let nome = c["arquivo"].as_str().unwrap();
        let img = ler(&fs::read(format!("{base}{nome}")).unwrap()).unwrap_or_else(|e| panic!("{nome}: {e}"));
        assert_eq!((img.w as i64, img.h as i64), (c["w"].as_i64().unwrap(), c["h"].as_i64().unwrap()), "{nome}");
        let tolera = if nome == "rgb16.png" { 1 } else { 0 };
        let amostra: Vec<i64> = c["amostra"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
        let mut got = Vec::new();
        for y in (0..img.h).step_by(7) {
            for x in (0..img.w).step_by(5) {
                got.extend(img.pixel(x, y).map(i64::from));
            }
        }
        assert_eq!(got.len(), amostra.len(), "{nome}");
        for (a, b) in got.iter().zip(&amostra) {
            assert!((a - b).abs() <= tolera, "{nome}: amostra {a} != {b}");
        }
        if let Some(todos) = c["bgr"].as_array() {
            let esp: Vec<i64> = todos.iter().map(|v| v.as_i64().unwrap()).collect();
            let g: Vec<i64> = img.bgr.iter().map(|&v| i64::from(v)).collect();
            for (i, (a, b)) in g.iter().zip(&esp).enumerate() {
                assert!((a - b).abs() <= tolera, "{nome}: byte {i}: {a} != {b}");
            }
        } else if tolera == 0 && c.get("descarta_alfa").is_none() {
            assert_eq!(img.bgr.iter().map(|&v| i64::from(v)).sum::<i64>(), c["soma"].as_i64().unwrap(), "{nome}");
        }
    }
}

#[test]
fn escreve_e_le_de_volta() {
    let mut img = Img::nova(70, 40);
    for y in 0..40 {
        for x in 0..70 {
            img.definir(x, y, [(x * 3) as u8, (y * 5) as u8, ((x + y) * 2) as u8]);
        }
    }
    let png = escrever(&img);
    assert_eq!(ler(&png).unwrap(), img);
    assert!(ler(b"nao e png").is_err());
    assert!(ler(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0, 0]).unwrap_err().contains("PNG"));
}
