use autoclick_domain::games::GameProfile;
use autoclick_domain::history::SessionRecord;
use autoclick_storage::buttons_store::*;
use autoclick_storage::config_store::*;
use autoclick_storage::games_store::*;
use autoclick_storage::history_store::*;
use autoclick_storage::paths::*;
use autoclick_storage::scripts_store::*;
use serde_json::{Map, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ac_storage_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn migra_arquivos_soltos_sem_sobrescrever() {
    let d = temp_dir("pastas");
    fs::write(d.join("autoclick_gui.json"), r#"{"tema":"claro"}"#).unwrap();
    fs::write(d.join("rotina.json"), r#"{"itens":[]}"#).unwrap();
    fs::create_dir_all(d.join("gravacoes")).unwrap();
    fs::write(d.join("gravacoes/farm.json"), r#"{"eventos":[]}"#).unwrap();

    let moved = migrate_legacy_layout(&d);
    assert_eq!(moved.len(), 3);
    assert!(config_json_path(&d).is_file());
    assert!(general_routine_path(&d).is_file());
    assert!(general_game_dir(&d).join("gravacoes/farm.json").is_file());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn batch_config_update_persists_valid_keys_atomically() {
    let d = temp_dir("cfg");
    let cfg_path = config_json_path(&d);
    let changed = update_many(
        &cfg_path,
        [
            ("jogo".into(), json!("tds")),
            ("perfil_cpu".into(), json!("leve")),
            ("captura_modo".into(), json!("wgc")),
            ("chave_desconhecida".into(), json!("ignorar")),
        ],
    )
    .unwrap();
    assert!(changed);
    let loaded = load_config(&cfg_path);
    assert_eq!(loaded["jogo"], json!("tds"));
    assert_eq!(loaded["perfil_cpu"], json!("leve"));
    assert_eq!(loaded["captura_modo"], json!("wgc"));
    assert!(!loaded.contains_key("chave_desconhecida"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn per_game_undo_stack_is_isolated() {
    let d = temp_dir("undo");
    let game_a = d.join("jogos/a/botoes.json");
    let game_b = d.join("jogos/b/botoes.json");

    let mut undo = PerGameUndoStack::new(20);
    let mut snap_a = Map::new();
    snap_a.insert("play".into(), json!({"acao": "clicar"}));
    undo.push(&game_a, snap_a.clone());

    let mut snap_b = Map::new();
    snap_b.insert("skip".into(), json!({"acao": "clicar"}));
    undo.push(&game_b, snap_b.clone());

    assert!(undo.can_undo(&game_a));
    assert!(undo.can_undo(&game_b));
    assert_eq!(undo.pop(&game_a).unwrap(), snap_a);
    assert!(!undo.can_undo(&game_a));
    assert!(undo.can_undo(&game_b));
    assert_eq!(undo.pop(&game_b).unwrap(), snap_b);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn buttons_png_listing_and_validation() {
    let d = temp_dir("botoes");
    let dir = d.join("botoes");
    fs::create_dir_all(&dir).unwrap();
    let mut png = vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R',
    ];
    png.extend([0, 0, 0, 4, 0, 0, 0, 3]);
    png.extend([0u8; 8]);
    fs::write(dir.join("a.png"), &png).unwrap();
    fs::write(dir.join("b.png"), &png).unwrap();
    assert_eq!(png_dimensions(&png), Some((4, 3)));
    assert_eq!(list_png_names(&dir), vec!["a", "b"]);
    assert!(find_png_path(&dir, "a").is_some() && find_png_path(&dir, "zz").is_none());

    let cfg = d.join("botoes.json");
    assert!(
        validate_buttons_config(&cfg, &dir)[0]
            .1
            .contains("não existe")
    );
    let mut data = Map::new();
    data.insert("ghost".into(), json!({"acao": "clicar"}));
    save_buttons_raw(&cfg, &data).unwrap();
    let probs = validate_buttons_config(&cfg, &dir);
    assert!(probs.iter().any(|(_, m)| m.contains("ghost")));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn scripts_lifecycle_and_single_pass_list() {
    let d = temp_dir("scripts");
    let rot = d.join("rotina.json");
    fs::write(
        &rot,
        r#"{"itens":[{"tipo":"script","script":"a"}],"intervalos":[]}"#,
    )
    .unwrap();
    let (_, p) = create_script(&rot, "a").unwrap();
    fs::write(
        &p,
        r#"{"cauda":1.0,"eventos":[{"t":0.0,"tipo":"clique"},{"t":2.0,"tipo":"clique"}]}"#,
    )
    .unwrap();
    let list = list_scripts(&rot);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].nome, "a");
    assert_eq!(list[0].eventos, 2);
    assert_eq!(list[0].segundos, 3);

    let copy_name = duplicate_script(&rot, "a").unwrap().unwrap();
    assert_eq!(copy_name, "a_copia");
    let renamed = rename_script(&rot, "a", "b").unwrap();
    assert_eq!(renamed, "b");
    let loaded_rot = load_routine(&rot);
    assert_eq!(loaded_rot["itens"][0]["script"], json!("b"));

    // Import rejects invalid/empty recordings
    let bad = d.join("bad.json");
    fs::write(&bad, r#"{"eventos":[]}"#).unwrap();
    assert!(import_script(&rot, &bad).is_err());

    assert!(delete_script(&rot, "a_copia").unwrap());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn history_append_read_and_clear() {
    let d = temp_dir("hist");
    let arq = history_file_path(&d);
    assert!(read_sessions(&arq).is_empty());
    append_session(
        &arq,
        &SessionRecord {
            modo: "reproduzir".into(),
            motivo: "concluído".into(),
            jogo: "geral".into(),
            segundos: 12.34,
            pausado_seg: 1.0,
            acoes: 7,
            partidas: 2,
            cliques: BTreeMap::new(),
            arrastos: BTreeMap::new(),
            falhas: BTreeMap::new(),
        },
    )
    .unwrap();
    let s = read_sessions(&arq);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0]["total_acoes"], json!(7));
    assert_eq!(s[0]["partidas"], json!(2));
    clear_history(&arq).unwrap();
    assert!(read_sessions(&arq).is_empty());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn games_trash_and_roblox_log_dirs() {
    let d = temp_dir("jogos");
    let root = games_root_dir(&d);
    let g = GameProfile::new("tds", "TDS");
    save_game(&g, &root).unwrap();
    assert_eq!(list_games(&root).len(), 2);
    let trashed = move_game_to_trash("tds", &root).unwrap().unwrap();
    assert!(trashed.is_dir());
    // Moving general returns None
    assert!(move_game_to_trash("geral", &root).unwrap().is_none());

    let local = d.join("local");
    let normal_logs = local.join("Roblox/logs");
    let store_logs = local.join("Packages/ROBLOXCORPORATION.ROBLOX_123/LocalState/logs");
    fs::create_dir_all(&normal_logs).unwrap();
    fs::create_dir_all(&store_logs).unwrap();
    let cands = roblox_candidate_log_dirs(&local);
    assert!(cands.contains(&normal_logs));
    assert!(cands.contains(&store_logs));
    let _ = fs::remove_dir_all(&d);
}
