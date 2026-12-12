use autoclick_domain::sound::*;
use serde_json::Value;
use std::fmt::Write as _;

#[test]
fn mesmos_wavs_do_python() {
    let g: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/golden/som.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let passo = g["passo"].as_u64().unwrap() as usize;
    let casos = g["casos"].as_array().unwrap();
    assert_eq!(casos.len(), 48);
    for c in casos {
        let (tipo, ev, vol) = (
            c["tipo"].as_str().unwrap(),
            c["evento"].as_str().unwrap(),
            c["volume"].as_f64().unwrap(),
        );
        let wav = generate_wav(vol, tipo, ev);
        let esperado_n = c["n"].as_u64().unwrap() as usize;
        assert_eq!((wav.len() - 44) / 2, esperado_n, "tamanho {tipo}/{ev}");
        let mut cab = String::with_capacity(88);
        for b in &wav[..44] {
            let _ = write!(cab, "{b:02x}");
        }
        assert_eq!(
            cab,
            c["cabecalho"].as_str().unwrap(),
            "cabeçalho {tipo}/{ev}"
        );
        for (k, v) in c["amostras"].as_array().unwrap().iter().enumerate() {
            let i = 44 + k * passo * 2;
            let got = i16::from_le_bytes([wav[i], wav[i + 1]]) as i64;
            assert!(
                (got - v.as_i64().unwrap()).abs() <= 1,
                "{tipo}/{ev}/{vol} amostra {}: {got} vs {v}",
                k * passo
            );
        }
    }
}

#[test]
fn grupos_e_padroes() {
    let s = SoundSettings::default();
    assert!(s.wav_bytes("gravar_inicio", false, None).is_some());
    assert!(s.wav_bytes("repro_fim", false, None).is_some());
    assert!(s.wav_bytes("volta", false, None).is_none());
    assert!(s.wav_bytes("tique", false, None).is_none());
    assert!(s.wav_bytes("volta", true, None).is_some());
    let mut cfg = serde_json::Map::new();
    cfg.insert("som_volta".into(), true.into());
    cfg.insert("som_tipo".into(), "gota".into());
    cfg.insert("som_volume".into(), 50.0.into());
    let s = SoundSettings::from_json(&cfg);
    assert!(
        s.wav_bytes("volta", false, None).is_some()
            && s.kind == "gota"
            && (s.volume - 50.0).abs() < 1e-6
    );
    let s = SoundSettings {
        kind: "arquivo".into(),
        custom_file: "/nao/existe.wav".into(),
        ..SoundSettings::default()
    };
    assert!(
        s.wav_bytes("gravar_fim", false, None)
            .unwrap()
            .starts_with(b"RIFF")
    );
}
