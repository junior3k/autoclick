//! Game profile management, atomic batch switching, Roblox log detection, and stats.

use crate::ports::AppEvent;
use crate::state::AppContext;
use autoclick_domain::config::get_bool;
use autoclick_domain::games::{
    GAME_OPTION_KEYS, GENERAL_SLUG, GameProfile, game_statistics, parse_id_list, slugify_game_name,
    statistics_to_csv,
};
use autoclick_storage::config_store::update_many;
use autoclick_storage::games_store::{
    collect_roblox_clues, detect_game_from_logs, games_root_dir, list_games, move_game_to_trash,
    read_game, reason_no_ids, save_game,
};
use autoclick_storage::history_store::{history_file_path, read_sessions};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use specta::Type;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DetectGameResult {
    pub slug: Option<String>,
    pub detected_id: String,
    pub message: String,
}

#[must_use]
pub fn list_all_games(ctx: &AppContext) -> Vec<GameProfile> {
    list_games(&games_root_dir(&ctx.base_dir))
}

/// Switches the active game and applies all per-game saved options in a single atomic write.
pub fn switch_game_with_reason(
    ctx: &AppContext,
    slug: &str,
    reason: &str,
) -> Result<GameProfile, String> {
    let root = games_root_dir(&ctx.base_dir);
    let target_slug = if slug.trim().is_empty() {
        GENERAL_SLUG
    } else {
        slug.trim()
    };
    let game = read_game(target_slug, &root)
        .ok_or_else(|| format!("Jogo '{target_slug}' não encontrado."))?;

    let mut updates: Vec<(String, Value)> = Vec::with_capacity(GAME_OPTION_KEYS.len() + 1);
    updates.push(("jogo".into(), json!(game.slug)));
    for key in GAME_OPTION_KEYS {
        if let Some(val) = game.opcoes.get(key) {
            updates.push((key.to_string(), val.clone()));
        }
    }
    update_many(&ctx.config_path(), updates).map_err(|e| e.to_string())?;
    let suffix = if reason.is_empty() {
        String::new()
    } else {
        format!(" ({reason})")
    };
    ctx.emit_log("jogos", format!("🎮 Jogo: {}{suffix}", game.nome));
    ctx.events.emit(AppEvent::GameChanged {
        slug: game.slug.clone(),
        nome: game.nome.clone(),
    });
    Ok(game)
}

/// Switches the active game and applies all per-game saved options in a single atomic write.
pub fn switch_game(ctx: &AppContext, slug: &str) -> Result<GameProfile, String> {
    switch_game_with_reason(ctx, slug, "")
}

pub fn create_game(ctx: &AppContext, nome: &str, ids_csv: &str) -> Result<GameProfile, String> {
    let trimmed = nome.trim();
    if trimmed.is_empty() {
        return Err("Informe o nome do jogo.".into());
    }
    let root = games_root_dir(&ctx.base_dir);
    let base_slug = slugify_game_name(trimmed);
    let mut slug = base_slug.clone();
    let mut k = 2;
    while read_game(&slug, &root).is_some() {
        slug = format!("{base_slug}-{k}");
        k += 1;
    }
    let mut game = GameProfile::new(&slug, trimmed);
    game.ids = parse_id_list(ids_csv);
    save_game(&game, &root).map_err(|e| e.to_string())?;
    Ok(game)
}

pub fn update_game(
    ctx: &AppContext,
    slug: &str,
    nome: &str,
    ids_csv: &str,
    assinatura_csv: &str,
    opcoes: Option<Map<String, Value>>,
) -> Result<GameProfile, String> {
    let root = games_root_dir(&ctx.base_dir);
    let mut game =
        read_game(slug, &root).ok_or_else(|| format!("Jogo '{slug}' não encontrado."))?;
    if !nome.trim().is_empty() {
        game.nome = nome.trim().to_string();
    }
    game.ids = parse_id_list(ids_csv);
    game.assinatura = parse_id_list(assinatura_csv);
    let saved_options = opcoes.is_some();
    if let Some(opts) = opcoes {
        game.opcoes = opts;
    }
    save_game(&game, &root).map_err(|e| e.to_string())?;
    if saved_options {
        ctx.emit_log(
            "jogos",
            format!(
                "✔ Opções guardadas em “{}” (intervalo, variação, rigor, som…).",
                game.nome
            ),
        );
    }
    Ok(game)
}

pub fn delete_game(ctx: &AppContext, slug: &str) -> Result<bool, String> {
    let root = games_root_dir(&ctx.base_dir);
    let nome = read_game(slug, &root).map_or_else(|| slug.to_string(), |g| g.nome);
    let moved = move_game_to_trash(slug, &root).map_err(|e| e.to_string())?;
    if moved.is_some() && ctx.active_game_slug() == slug {
        let _ = switch_game(ctx, GENERAL_SLUG);
    }
    if let Some(ref onde) = moved {
        ctx.emit_log(
            "jogos",
            format!(
                "✔ “{nome}” foi para {} (apague essa pasta se quiser liberar espaço).",
                onde.display()
            ),
        );
    }
    Ok(moved.is_some())
}

#[must_use]
pub fn detect_roblox_game(ctx: &AppContext, log_dir: Option<&Path>) -> DetectGameResult {
    let games = list_all_games(ctx);
    let (slug, id) = detect_game_from_logs(&games, log_dir);
    let message = match (&slug, id.is_empty()) {
        (Some(s), _) => format!("Jogo detectado pelos logs: {s} (id {id})."),
        (None, false) => format!("Jogo com id {id} ainda não está cadastrado."),
        (None, true) => reason_no_ids(log_dir),
    };
    DetectGameResult {
        slug,
        detected_id: id,
        message,
    }
}

#[must_use]
pub fn roblox_clues(log_dir: Option<&Path>) -> String {
    collect_roblox_clues(log_dir, 20)
}

#[must_use]
pub fn get_game_statistics(ctx: &AppContext) -> Vec<Value> {
    let sessions: Vec<Value> = read_sessions(&history_file_path(&ctx.base_dir))
        .into_iter()
        .map(Value::Object)
        .collect();
    game_statistics(&sessions)
}

pub fn export_game_statistics_csv(ctx: &AppContext, dest: &Path) -> Result<(), String> {
    let sessions: Vec<Value> = read_sessions(&history_file_path(&ctx.base_dir))
        .into_iter()
        .map(Value::Object)
        .collect();
    let names: HashMap<String, String> = list_all_games(ctx)
        .into_iter()
        .map(|g| (g.slug, g.nome))
        .collect();
    let csv = statistics_to_csv(&sessions, &names);
    std::fs::write(dest, csv.as_bytes()).map_err(|e| format!("{}: {e}", dest.display()))
}

pub fn spawn_roblox_watcher(ctx: Arc<AppContext>) {
    let _ = std::thread::Builder::new()
        .name("autoclick-roblox-watch".into())
        .spawn(move || {
            let mut visto = String::new();
            let mut avisado = String::new();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(10));
                let cfg = ctx.load_config();
                if !get_bool(&cfg, "detectar_jogo", false)
                    || ctx.run.running.load(Ordering::SeqCst)
                {
                    continue;
                }
                let games = list_all_games(&ctx);
                let (slug, id) = detect_game_from_logs(&games, None);
                let novo = !id.is_empty() && id != visto;
                if !id.is_empty() {
                    visto.clone_from(&id);
                }
                match slug {
                    Some(s) if novo && s != ctx.active_game_slug() => {
                        let _ = switch_game_with_reason(&ctx, &s, "detectado pelos logs do Roblox");
                    }
                    None if !id.is_empty() && id != avisado => {
                        avisado.clone_from(&id);
                        ctx.emit_log(
                            "jogos",
                            format!(
                                "ℹ Jogo novo nos logs do Roblox (ids {id}). Cadastre em Jogos › “Cadastrar o jogo detectado”."
                            ),
                        );
                    }
                    _ => {}
                }
            }
        });
}
