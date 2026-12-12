use autoclick_domain::vision_types::CpuProfile;
use autoclick_vision::cache::TemplateCache;
use autoclick_vision::image_io::{BgrImage, decode_png, encode_png};
use autoclick_vision::matcher::{
    CorrelationMap, ScaleConfig, correlate, detect_images, detect_with_pool,
};
use autoclick_vision::pool::VisionPool;
use autoclick_vision::scene::{CachedPlane, Scene, bgr_planes, to_gray};
use serde_json::Value;
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/visao")
}

fn img(n: &str) -> BgrImage {
    decode_png(&std::fs::read(dir().join(n)).unwrap()).unwrap()
}

fn casos() -> Value {
    serde_json::from_str(&std::fs::read_to_string(dir().join("casos.json")).unwrap()).unwrap()
}

fn best(m: &CorrelationMap) -> (usize, usize, f32) {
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
    let cena_gray = CachedPlane::new(to_gray(&cena));
    let [cb, cg, cr] = bgr_planes(&cena);
    let cena_color = [
        CachedPlane::new(cb),
        CachedPlane::new(cg),
        CachedPlane::new(cr),
    ];
    let cena_color_refs = [&cena_color[0], &cena_color[1], &cena_color[2]];

    for (chave, t, gray) in [
        ("cor_a", &a, false),
        ("cor_b", &b, false),
        ("cinza_a", &a, true),
    ] {
        let m = if gray {
            correlate(&[&cena_gray], &[to_gray(t)]).unwrap()
        } else {
            correlate(&cena_color_refs, &bgr_planes(t)).unwrap()
        };
        let e = &c[chave];
        assert_eq!(m.w as u64, e["w"].as_u64().unwrap());
        assert_eq!(m.h as u64, e["h"].as_u64().unwrap());
        let (x, y, s) = best(&m);
        assert_eq!(
            (x as u64, y as u64),
            (e["x"].as_u64().unwrap(), e["y"].as_u64().unwrap()),
            "{chave}"
        );
        assert!(
            (f64::from(s) - e["score"].as_f64().unwrap()).abs() < 0.01,
            "{chave} {s}"
        );
        let am = e["amostra"].as_array().unwrap();
        assert!((f64::from(m.v[y * m.w + x]) - am[0].as_f64().unwrap()).abs() < 0.01);
        assert!((f64::from(m.v[0]) - am[1].as_f64().unwrap()).abs() < 0.01);
        let mid = (m.h / 2) * m.w + m.w / 2;
        assert!(
            (f64::from(m.v[mid]) - am[2].as_f64().unwrap()).abs() < 0.02,
            "{chave} meio {}",
            m.v[mid]
        );
    }
}

#[test]
fn acha_os_botoes() {
    let tpls = vec![
        ("a".to_string(), img("a.png")),
        ("b".to_string(), img("b.png")),
    ];
    let mut cfg = ScaleConfig::default();
    let pool = VisionPool::new(CpuProfile::Normal);
    let hits = detect_with_pool(&pool, img("cena.png"), &tpls, 0.8, &mut cfg, 0.0);
    let a = hits.iter().find(|h| h.label == "a").expect("a");
    let b = hits.iter().find(|h| h.label == "b").expect("b");
    assert_eq!((a.x, a.y), (150, 100));
    assert_eq!((b.x, b.y), (600, 300));
    assert!(a.score > 0.99);
}

#[test]
fn acha_em_escala_menor() {
    let tpls = vec![
        ("a".to_string(), img("a.png")),
        ("b".to_string(), img("b.png")),
    ];
    let mut cfg = ScaleConfig::default();
    let hits = detect_images(img("cena07.png"), &tpls, 0.8, &mut cfg, 0.0);
    let a = hits.iter().find(|h| h.label == "a").expect("a");
    let b = hits.iter().find(|h| h.label == "b").expect("b");
    assert!((a.x - 105).abs() <= 3 && (a.y - 70).abs() <= 3, "{a:?}");
    assert!((b.x - 420).abs() <= 3 && (b.y - 210).abs() <= 3, "{b:?}");
    let e = cfg.current_scale().unwrap();
    assert!((e - 0.7).abs() < 0.04, "escala {e}");
}

#[test]
fn nada_quando_nao_ha() {
    let mut cfg = ScaleConfig::default();
    let empty = BgrImage::new(300, 200);
    let tpls = vec![("a".to_string(), img("a.png"))];
    assert!(detect_images(empty, &tpls, 0.8, &mut cfg, 0.0).is_empty());
}

#[test]
fn vision_pool_caps_threads_by_profile() {
    let cores = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
    let pool = VisionPool::new(CpuProfile::Leve);
    assert_eq!(pool.current_threads(), CpuProfile::Leve.max_threads(cores));
    pool.set_profile(CpuProfile::Normal);
    assert_eq!(
        pool.current_threads(),
        CpuProfile::Normal.max_threads(cores)
    );
    pool.set_profile(CpuProfile::Rapido);
    assert_eq!(
        pool.current_threads(),
        CpuProfile::Rapido.max_threads(cores)
    );
}

#[test]
fn scene_integrals_are_cached_once() {
    let scene = Scene::new(img("cena.png"));
    assert!(!scene.gray.has_cached_integrals());
    let _ = correlate(&[scene.gray.as_ref()], &[to_gray(&img("a.png"))]);
    assert!(scene.gray.has_cached_integrals());
}

#[test]
fn template_cache_reuses_and_invalidates_on_change() {
    let tmp = std::env::temp_dir().join(format!("ac_tpl_cache_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let path = tmp.join("btn.png");

    let mut img1 = BgrImage::new(16, 16);
    img1.set_pixel(0, 0, [10, 20, 30]);
    std::fs::write(&path, encode_png(&img1).unwrap()).unwrap();

    let cache = TemplateCache::new();
    let first = cache.load_png(&path).unwrap();
    let second = cache.load_png(&path).unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &second));

    // Change content & size so metadata triggers invalidation
    let mut img2 = BgrImage::new(24, 24);
    img2.set_pixel(0, 0, [200, 100, 50]);
    std::fs::write(&path, encode_png(&img2).unwrap()).unwrap();
    let third = cache.load_png(&path).unwrap();
    assert!(!std::sync::Arc::ptr_eq(&first, &third));
    assert_eq!(third.w, 24);
    let _ = std::fs::remove_dir_all(&tmp);
}
