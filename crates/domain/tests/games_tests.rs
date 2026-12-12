use autoclick_domain::games::*;
use serde_json::{Map, json};
use std::collections::HashMap;

#[test]
fn listas_de_ids() {
    assert_eq!(
        parse_id_list("123, 456; 123\n789"),
        vec!["123", "456", "789"]
    );
    assert_eq!(
        slugify_game_name("Tower Defense Simulator!"),
        "tower-defense-simulator"
    );
}

#[test]
fn so_vale_o_jogo_atual_e_nao_os_que_passaram_antes() {
    let tds = GameProfile {
        slug: "tds".into(),
        nome: "TDS".into(),
        ids: vec!["3260590327".into()],
        assinatura: vec![],
        opcoes: Map::default(),
    };
    let adopt = GameProfile {
        slug: "adopt".into(),
        nome: "Adopt Me".into(),
        ids: vec!["920587237".into()],
        assinatura: vec![],
        opcoes: Map::default(),
    };
    let log = "2026-01-01 Joining game placeId=3260590327 universeId=1176784616\n\
               2026-01-01 Teleporting to place 920587237\n\
               2026-01-01 Joining game placeId=920587237 universeId=383310974\n";
    let ids = extract_current_game_ids(log);
    assert_eq!(ids, vec!["920587237", "383310974"]);
    let (slug, id) = match_game_by_ids(&[tds, adopt], &ids);
    assert_eq!(slug.as_deref(), Some("adopt"));
    assert_eq!(id, "920587237");
}

#[test]
fn estatisticas_e_csv() {
    let sessions = vec![
        json!({"jogo": "tds", "duracao_seg": 120.0, "pausado_seg": 20.0, "partidas": 2, "total_acoes": 10, "cliques": {"play": 2}}),
        json!({"jogo": "", "duracao_seg": 30.0, "partidas": 0, "total_acoes": 3}),
    ];
    let stats = game_statistics(&sessions);
    assert_eq!(stats[0]["jogo"], json!("tds"));
    assert_eq!(stats[0]["segundos"], json!(100.0));
    assert_eq!(stats[0]["voltas"], json!(2));
    let mut names = HashMap::new();
    names.insert("tds".into(), "TDS".into());
    let csv = statistics_to_csv(&sessions, &names);
    assert!(csv.contains("TDS;1;100;2;"));
}
