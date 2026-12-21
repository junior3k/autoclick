//! Game profile storage (`jogos/<slug>/jogo.json`), trash move, and Roblox log discovery.

use crate::atomic::{read_json, write_atomic_json};
use autoclick_domain::games::{
    GAME_META_FILE, GAMES_ROOT, GENERAL_NAME, GENERAL_SLUG, GameProfile, extract_current_game_ids,
    game_from_json, game_to_json, match_game_by_ids, sanitize_log_clues,
};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[must_use]
pub fn read_game(slug: &str, games_root: &Path) -> Option<GameProfile> {
    let file = games_root.join(slug).join(GAME_META_FILE);
    if !file.is_file() {
        return (slug == GENERAL_SLUG).then(|| GameProfile::new(GENERAL_SLUG, GENERAL_NAME));
    }
    let Value::Object(d) = read_json(&file)? else {
        return None;
    };
    Some(game_from_json(slug, &d))
}

pub fn save_game(g: &GameProfile, games_root: &Path) -> std::io::Result<()> {
    let file = games_root.join(&g.slug).join(GAME_META_FILE);
    write_atomic_json(&file, &game_to_json(g))
}

#[must_use]
pub fn list_games(games_root: &Path) -> Vec<GameProfile> {
    let mut out = vec![
        read_game(GENERAL_SLUG, games_root)
            .unwrap_or_else(|| GameProfile::new(GENERAL_SLUG, GENERAL_NAME)),
    ];
    let Ok(rd) = fs::read_dir(games_root) else {
        return out;
    };
    let mut others = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let slug = entry.file_name().to_string_lossy().into_owned();
        if slug == GENERAL_SLUG || slug.starts_with('_') {
            continue;
        }
        if p.join(GAME_META_FILE).is_file()
            && let Some(g) = read_game(&slug, games_root)
        {
            others.push(g);
        }
    }
    others.sort_by_key(|g| g.nome.to_lowercase());
    out.extend(others);
    out
}

#[must_use]
pub fn game_files(slug: &str, games_root: &Path) -> HashMap<&'static str, PathBuf> {
    let mut m = HashMap::new();
    if slug.is_empty() || slug == GENERAL_SLUG {
        m.insert("gravacao", PathBuf::from("gravacao.json"));
        m.insert("rotina", PathBuf::from("rotina.json"));
    } else {
        let p = games_root.join(slug);
        m.insert("gravacao", p.join("gravacao.json"));
        m.insert("pasta", p.join("botoes"));
        m.insert("config", p.join("botoes.json"));
        m.insert("rotina", p.join("rotina.json"));
    }
    m
}

pub fn move_game_to_trash(slug: &str, games_root: &Path) -> std::io::Result<Option<PathBuf>> {
    if slug.is_empty()
        || slug == GENERAL_SLUG
        || slug.starts_with('_')
        || slug.contains(['/', '\\'])
        || slug.contains("..")
    {
        return Ok(None);
    }
    let src = games_root.join(slug);
    if !src.is_dir() {
        return Ok(None);
    }
    let trash = games_root.join("_apagados");
    fs::create_dir_all(&trash)?;
    let mut dst = trash.join(slug);
    let mut k = 2;
    while dst.exists() {
        dst = trash.join(format!("{slug}-{k}"));
        k += 1;
    }
    fs::rename(&src, &dst)?;
    Ok(Some(dst))
}

#[must_use]
pub fn roblox_candidate_log_dirs(local_appdata: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![local_appdata.join("Roblox").join("logs")];
    let pkgs = local_appdata.join("Packages");
    if let Ok(rd) = fs::read_dir(&pkgs) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("ROBLOXCORPORATION.") {
                dirs.push(e.path().join("LocalState").join("logs"));
                dirs.push(
                    e.path()
                        .join("LocalCache")
                        .join("Local")
                        .join("Roblox")
                        .join("logs"),
                );
            }
        }
    }
    dirs
}

fn dir_mtime(p: &Path) -> SystemTime {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

#[must_use]
pub fn pick_newest_log_dir(candidates: &[PathBuf]) -> Option<PathBuf> {
    let mut existing: Vec<&PathBuf> = candidates.iter().filter(|p| p.is_dir()).collect();
    existing.sort_by_key(|p| std::cmp::Reverse(dir_mtime(p)));
    existing.first().map(|p| (*p).clone())
}

#[must_use]
pub fn roblox_logs_dir() -> Option<PathBuf> {
    if let Some(v) = std::env::var("AUTOCLICK_ROBLOX_LOGS")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        let p = PathBuf::from(v);
        return p.is_dir().then_some(p);
    }
    let base = std::env::var("LOCALAPPDATA")
        .ok()
        .filter(|s| !s.is_empty())?;
    pick_newest_log_dir(&roblox_candidate_log_dirs(Path::new(&base)))
}

fn newest_log_file(dir: &Path, max_age_sec: f64) -> Option<PathBuf> {
    let now = SystemTime::now();
    let (mtime, file) = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "log"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max()?;
    (now.duration_since(mtime).map_or(0.0, |d| d.as_secs_f64()) <= max_age_sec).then_some(file)
}

#[must_use]
pub fn read_tail(file: &Path, limit: u64) -> String {
    let Ok(mut f) = fs::File::open(file) else {
        return String::new();
    };
    let len = f.seek(SeekFrom::End(0)).unwrap_or(0);
    let to_read = len.min(limit) as usize;
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(limit)));
    let mut buf = Vec::with_capacity(to_read);
    let _ = f.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

#[must_use]
pub fn current_roblox_ids(log_dir: Option<&Path>) -> Vec<String> {
    struct CachedRobloxIds {
        file: PathBuf,
        mtime: SystemTime,
        len: u64,
        ids: Vec<String>,
    }
    static CACHE: std::sync::LazyLock<std::sync::Mutex<Option<CachedRobloxIds>>> =
        std::sync::LazyLock::new(|| std::sync::Mutex::new(None));

    let dir = log_dir.map(Path::to_path_buf).or_else(roblox_logs_dir);
    let Some(file) = dir.and_then(|p| newest_log_file(&p, 6.0 * 3600.0)) else {
        return Vec::new();
    };
    let meta = fs::metadata(&file).ok();
    let key = meta.as_ref().map(|m| {
        (
            m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            m.len(),
        )
    });
    if let (Some((mtime, len)), Ok(g)) = (key, CACHE.lock())
        && let Some(ref c) = *g
        && c.file == file
        && c.mtime == mtime
        && c.len == len
    {
        return c.ids.clone();
    }
    let ids = extract_current_game_ids(&read_tail(&file, 400_000));
    if let (Some((mtime, len)), Ok(mut g)) = (key, CACHE.lock()) {
        *g = Some(CachedRobloxIds {
            file,
            mtime,
            len,
            ids: ids.clone(),
        });
    }
    ids
}

#[must_use]
pub fn detect_game_from_logs(
    games: &[GameProfile],
    log_dir: Option<&Path>,
) -> (Option<String>, String) {
    let ids = current_roblox_ids(log_dir);
    if ids.is_empty() {
        return (None, String::new());
    }
    match_game_by_ids(games, &ids)
}

#[must_use]
pub fn reason_no_ids(log_dir: Option<&Path>) -> String {
    let Some(dir) = log_dir.map(Path::to_path_buf).or_else(roblox_logs_dir) else {
        return "não encontrei a pasta de logs do Roblox (procurei em %LOCALAPPDATA%\\Roblox\\logs e na versão da Microsoft Store)".into();
    };
    let Some(file) = newest_log_file(&dir, 6.0 * 3600.0) else {
        return format!(
            "não há log do Roblox das últimas 6 horas em {} (abra o jogo e tente de novo)",
            dir.display()
        );
    };
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
    format!(
        "o log mais novo ({name}) ainda não mostra o id de nenhum jogo (entre num jogo e tente de novo)"
    )
}

#[must_use]
pub fn collect_roblox_clues(log_dir: Option<&Path>, max_lines: usize) -> String {
    let Some(dir) = log_dir.map(Path::to_path_buf).or_else(roblox_logs_dir) else {
        return "Pasta de logs do Roblox não encontrada (procurei em %LOCALAPPDATA%\\Roblox\\logs).".into();
    };
    let Some(file) = newest_log_file(&dir, 7.0 * 24.0 * 3600.0) else {
        return "Nenhum log recente do Roblox.".into();
    };
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
    sanitize_log_clues(name, &read_tail(&file, 400_000), max_lines)
}

#[must_use]
pub fn games_root_dir(base: &Path) -> PathBuf {
    base.join(GAMES_ROOT)
}
