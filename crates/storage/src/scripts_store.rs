//! Script library, recording load/save/backup, and routine persistence (`scripts` & `rotina`).

use crate::atomic::{read_json, write_atomic_json};
use autoclick_domain::py::{as_f64, round_n, round_ties_even, truthy};
use autoclick_domain::recording::{Event, sort_events};
use autoclick_domain::routine::{
    RoutineMap, default_routine, rename_script_in_routine, valid_script_name,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use specta::Type;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ScriptInfo {
    pub nome: String,
    pub eventos: i64,
    pub segundos: i64,
}

#[must_use]
pub fn base_dir_of_routine(routine_path: &Path) -> PathBuf {
    routine_path
        .parent()
        .map_or_else(PathBuf::new, Path::to_path_buf)
}

#[must_use]
pub fn scripts_dir(routine_path: &Path) -> PathBuf {
    base_dir_of_routine(routine_path).join("gravacoes")
}

#[must_use]
pub fn script_path(routine_path: &Path, name: &str) -> PathBuf {
    if name == "principal" {
        base_dir_of_routine(routine_path).join("gravacao.json")
    } else {
        scripts_dir(routine_path).join(format!("{name}.json"))
    }
}

#[must_use]
pub fn list_script_paths(routine_path: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let base = base_dir_of_routine(routine_path);
    let main_rec = base.join("gravacao.json");
    if main_rec.is_file() {
        out.push(("principal".to_string(), main_rec));
    }
    let dir = scripts_dir(routine_path);
    if let Ok(rd) = fs::read_dir(&dir) {
        let mut names: Vec<String> = rd
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| {
                Path::new(n)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                    && !n.to_ascii_lowercase().ends_with(".bak.json")
            })
            .collect();
        names.sort();
        for n in names {
            let stem = n.trim_end_matches(".json").to_string();
            out.push((stem, dir.join(&n)));
        }
    }
    out
}

/// Reads event count and duration in a single JSON parse per script.
#[must_use]
pub fn read_script_stats(path: &Path) -> (i64, i64) {
    let Some(data) = read_json(path) else {
        return (0, 0);
    };
    let Some(ev) = data.get("eventos").and_then(Value::as_array) else {
        return (0, 0);
    };
    let count = ev.len() as i64;
    let last_t = ev
        .iter()
        .filter_map(|e| e.get("t").and_then(as_f64))
        .fold(0.0_f64, f64::max);
    let tail = data
        .get("cauda")
        .filter(|v| truthy(v))
        .and_then(as_f64)
        .unwrap_or(0.0)
        .max(0.0);
    (count, round_ties_even(last_t + tail))
}

#[must_use]
pub fn list_scripts(routine_path: &Path) -> Vec<ScriptInfo> {
    list_script_paths(routine_path)
        .into_iter()
        .map(|(nome, p)| {
            let (eventos, segundos) = read_script_stats(&p);
            ScriptInfo {
                nome,
                eventos,
                segundos,
            }
        })
        .collect()
}

pub fn create_backup(path: &Path) -> Option<PathBuf> {
    if !path.is_file() {
        return None;
    }
    let dst = path.with_file_name(format!("{}.bak.json", path.file_stem()?.to_string_lossy()));
    fs::copy(path, &dst).ok()?;
    Some(dst)
}

fn script_exists(routine_path: &Path, name: &str) -> bool {
    list_script_paths(routine_path)
        .iter()
        .any(|(n, _)| n == name)
}

pub fn create_script(routine_path: &Path, name: &str) -> Result<(String, PathBuf), String> {
    let n = valid_script_name(name);
    if n.is_empty() {
        return Err("Nome inválido.".into());
    }
    if script_exists(routine_path, &n) {
        return Err(format!("Já existe um script “{n}”."));
    }
    let dst = script_path(routine_path, &n);
    fs::create_dir_all(dst.parent().unwrap_or_else(|| Path::new(".")))
        .map_err(|e| e.to_string())?;
    Ok((n, dst))
}

pub fn duplicate_script(routine_path: &Path, name: &str) -> Result<Option<String>, String> {
    let src = script_path(routine_path, name);
    if !src.is_file() {
        return Ok(None);
    }
    let base = format!("{name}_copia");
    let (mut new_name, mut k) = (base.clone(), 2);
    while script_exists(routine_path, &new_name) {
        new_name = format!("{base}{k}");
        k += 1;
    }
    let dst = script_path(routine_path, &new_name);
    fs::create_dir_all(dst.parent().unwrap_or_else(|| Path::new(".")))
        .map_err(|e| e.to_string())?;
    fs::copy(src, dst).map_err(|e| e.to_string())?;
    Ok(Some(new_name))
}

pub fn rename_script(routine_path: &Path, name: &str, new_name: &str) -> Result<String, String> {
    if name == "principal" {
        return Err(
            "O script “principal” é o arquivo gravacao.json do jogo; duplique-o para ter outro nome."
                .into(),
        );
    }
    let new_name = valid_script_name(new_name);
    if new_name.is_empty() || new_name == name {
        return Ok(name.to_string());
    }
    if script_exists(routine_path, &new_name) {
        return Err(format!("Já existe um script “{new_name}”."));
    }
    let src = script_path(routine_path, name);
    if !src.is_file() {
        return Err(format!("O script “{name}” não existe."));
    }
    let dst = script_path(routine_path, &new_name);
    fs::rename(src, dst).map_err(|e| e.to_string())?;
    let mut rot = load_routine(routine_path);
    if rename_script_in_routine(&mut rot, name, &new_name) {
        let _ = save_routine(routine_path, &rot);
    }
    Ok(new_name)
}

pub fn delete_script(routine_path: &Path, name: &str) -> Result<bool, String> {
    let p = script_path(routine_path, name);
    if !p.is_file() {
        return Ok(false);
    }
    fs::remove_file(p).map_err(|e| e.to_string())?;
    Ok(true)
}

pub fn import_script(routine_path: &Path, src: &Path) -> Result<String, String> {
    let txt = fs::read_to_string(src).map_err(|e| format!("Não consegui ler o arquivo: {e}"))?;
    let val: Value =
        serde_json::from_str(&txt).map_err(|_| "O arquivo não é um JSON válido.".to_string())?;
    let valid_events = val
        .as_object()
        .and_then(|o| o.get("eventos"))
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty());
    if !valid_events {
        return Err("Esse arquivo não tem eventos de gravação.".into());
    }
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("importado");
    let mut name = valid_script_name(stem);
    if name.is_empty() {
        name = "importado".into();
    }
    let base = name.clone();
    let mut k = 2;
    while script_exists(routine_path, &name) {
        name = format!("{base}_{k}");
        k += 1;
    }
    let dst = script_path(routine_path, &name);
    fs::create_dir_all(dst.parent().unwrap_or_else(|| Path::new(".")))
        .map_err(|e| e.to_string())?;
    fs::copy(src, dst).map_err(|e| e.to_string())?;
    Ok(name)
}

pub fn load_recording(path: &Path) -> Result<(Map<String, Value>, Vec<Event>), String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("não consegui ler {}: {e}", path.display()))?;
    let v: Value =
        serde_json::from_str(&text).map_err(|e| format!("o arquivo não é um JSON válido: {e}"))?;
    let Value::Object(d) = v else {
        return Err("arquivo sem lista de eventos (não é uma gravação)".into());
    };
    let Some(Value::Array(ev)) = d.get("eventos") else {
        return Err("arquivo sem lista de eventos (não é uma gravação)".into());
    };
    let events = ev.iter().filter(|e| e.is_object()).cloned().collect();
    Ok((d, events))
}

pub fn save_recording(
    path: &Path,
    events: &[Event],
    tail: Option<f64>,
) -> Result<Option<String>, String> {
    let (mut data, _) = load_recording(path)?;
    let bak = create_backup(path).map(|p| p.display().to_string());
    data.insert("eventos".into(), Value::Array(sort_events(events.to_vec())));
    data.insert("editado".into(), json!(true));
    if let Some(c) = tail {
        data.insert("cauda".into(), json!(round_n(c.max(0.0), 3)));
    }
    write_atomic_json(path, &Value::Object(data))
        .map_err(|e| format!("não consegui salvar: {e}"))?;
    Ok(bak)
}

#[must_use]
pub fn load_routine(path: &Path) -> RoutineMap {
    let mut r = default_routine();
    if let Some(Value::Object(d)) = read_json(path) {
        for (k, v) in d {
            r.insert(k, v);
        }
    }
    r
}

pub fn save_routine(path: &Path, rot: &RoutineMap) -> io::Result<()> {
    write_atomic_json(path, &Value::Object(rot.clone()))
}
