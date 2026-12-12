//! Atomic persistence for `config/autoclick_gui.json` with batch updates.

use crate::atomic::{read_json, write_atomic_json};
use autoclick_domain::config::is_valid_config_value;
use serde_json::{Map, Value};
use std::io;
use std::path::Path;

#[must_use]
pub fn load_config(path: &Path) -> Map<String, Value> {
    match read_json(path) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

pub fn save_config(path: &Path, cfg: &Map<String, Value>) -> io::Result<()> {
    write_atomic_json(path, &Value::Object(cfg.clone()))
}

pub fn update_one(path: &Path, key: &str, value: Value) -> io::Result<bool> {
    update_many(path, [(key.to_string(), value)])
}

/// Validates and applies a batch of config updates in a single atomic file write.
pub fn update_many<I>(path: &Path, updates: I) -> io::Result<bool>
where
    I: IntoIterator<Item = (String, Value)>,
{
    let mut cfg = load_config(path);
    let mut changed = false;
    for (k, v) in updates {
        if is_valid_config_value(&k, &v) {
            cfg.insert(k, v);
            changed = true;
        }
    }
    if !changed {
        return Ok(false);
    }
    save_config(path, &cfg)?;
    Ok(true)
}
