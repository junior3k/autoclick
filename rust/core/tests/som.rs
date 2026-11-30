use autoclick_core::som::*;
use serde_json::Value;

#[test]
fn mesmos_wavs_do_python() {
    let g: Value = serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/som.json")).unwrap()).unwrap();
    let passo = g["passo"].as_u64().unwrap() as usize;
    let casos = g["casos"].as_array().unwrap();
    assert_eq!(casos.len(), 48);
    for c in casos {
        let (tipo, ev, vol) = (c["tipo"].as_str().unwrap(), c["evento"].as_str().unwrap(), c["volume"].as_f64().unwrap());
        let wav = gerar_wav(vol, tipo, ev);
        let esperado_n = c["n"].as_u64().unwrap() as usize;
        assert_eq!((wav.len() - 44) / 2, esperado_n, "tamanho {tipo}/{ev}");
        let cab: String = wav[..44].iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(cab, c["cabecalho"].as_str().unwrap(), "cabeçalho {tipo}/{ev}");
        for (k, v) in c["amostras"].as_array().unwrap().iter().enumerate() {
            let i = 44 + k * passo * 2;
            let got = i16::from_le_bytes([wav[i], wav[i + 1]]) as i64;
            assert!((got - v.as_i64().unwrap()).abs() <= 1, "{tipo}/{ev}/{vol} amostra {}: {got} vs {v}", k * passo);
        }
    }
}

#[test]
fn grupos_e_padroes() {
    let s = Som::default();
    assert!(s.wav("gravar_inicio", false).is_some() && s.wav("repro_fim", false).is_some());
    assert!(s.wav("volta", false).is_none() && s.wav("tique", false).is_none());
    assert!(s.wav("volta", true).is_some(), "forçar toca mesmo desligado");
    let mut cfg = serde_json::Map::new();
    cfg.insert("som_volta".into(), true.into());
    cfg.insert("som_tipo".into(), "gota".into());
    cfg.insert("som_volume".into(), 50.0.into());
    let s = Som::do_json(&cfg);
    assert!(s.wav("volta", false).is_some() && s.tipo == "gota" && s.volume == 50.0);
    let s = Som { tipo: "arquivo".into(), arquivo: "/nao/existe.wav".into(), ..Som::default() };
    assert!(s.wav("gravar_fim", false).unwrap().starts_with(b"RIFF"), "sem arquivo cai no som gerado");
}
