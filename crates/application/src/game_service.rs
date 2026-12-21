//! Game profile management, atomic batch switching, Roblox log & screen detection, and stats.

use crate::ports::AppEvent;
use crate::state::AppContext;
use autoclick_domain::config::{get_bool, get_free_text, get_number};
use autoclick_domain::games::{
    GAME_OPTION_KEYS, GENERAL_SLUG, GameProfile, game_statistics, match_game_by_ids, parse_id_list,
    slugify_game_name, statistics_to_csv,
};
use autoclick_storage::config_store::update_many;
use autoclick_storage::games_store::{
    collect_roblox_clues, current_roblox_ids, games_root_dir, list_games, move_game_to_trash,
    read_game, reason_no_ids, save_game,
};
use autoclick_storage::history_store::history_file_path;
use autoclick_vision::image_io::BgrImage;
use autoclick_vision::matcher::ScaleConfig;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use specta::Type;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DetectGameResult {
    pub slug: Option<String>,
    pub detected_id: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct RobloxSuggestedGame {
    pub ids: Vec<String>,
    pub nome: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DetectScreenResult {
    pub slug: Option<String>,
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

    if !game.is_general() {
        let _ = std::fs::create_dir_all(ctx.game_dir(&game.slug).join("botoes"));
    }

    let mut updates: Vec<(String, Value)> = Vec::with_capacity(GAME_OPTION_KEYS.len() + 1);
    updates.push((
        "jogo".into(),
        json!(if game.is_general() { "" } else { &game.slug }),
    ));
    for key in GAME_OPTION_KEYS {
        if let Some(val) = game.opcoes.get(key) {
            updates.push((key.to_string(), val.clone()));
        }
    }
    update_many(&ctx.config_path(), updates).map_err(|e| e.to_string())?;
    ctx.invalidate_config_cache();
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
    let _ = std::fs::create_dir_all(ctx.game_dir(&game.slug).join("botoes"));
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

/// Saves the current per-game option subset (`GAME_OPTION_KEYS`) into the active game's `jogo.json`.
pub fn save_game_options(ctx: &AppContext) -> Result<GameProfile, String> {
    let root = games_root_dir(&ctx.base_dir);
    let slug = ctx.active_game_slug();
    let mut game = read_game(&slug, &root).ok_or_else(|| "Jogo não encontrado.".to_string())?;
    let cfg = ctx.load_config();
    game.opcoes = GAME_OPTION_KEYS
        .iter()
        .filter_map(|k| cfg.get(*k).map(|v| ((*k).to_string(), v.clone())))
        .collect();
    save_game(&game, &root).map_err(|e| format!("Não consegui salvar: {e}"))?;
    ctx.emit_log(
        "jogos",
        format!(
            "✔ Opções guardadas em “{}” (intervalo, variação, rigor, som…).",
            game.nome
        ),
    );
    Ok(game)
}

pub fn delete_game(ctx: &AppContext, slug: &str) -> Result<bool, String> {
    let root = games_root_dir(&ctx.base_dir);
    let nome = read_game(slug, &root).map_or_else(|| slug.to_string(), |g| g.nome);
    let was_active = ctx.active_game_slug() == slug;
    if was_active {
        let _ = switch_game(ctx, GENERAL_SLUG);
    }
    let moved = move_game_to_trash(slug, &root).map_err(|e| e.to_string())?;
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

fn inspect_roblox_logs(
    ctx: &AppContext,
    log_dir: Option<&Path>,
) -> (Option<String>, String, Vec<String>) {
    let root = games_root_dir(&ctx.base_dir);
    let games = list_games(&root);
    let ids = current_roblox_ids(log_dir);
    let (slug, id) = if ids.is_empty() {
        (None, String::new())
    } else {
        match_game_by_ids(&games, &ids)
    };
    if let Some(ref s) = slug
        && let Some(mut g) = games
            .into_iter()
            .find(|g| g.slug == *s && !g.is_general())
    {
        let novos: Vec<String> = ids
            .iter()
            .filter(|x| !g.ids.contains(x))
            .cloned()
            .collect();
        if !novos.is_empty() {
            g.ids.extend(novos);
            let _ = save_game(&g, &root);
        }
    }
    (slug, id, ids)
}

#[must_use]
pub fn detect_roblox_game(ctx: &AppContext, log_dir: Option<&Path>) -> DetectGameResult {
    let (slug, id, _) = inspect_roblox_logs(ctx, log_dir);
    let root = games_root_dir(&ctx.base_dir);
    let message = if let Some(ref s) = slug {
        let nome = read_game(s, &root).map_or_else(|| s.clone(), |g| g.nome);
        if s != &ctx.active_game_slug() {
            if ctx.run.running.load(Ordering::SeqCst) {
                return DetectGameResult {
                    slug,
                    detected_id: id,
                    message: "Pare a função atual antes de trocar de jogo.".into(),
                };
            }
            if let Err(e) = switch_game_with_reason(ctx, s, "detectado pelos logs") {
                return DetectGameResult {
                    slug,
                    detected_id: id,
                    message: e,
                };
            }
        }
        format!("Reconhecido: {nome} (id {id}).")
    } else if !id.is_empty() {
        format!(
            "Os logs mostram o id {id}, que nenhum jogo cadastrado tem. Use “Cadastrar o jogo detectado”."
        )
    } else {
        format!(
            "Não achei o jogo nos logs: {}. A detecção é experimental; use a assinatura visual ou escolha à mão.",
            reason_no_ids(log_dir)
        )
    };
    DetectGameResult {
        slug,
        detected_id: id,
        message,
    }
}

fn parse_universe_id(json_text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json_text).ok()?;
    match v.get("universeId")? {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

fn parse_game_name(json_text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json_text).ok()?;
    let n = v
        .get("data")?
        .as_array()?
        .first()?
        .get("name")?
        .as_str()?
        .trim()
        .to_string();
    (!n.is_empty()).then_some(n)
}

fn fetch_roblox_json(ctx: &AppContext, url: &str) -> Option<String> {
    let resp = ctx.ports.http.get(url).ok()?;
    if resp.status < 200 || resp.status >= 300 || resp.body.len() > 200_000 {
        return None;
    }
    String::from_utf8(resp.body).ok()
}

fn lookup_roblox_game_name(ctx: &AppContext, ids: &[String]) -> Option<String> {
    let mut candidates: Vec<String> = Vec::new();
    for id in ids {
        let uni_url = format!("https://apis.roblox.com/universes/v1/places/{id}/universe");
        let uni = fetch_roblox_json(ctx, &uni_url)
            .and_then(|t| parse_universe_id(&t))
            .unwrap_or_else(|| id.clone());
        if !candidates.contains(&uni) {
            candidates.push(uni);
        }
    }
    candidates.iter().find_map(|u| {
        let games_url = format!("https://games.roblox.com/v1/games?universeIds={u}");
        fetch_roblox_json(ctx, &games_url).and_then(|t| parse_game_name(&t))
    })
}

/// Step 1 of "Cadastrar o jogo detectado…": reads Roblox log IDs and queries the public Roblox API for the game's name.
pub fn suggest_detected_roblox_game(
    ctx: &AppContext,
    log_dir: Option<&Path>,
) -> Result<RobloxSuggestedGame, String> {
    let (slug, id, ids) = inspect_roblox_logs(ctx, log_dir);
    let root = games_root_dir(&ctx.base_dir);
    if let Some(s) = slug {
        let nome = read_game(&s, &root).map_or_else(|| s.clone(), |g| g.nome);
        return Err(format!("Esse jogo já está cadastrado: {nome}."));
    }
    if id.is_empty() || ids.is_empty() {
        return Err(format!(
            "Nenhum id novo nos logs agora: {}.",
            reason_no_ids(log_dir)
        ));
    }
    let nome = lookup_roblox_game_name(ctx, &ids);
    Ok(RobloxSuggestedGame { ids, nome })
}

fn safe_png_path(dir: &Path, name: &str) -> Option<PathBuf> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.contains(['/', '\\']) || trimmed.contains("..") {
        return None;
    }
    let file_name = if trimmed.to_ascii_lowercase().ends_with(".png") {
        trimmed.to_string()
    } else {
        format!("{trimmed}.png")
    };
    let p = dir.join(file_name);
    p.is_file().then_some(p)
}

/// Captures the screen/window once and identifies which registered game matches via visual PNG signature.
pub fn detect_game_from_screen(ctx: &AppContext) -> Result<DetectScreenResult, String> {
    let cfg = ctx.load_config();
    let confianca = get_number(&cfg, "confianca", 0.8).clamp(0.3, 1.0);
    let janela = get_free_text(&cfg, "janela").trim().to_string();
    let rect = if janela.is_empty() {
        None
    } else {
        let r = ctx.ports.window.window_rect(Some(&janela)).ok_or_else(|| {
            format!("Não achei a janela “{janela}” (aberta e sem minimizar).")
        })?;
        Some(r)
    };
    let (captura, _) = ctx
        .ports
        .capture
        .capture(rect, ctx.capture_mode())
        .map_err(|_| {
            if janela.is_empty() {
                "Não consegui capturar a tela.".to_string()
            } else {
                format!("Não achei a janela “{janela}” (aberta e sem minimizar).")
            }
        })?;

    let games = list_all_games(ctx);
    let scene = autoclick_vision::scene::Scene::new(captura);
    let mut esc = ScaleConfig::default();
    let mut best: Option<(usize, f64, GameProfile)> = None;

    for g in games
        .into_iter()
        .filter(|g| !g.is_general() && !g.assinatura.is_empty())
    {
        let pasta = ctx.game_dir(&g.slug).join("botoes");
        let tpls: Vec<(String, Arc<BgrImage>)> = g
            .assinatura
            .iter()
            .filter_map(|n| {
                let p = safe_png_path(&pasta, n)?;
                let img = ctx.template_cache.load_png(&p).ok()?;
                Some((n.clone(), img))
            })
            .collect();
        if tpls.is_empty() {
            continue;
        }
        let hits = autoclick_vision::matcher::detect_in_scene_with_pool(
            &ctx.vision_pool,
            &scene,
            &tpls,
            confianca,
            &mut esc,
            0.0,
        );
        let mut seen: Vec<(String, f64)> = Vec::new();
        for h in hits {
            if g.assinatura.contains(&h.label) && !seen.iter().any(|(r, _)| *r == h.label) {
                seen.push((h.label, h.score));
            }
        }
        if seen.is_empty() {
            continue;
        }
        let cand_n = seen.len();
        let cand_sum: f64 = seen.iter().map(|(_, s)| *s).sum();
        if best
            .as_ref()
            .is_none_or(|(bn, bs, _)| (cand_n, cand_sum) > (*bn, *bs))
        {
            best = Some((cand_n, cand_sum, g));
        }
    }

    match best {
        Some((n, _, g)) => {
            if g.slug != ctx.active_game_slug() {
                if ctx.run.running.load(Ordering::SeqCst) {
                    return Err("Pare a função atual antes de trocar de jogo.".into());
                }
                switch_game_with_reason(ctx, &g.slug, "reconhecido pela tela")?;
            }
            Ok(DetectScreenResult {
                slug: Some(g.slug),
                message: format!("Reconhecido pela tela: {} ({n} sinal(is)).", g.nome),
            })
        }
        None => Ok(DetectScreenResult {
            slug: None,
            message: "Nenhum jogo cadastrado foi reconhecido pela tela (ponha PNGs da pasta do jogo na “assinatura”).".into(),
        }),
    }
}

#[must_use]
pub fn roblox_clues(log_dir: Option<&Path>) -> String {
    collect_roblox_clues(log_dir, 40)
}

/// Collects up to 40 sanitized Roblox log lines and writes `pistas_roblox.txt` beside the executable.
pub fn save_roblox_clues(
    ctx: &AppContext,
    log_dir: Option<&Path>,
) -> Result<(String, String), String> {
    let texto = collect_roblox_clues(log_dir, 40);
    let arq = ctx.base_dir.join("pistas_roblox.txt");
    std::fs::write(&arq, format!("{texto}\n"))
        .map_err(|x| format!("Não consegui salvar as pistas: {x}"))?;
    let linhas: Vec<&str> = texto.lines().collect();
    let resumo = linhas
        .get(1)
        .or_else(|| linhas.first())
        .copied()
        .unwrap_or("")
        .to_string();
    Ok((arq.display().to_string(), resumo))
}

#[must_use]
pub fn get_game_statistics(ctx: &AppContext) -> Vec<Value> {
    let sessions: Vec<Value> = autoclick_storage::history_store::read_sessions_shared(
        &history_file_path(&ctx.base_dir),
    )
    .iter()
    .cloned()
    .map(Value::Object)
    .collect();
    game_statistics(&sessions)
}

pub fn export_game_statistics_csv(ctx: &AppContext, dest: &Path) -> Result<(), String> {
    let sessions: Vec<Value> = autoclick_storage::history_store::read_sessions_shared(
        &history_file_path(&ctx.base_dir),
    )
    .iter()
    .cloned()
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
                let (slug, id, ids) = inspect_roblox_logs(&ctx, None);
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
                        let quais = if ids.is_empty() { id } else { ids.join(", ") };
                        ctx.emit_log(
                            "jogos",
                            format!(
                                "ℹ Jogo novo nos logs do Roblox (ids {quais}). Cadastre em Jogos › “Cadastrar o jogo detectado”."
                            ),
                        );
                    }
                    _ => {}
                }
            }
        });
}
