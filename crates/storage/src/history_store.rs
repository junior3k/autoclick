//! Session history JSONL store (`historico/sessoes.jsonl`).

use autoclick_domain::history::SessionRecord;
use serde_json::{Map, Value};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const HISTORY_DIR: &str = "historico";
pub const HISTORY_FILE: &str = "sessoes.jsonl";

#[must_use]
pub fn history_file_path(base: &Path) -> PathBuf {
    base.join(HISTORY_DIR).join(HISTORY_FILE)
}

pub fn append_session(file: &Path, record: &SessionRecord) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let line = serde_json::to_string(&record.to_json_value()).unwrap_or_default();
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?;
    writeln!(f, "{line}")
}

#[must_use]
pub fn read_sessions(file: &Path) -> Vec<Map<String, Value>> {
    let Ok(bytes) = fs::read(file) else {
        return vec![];
    };
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|l| match serde_json::from_str::<Value>(l) {
            Ok(Value::Object(m)) => Some(m),
            _ => None,
        })
        .collect()
}

pub fn clear_history(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
