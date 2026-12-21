//! Button rules (`botoes.json`), PNG listing/size, validation, and per-game undo stack.

use crate::atomic::{read_json, write_atomic_json};
use autoclick_domain::py::{as_f64, py_str, truthy};
use autoclick_domain::rules::{Rules, parse_rules_from_value, split_names, stage_to_fields};
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

pub fn load_buttons_raw(config: &Path) -> Result<Map<String, Value>, String> {
    if !config.is_file() {
        return Ok(Map::new());
    }
    let text = fs::read_to_string(config).map_err(|e| format!("{}: {e}", config.display()))?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{}: JSON inválido ({e}).", config.display()))?;
    match v {
        Value::Object(m) => Ok(m),
        _ => Err(format!(
            "{}: o arquivo deve ser um objeto JSON.",
            config.display()
        )),
    }
}

pub fn save_buttons_raw(config: &Path, data: &Map<String, Value>) -> Result<(), String> {
    write_atomic_json(config, &Value::Object(data.clone()))
        .map_err(|e| format!("{}: {e}", config.display()))
}

pub fn load_merged_rules(game_cfg: &Path, general_cfg: Option<&Path>) -> Result<Rules, String> {
    let same = |a: &Path, b: &Path| {
        fs::canonicalize(a)
            .ok()
            .zip(fs::canonicalize(b).ok())
            .is_some_and(|(x, y)| x == y)
    };
    let read_one = |p: &Path| -> Result<Rules, String> {
        if !p.is_file() {
            return Ok(Rules::new());
        }
        let txt = fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let val: Value = serde_json::from_str(&txt)
            .map_err(|e| format!("{}: JSON inválido ({e}).", p.display()))?;
        parse_rules_from_value(&val, &p.display().to_string())
    };
    match general_cfg {
        Some(g) if !same(g, game_cfg) => {
            let mut r = read_one(g)?;
            for (k, v) in read_one(game_cfg)? {
                r.insert(k, v);
            }
            Ok(r)
        }
        _ => read_one(game_cfg),
    }
}

#[must_use]
pub fn load_window_from_buttons(config: &Path) -> Option<String> {
    let v = read_json(config)?;
    let t = v.as_object()?.get("_janela")?.as_str()?.trim();
    (!t.is_empty()).then(|| t.to_string())
}

#[must_use]
pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((w, h))
}

#[must_use]
pub fn png_dimensions_from_path(path: &Path) -> Option<(u32, u32)> {
    let mut f = fs::File::open(path).ok()?;
    let mut buf = [0u8; 24];
    f.read_exact(&mut buf).ok()?;
    png_dimensions(&buf)
}

#[must_use]
pub fn list_png_names(dir: &Path) -> Vec<String> {
    let Ok(rd) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut names: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let p = e.path();
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("png"))
                .then(|| p.file_stem()?.to_str().map(str::to_string))
                .flatten()
        })
        .collect();
    names.sort();
    names
}

#[must_use]
pub fn find_png_path(dir: &Path, name: &str) -> Option<PathBuf> {
    let candidate = dir.join(format!("{name}.png"));
    candidate.is_file().then_some(candidate)
}

#[must_use]
pub fn validate_buttons_config(config: &Path, dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    if !config.is_file() {
        out.push((
            "aviso".to_string(),
            format!(
                "'{}' não existe (sem regras: tudo será clicado).",
                config.display()
            ),
        ));
        return out;
    }
    if let Err(e) = load_merged_rules(config, None) {
        out.push(("erro".to_string(), e));
        return out;
    }
    let Ok(data) = load_buttons_raw(config) else {
        return out;
    };
    let pngs: BTreeSet<String> = list_png_names(dir).into_iter().collect();
    validate_buttons_config_loaded(&data, &pngs, dir)
}

#[must_use]
pub fn validate_buttons_config_loaded(
    data: &Map<String, Value>,
    pngs: &BTreeSet<String>,
    dir: &Path,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |level: &str, msg: String| out.push((level.to_string(), msg));
    let dir_exists = dir.is_dir();
    if !dir_exists {
        add(
            "aviso",
            format!("a pasta de imagens '{}' não existe.", dir.display()),
        );
    }
    let rules_raw: Vec<(String, &Map<String, Value>)> = data
        .iter()
        .filter(|(k, _)| !k.starts_with('_'))
        .filter_map(|(k, v)| v.as_object().map(|o| (k.clone(), o)))
        .collect();
    let rule_names: BTreeSet<&str> = rules_raw.iter().map(|(k, _)| k.as_str()).collect();
    let stages: BTreeSet<String> =
        data.get("_fluxo")
            .and_then(Value::as_array)
            .map_or(BTreeSet::new(), |arr| {
                arr.iter()
                    .filter_map(|v| v.as_object())
                    .filter_map(|o| o.get("etapa").map(|x| py_str(Some(x))))
                    .collect()
            });

    for (name, r) in &rules_raw {
        if dir_exists && !pngs.contains(name.as_str()) {
            add(
                "aviso",
                format!("'{name}' tem regra mas não há imagem com esse nome na pasta."),
            );
        }
        for key in ["requer", "ignorar_se"] {
            let list_txt = match r.get(key) {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Array(a)) => a
                    .iter()
                    .map(|x| py_str(Some(x)))
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => String::new(),
            };
            for ref_name in split_names(&list_txt) {
                if !rule_names.contains(ref_name.as_str()) && !pngs.contains(&ref_name) {
                    add(
                        "aviso",
                        format!("'{name}': \"{key}\" cita '{ref_name}', que não existe."),
                    );
                }
            }
        }
        if let Some(st) = r.get("etapa").filter(|v| truthy(v)) {
            let st_name = py_str(Some(st));
            if !stages.contains(&st_name) {
                add(
                    "aviso",
                    format!("'{name}': etapa '{st_name}' não existe em _fluxo."),
                );
            }
        }
        if let Some(Value::Object(dest)) = r.get("destino")
            && let Some(anc) = dest.get("ancora").filter(|v| truthy(v))
        {
            let anc_name = py_str(Some(anc));
            if !pngs.contains(&anc_name) && !rule_names.contains(anc_name.as_str()) {
                add(
                    "aviso",
                    format!("'{name}': âncora '{anc_name}' não existe."),
                );
            }
        }
    }
    if let Some(Value::Array(flow)) = data.get("_fluxo") {
        for item in flow {
            if let Some(o) = item.as_object() {
                let f = stage_to_fields(o);
                let st_name = f.get("etapa").cloned().unwrap_or_default();
                let when_csv = f.get("quando").cloned().unwrap_or_default();
                for btn in split_names(&when_csv) {
                    if !pngs.contains(&btn) && !rule_names.contains(btn.as_str()) {
                        add(
                            "aviso",
                            format!("etapa '{st_name}': botão '{btn}' não existe."),
                        );
                    }
                }
                if let Some(t) = o.get("timeout").and_then(as_f64)
                    && t < 0.0
                {
                    add(
                        "erro",
                        format!("etapa '{st_name}': timeout negativo ({t})."),
                    );
                }
            }
        }
    }
    out
}

/// Per-game undo/redo stack for `botoes.json` edits (isolated per game config path).
#[derive(Default)]
pub struct PerGameUndoStack {
    stacks: HashMap<PathBuf, VecDeque<Map<String, Value>>>,
    redo_stacks: HashMap<PathBuf, VecDeque<Map<String, Value>>>,
    max_depth: usize,
}

impl PerGameUndoStack {
    #[must_use]
    pub fn new(max_depth: usize) -> Self {
        Self {
            stacks: HashMap::new(),
            redo_stacks: HashMap::new(),
            max_depth: max_depth.max(1),
        }
    }

    pub fn push(&mut self, config_path: &Path, snapshot: Map<String, Value>) {
        let stack = self.stacks.entry(config_path.to_path_buf()).or_default();
        stack.push_back(snapshot);
        if stack.len() > self.max_depth {
            stack.pop_front();
        }
        if let Some(redo) = self.redo_stacks.get_mut(config_path) {
            redo.clear();
        }
    }

    pub fn pop(&mut self, config_path: &Path) -> Option<Map<String, Value>> {
        self.stacks.get_mut(config_path)?.pop_back()
    }

    pub fn undo(
        &mut self,
        config_path: &Path,
        current: Map<String, Value>,
    ) -> Option<Map<String, Value>> {
        let prev = self.stacks.get_mut(config_path)?.pop_back()?;
        let redo = self
            .redo_stacks
            .entry(config_path.to_path_buf())
            .or_default();
        redo.push_back(current);
        if redo.len() > self.max_depth {
            redo.pop_front();
        }
        Some(prev)
    }

    pub fn redo(
        &mut self,
        config_path: &Path,
        current: Map<String, Value>,
    ) -> Option<Map<String, Value>> {
        let next = self.redo_stacks.get_mut(config_path)?.pop_back()?;
        let undo = self.stacks.entry(config_path.to_path_buf()).or_default();
        undo.push_back(current);
        if undo.len() > self.max_depth {
            undo.pop_front();
        }
        Some(next)
    }

    #[must_use]
    pub fn can_undo(&self, config_path: &Path) -> bool {
        self.stacks.get(config_path).is_some_and(|s| !s.is_empty())
    }

    #[must_use]
    pub fn can_redo(&self, config_path: &Path) -> bool {
        self.redo_stacks
            .get(config_path)
            .is_some_and(|s| !s.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snap(label: &str) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert(label.into(), json!({"acao": "clicar"}));
        m
    }

    #[test]
    fn undo_redo_stack_is_isolated_per_game_and_clears_redo_on_new_push() {
        let game_a = PathBuf::from("jogos/a/botoes.json");
        let game_b = PathBuf::from("jogos/b/botoes.json");
        let mut hist = PerGameUndoStack::new(2);

        let a0 = Map::new();
        let a1 = snap("play");
        let a2 = snap("start");
        let b0 = Map::new();
        let b1 = snap("skip");

        hist.push(&game_a, a0.clone());
        hist.push(&game_a, a1.clone());
        hist.push(&game_b, b0.clone());

        assert!(hist.can_undo(&game_a));
        assert!(!hist.can_redo(&game_a));
        assert!(hist.can_undo(&game_b));
        assert!(!hist.can_redo(&game_b));

        // Undo A twice: A2 -> A1 -> A0, without affecting B
        let cur_a = hist.undo(&game_a, a2.clone()).unwrap();
        assert_eq!(cur_a, a1);
        assert!(hist.can_redo(&game_a));
        assert!(!hist.can_redo(&game_b));

        let cur_a = hist.undo(&game_a, cur_a).unwrap();
        assert_eq!(cur_a, a0);
        assert!(!hist.can_undo(&game_a));
        assert!(hist.can_redo(&game_a));

        // Redo A once: A0 -> A1
        let cur_a = hist.redo(&game_a, cur_a).unwrap();
        assert_eq!(cur_a, a1);
        assert!(hist.can_undo(&game_a));
        assert!(hist.can_redo(&game_a));

        // New edit on A clears A's redo stack, while B remains untouched
        hist.push(&game_a, cur_a);
        assert!(!hist.can_redo(&game_a));
        assert!(hist.can_undo(&game_b));

        // Undo and redo B independently
        let cur_b = hist.undo(&game_b, b1.clone()).unwrap();
        assert_eq!(cur_b, b0);
        assert!(hist.can_redo(&game_b));
        assert_eq!(hist.redo(&game_b, cur_b).unwrap(), b1);
        assert!(!hist.can_redo(&game_b));
    }
}
