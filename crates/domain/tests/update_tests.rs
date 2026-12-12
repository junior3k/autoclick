use autoclick_domain::update::*;
use serde_json::Value;

fn g() -> Value {
    let t: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/golden/cripto.json"
        ))
        .unwrap(),
    )
    .unwrap();
    t["manifesto"].clone()
}

#[test]
fn versoes() {
    assert!(
        is_newer_version("0.10.0", "0.9.9")
            && is_newer_version("v1.0.1", "1.0")
            && !is_newer_version("1.0", "1.0.0")
            && !is_newer_version("0.21.0", "0.21.0")
    );
    assert!(is_newer_version("0.22.0-beta", "0.21.5"));
    assert_eq!(version_tuple("v0.16.0"), vec![0, 16, 0]);
}

#[test]
fn urls() {
    assert!(
        is_allowed_url("https://ac.cabro.me/manifesto.json")
            && !is_allowed_url("http://ac.cabro.me/x")
            && !is_allowed_url("ftp://x/y")
    );
    assert!(
        is_allowed_url("http://127.0.0.1:8000/x")
            && is_allowed_url("http://localhost/x")
            && !is_allowed_url("https:///x")
    );
    let srv = "https://ac.cabro.me";
    assert!(is_allowed_package_url(
        "https://github.com/o/r/releases/download/v1/a.exe",
        srv
    ));
    assert!(is_allowed_package_url(
        "https://objects.githubusercontent.com/x",
        srv
    ));
    assert!(is_allowed_package_url(
        "https://ac.cabro.me/baixar/a.exe",
        srv
    ));
    assert!(!is_allowed_package_url("https://evil.example/a.exe", srv));
    assert!(!is_allowed_package_url(
        "https://github.com.evil.example/a.exe",
        srv
    ));
    assert!(!is_allowed_package_url(
        "https://user@evil.example/github.com",
        srv
    ));
}

#[test]
fn manifesto_assinado_pelo_python() {
    let m = g();
    let (pubk, texto, srv) = (
        m["pub"].as_str().unwrap(),
        m["texto"].as_str().unwrap(),
        m["servidor"].as_str().unwrap(),
    );
    let o = evaluate_manifest(texto, "0.21.0", pubk, srv).unwrap();
    assert!(
        o.has_update
            && !o.mandatory
            && o.version == "0.22.0"
            && o.channel == "estavel"
            && o.message == "Olá do servidor"
    );
    assert_eq!(o.size, 5_123_456);
    assert!(o.notes.contains("Atualizador"));
    assert!(
        evaluate_manifest(texto, "0.20.0", pubk, srv)
            .unwrap()
            .mandatory
    );
    for v in ["0.22.0", "0.30.0"] {
        let o = evaluate_manifest(texto, v, pubk, srv).unwrap();
        assert!(!o.has_update && o.message == "Olá do servidor");
    }
    let outra = "00".repeat(32);
    assert!(
        evaluate_manifest(texto, "0.21.0", &outra, srv)
            .unwrap_err()
            .contains("ASSINATURA INVÁLIDA")
    );
    assert!(
        evaluate_manifest(&texto.replace("5123456", "5123457"), "0.21.0", pubk, srv)
            .unwrap_err()
            .contains("ASSINATURA INVÁLIDA")
    );
    assert!(
        evaluate_manifest(
            &texto.replace("\"sha256\": \"", "\"sha256\": \"0"),
            "0.21.0",
            pubk,
            srv
        )
        .is_err()
    );
    assert!(
        evaluate_manifest(texto, "0.21.0", "", srv)
            .unwrap_err()
            .contains("chave de confiança")
    );
    assert!(
        !evaluate_manifest(texto, "0.22.0", "", srv)
            .unwrap()
            .has_update
    );
    let ruim = texto.replace("github.com/junior3k", "evil.example/junior3k");
    assert!(
        evaluate_manifest(&ruim, "0.21.0", pubk, srv)
            .unwrap_err()
            .contains("não permitido")
    );
    assert!(evaluate_manifest("não é json", "0.21.0", pubk, srv).is_err());
    assert!(evaluate_manifest("[]", "0.21.0", pubk, srv).is_err());
    assert!(
        !evaluate_manifest("{\"atualizacoes\": {\"exe\": {}}}", "0.21.0", pubk, srv)
            .unwrap()
            .has_update
    );
    assert!(
        evaluate_manifest(
            "{\"atualizacoes\": {\"rust-exe\": {\"versao\": \"9\"}}}",
            "0.21.0",
            pubk,
            srv
        )
        .unwrap_err()
        .contains("incompleto")
    );
}

#[test]
fn confere_o_pacote_baixado() {
    let m = g();
    let o = evaluate_manifest(
        m["texto"].as_str().unwrap(),
        "0.21.0",
        m["pub"].as_str().unwrap(),
        m["servidor"].as_str().unwrap(),
    )
    .unwrap();
    assert!(
        verify_downloaded_package(b"exe novo", &o)
            .unwrap_err()
            .contains("incompleto")
    );
    let ok = UpdateOffer {
        size: 8,
        sha256: m["sha_do_exe"].as_str().unwrap().into(),
        ..o
    };
    assert!(verify_downloaded_package(b"exe novo", &ok).is_ok());
    assert!(
        verify_downloaded_package(b"exe NOVO", &ok)
            .unwrap_err()
            .contains("SHA-256")
    );
}

#[test]
fn partes_de_urls() {
    assert_eq!(
        parse_url_parts("https://ac.cabro.me/manifesto.json"),
        Some((true, "ac.cabro.me".into(), 443, "/manifesto.json".into()))
    );
    assert_eq!(
        parse_url_parts("http://127.0.0.1:8000"),
        Some((false, "127.0.0.1".into(), 8000, "/".into()))
    );
    assert_eq!(
        parse_url_parts("https://github.com/o/r/releases/download/v1/a.exe?x=1#f"),
        Some((
            true,
            "github.com".into(),
            443,
            "/o/r/releases/download/v1/a.exe?x=1".into()
        ))
    );
    assert_eq!(
        parse_url_parts("https://u:p@h.com:8443/a"),
        Some((true, "h.com".into(), 8443, "/a".into()))
    );
    assert_eq!(parse_url_parts("ftp://x/y"), None);
    assert_eq!(parse_url_parts("https:///x"), None);
    assert_eq!(parse_url_parts("https://h.com:abc/"), None);
}

#[test]
fn site_sem_novidade_nao_esconde_a_release_do_github() {
    let nada = UpdateOffer::default();
    let nova = UpdateOffer {
        has_update: true,
        version: "0.29.0".into(),
        ..UpdateOffer::default()
    };
    assert_eq!(
        pick_offer(vec![Ok(nada.clone()), Ok(nova.clone())])
            .unwrap()
            .version,
        "0.29.0"
    );
    let o = pick_offer(vec![Ok(nada), Err("timeout".into())]).unwrap();
    assert!(!o.has_update && o.failures == vec!["timeout".to_string()]);
    assert_eq!(
        pick_offer(vec![Err("a".into()), Err("b".into())]).unwrap_err(),
        vec!["a", "b"]
    );
}
