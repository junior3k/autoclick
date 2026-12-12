use autoclick_domain::robustness::*;
use serde_json::json;

#[test]
fn report_text_and_json() {
    let mut r = SessionReport {
        inicio: "2026-01-01T12:00:00".into(),
        duracao: 12.34,
        pausado: 2.0,
        partidas: 3,
        total_acoes: 5,
        motivo: "concluído".into(),
        ..SessionReport::default()
    };
    r.cliques.insert("play".into(), 3);
    r.arrastos.insert("torre".into(), 2);
    r.falhas.insert("erro".into(), 1);
    let j = r.to_json_value();
    assert_eq!(j["duracao_seg"], json!(12.3));
    assert_eq!(j["partidas"], json!(3));
    assert!(r.to_text().contains("cliques: play=3"));
    assert!(
        r.format_for_path("out.md")
            .contains("# Relatório do autoclick")
    );
}

#[test]
fn webhook_discord_telegram_and_redaction() {
    let long = "x".repeat(2500);
    let req = build_webhook_request("https://discord.com/api/webhooks/secret", "T", &long).unwrap();
    let body: serde_json::Value = serde_json::from_str(&req.body).unwrap();
    assert_eq!(body["content"].as_str().unwrap().chars().count(), 1900);

    let tg = build_webhook_request("telegram:12345:ABC@999", "T", "oi").unwrap();
    assert_eq!(tg.url, "https://api.telegram.org/bot12345:ABC/sendMessage");
    assert!(build_webhook_request("ftp://bad", "T", "oi").is_err());

    let err = redact_secret(
        "falha em telegram:12345:ABC@999 com token 12345:ABC",
        "telegram:12345:ABC@999",
    );
    assert!(!err.contains("12345:ABC"));
}

#[test]
fn stall_detector_triggers_once_and_rearms() {
    let frame_a = vec![10u8; 48 * 48 * 3];
    let frame_b = vec![200u8; 48 * 48 * 3];
    let mut det = StallDetector::new(5.0);
    assert!(!det.observe(48, 48, &frame_a, 100.0));
    assert!(!det.observe(48, 48, &frame_a, 103.0));
    assert!(det.observe(48, 48, &frame_a, 108.0));
    assert!(!det.observe(48, 48, &frame_a, 110.0));
    // Screen changes -> rearms
    assert!(!det.observe(48, 48, &frame_b, 113.0));
    assert!(!det.observe(48, 48, &frame_b, 116.0));
    assert!(det.observe(48, 48, &frame_b, 121.0));
}
