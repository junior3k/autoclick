//! Workspace directory layout (`config/`, `jogos/geral/`, etc.) and legacy file migration.

use autoclick_domain::games::{GAMES_ROOT, GENERAL_SLUG};
use std::fs;
use std::path::{Path, PathBuf};

pub const CONFIG_DIR: &str = "config";
pub const CONFIG_FILE: &str = "autoclick_gui.json";
pub const ROUTINE_FILE: &str = "rotina.json";

#[must_use]
pub fn config_json_path(base: &Path) -> PathBuf {
    base.join(CONFIG_DIR).join(CONFIG_FILE)
}

#[must_use]
pub fn general_game_dir(base: &Path) -> PathBuf {
    base.join(GAMES_ROOT).join(GENERAL_SLUG)
}

#[must_use]
pub fn general_routine_path(base: &Path) -> PathBuf {
    general_game_dir(base).join(ROUTINE_FILE)
}

#[must_use]
pub fn game_dir(base: &Path, slug: &str) -> PathBuf {
    if slug.is_empty() || slug == GENERAL_SLUG {
        general_game_dir(base)
    } else {
        base.join(GAMES_ROOT).join(slug)
    }
}

fn copy_dir_recursive(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)?.flatten() {
        let dst = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir_recursive(&entry.path(), &dst)?;
        } else {
            fs::copy(entry.path(), dst)?;
        }
    }
    Ok(())
}

fn move_if_absent(from: &Path, to: &Path) -> Option<String> {
    if !from.exists() || to.exists() {
        return None;
    }
    fs::create_dir_all(to.parent()?).ok()?;
    if fs::rename(from, to).is_ok() {
        return Some(to.display().to_string());
    }
    if from.is_dir() {
        copy_dir_recursive(from, to).ok()?;
        fs::remove_dir_all(from).ok()?;
    } else {
        fs::copy(from, to).ok()?;
        fs::remove_file(from).ok()?;
    }
    Some(to.display().to_string())
}

pub fn migrate_legacy_layout(base: &Path) -> Vec<String> {
    [
        (base.join(CONFIG_FILE), config_json_path(base)),
        (base.join(ROUTINE_FILE), general_routine_path(base)),
        (
            base.join("gravacoes"),
            general_game_dir(base).join("gravacoes"),
        ),
    ]
    .iter()
    .filter_map(|(from, to)| move_if_absent(from, to))
    .collect()
}
