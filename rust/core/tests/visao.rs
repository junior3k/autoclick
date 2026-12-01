use autoclick_core::png;
use autoclick_core::visao::{cinza, correlacao, detectar_imagens, planos, ConfigEscala};
use serde_json::Value;
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/visao")
}
fn img(n: &str) -> png::Img {
    png::ler(&std::fs::read(dir().join(n)).unwrap()).unwrap()
}
fn casos() -> Value {
    serde_json::from_str(&std::fs::read_to_string(dir().join("casos.json")).unwrap()).unwrap()
}

fn melhor(m: &autoclick_core::visao::Mapa) -> (usize, usize, f32) {
    let (mut mx, mut p) = (f32::MIN, 0);
    for (i, &v) in m.v.iter().enumerate() {
        if v > mx {
            mx = v;
            p = i;
        }
    }
    (p % m.w, p / m.w, mx)
}

#[test]
fn correlacao_igual_ao_opencv() {
    let c = casos();
    let (cena, a, b) = (img("cena.png"), img("a.png"), img("b.png"));
    for (chave, t, gray) in [("cor_a", &a, false), ("cor_b", &b, false), ("cinza_a", &a, true)] {
        let m = if gray {
            correlacao(&[cinza(&cena)], &[cinza(t)]).unwrap()
        } else {
            correlacao(&planos(&cena), &planos(t)).unwrap()
        };
        let e = &c[chave];
        assert_eq!(m.w as u64, e["w"].as_u64().unwrap());
        assert_eq!(m.h as u64, e["h"].as_u64().unwrap());
        let (x, y, s) = melhor(&m);
        assert_eq!((x as u64, y as u64), (e["x"].as_u64().unwrap(), e["y"].as_u64().unwrap()), "{chave}");
        assert!((f64::from(s) - e["score"].as_f64().unwrap()).abs() < 0.01, "{chave} {s}");
        let am = e["amostra"].as_array().unwrap();
        let (cx, cy) = (x, y);
        assert!((f64::from(m.v[cy * m.w + cx]) - am[0].as_f64().unwrap()).abs() < 0.01);
        assert!((f64::from(m.v[0]) - am[1].as_f64().unwrap()).abs() < 0.01);
        let meio = (m.h / 2) * m.w + m.w / 2;
        assert!((f64::from(m.v[meio]) - am[2].as_f64().unwrap()).abs() < 0.02, "{chave} meio {}", m.v[meio]);
    }
}

#[test]
fn acha_os_botoes() {
    let tpls = vec![("a".to_string(), img("a.png")), ("b".to_string(), img("b.png"))];
    let mut cfg = ConfigEscala::default();
    let hits = detectar_imagens(img("cena.png"), &tpls, 0.8, &mut cfg, 0.0);
    let a = hits.iter().find(|h| h.rotulo == "a").expect("a");
    let b = hits.iter().find(|h| h.rotulo == "b").expect("b");
    assert_eq!((a.x, a.y), (150, 100));
    assert_eq!((b.x, b.y), (600, 300));
    assert!(a.score > 0.99);
}

#[test]
fn acha_em_escala_menor() {
    let tpls = vec![("a".to_string(), img("a.png")), ("b".to_string(), img("b.png"))];
    let mut cfg = ConfigEscala::default();
    let hits = detectar_imagens(img("cena07.png"), &tpls, 0.8, &mut cfg, 0.0);
    let a = hits.iter().find(|h| h.rotulo == "a").expect("a");
    let b = hits.iter().find(|h| h.rotulo == "b").expect("b");
    assert!((a.x - 105).abs() <= 3 && (a.y - 70).abs() <= 3, "{a:?}");
    assert!((b.x - 420).abs() <= 3 && (b.y - 210).abs() <= 3, "{b:?}");
    let e = cfg.escala_atual().unwrap();
    assert!((e - 0.7).abs() < 0.04, "escala {e}");
}

#[test]
fn nada_quando_nao_ha() {
    let mut cfg = ConfigEscala::default();
    let vazio = png::Img::nova(300, 200);
    let tpls = vec![("a".to_string(), img("a.png"))];
    assert!(detectar_imagens(vazio, &tpls, 0.8, &mut cfg, 0.0).is_empty());
}
