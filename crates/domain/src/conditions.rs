//! Visibility window and multi-stage game flow state machine (`_fluxo`, `requer`, `ignorar_se`).

use crate::py::{as_f64, py_str};
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};

pub struct VisibilityTracker {
    pub ttl_sec: f64,
    seen_at: HashMap<String, f64>,
}

impl Default for VisibilityTracker {
    fn default() -> Self {
        Self::new(1.5)
    }
}

impl VisibilityTracker {
    #[must_use]
    pub fn new(ttl_sec: f64) -> Self {
        Self {
            ttl_sec,
            seen_at: HashMap::new(),
        }
    }

    pub fn update<'a>(&mut self, labels: impl IntoIterator<Item = &'a str>, now: f64) {
        for label in labels {
            if let Some(slot) = self.seen_at.get_mut(label) {
                *slot = now;
            } else {
                self.seen_at.insert(label.to_string(), now);
            }
        }
    }

    #[must_use]
    pub fn is_visible(&self, name: &str, now: f64) -> bool {
        self.seen_at
            .get(name)
            .is_some_and(|t| now - t <= self.ttl_sec)
    }

    #[must_use]
    pub fn currently_visible(&self, now: f64) -> BTreeSet<String> {
        self.seen_at
            .iter()
            .filter(|(_, t)| now - **t <= self.ttl_sec)
            .map(|(n, _)| n.clone())
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlowStage {
    pub name: String,
    pub when: Vec<String>,
    pub timeout_sec: f64,
    pub on_timeout: String,
}

pub const VALID_ON_TIMEOUT: [&str; 3] = ["avisar", "parar", "reiniciar"];

#[derive(Clone, Debug)]
pub struct FlowStateMachine {
    pub stages: Vec<FlowStage>,
    pub current: Option<String>,
    since: f64,
    warned: bool,
}

impl FlowStateMachine {
    #[must_use]
    pub fn new(stages: Vec<FlowStage>, now: f64) -> Self {
        Self {
            stages,
            current: None,
            since: now,
            warned: false,
        }
    }

    pub fn observe(&mut self, visible: &BTreeSet<String>, now: f64) -> Option<String> {
        let mut matched: Option<&FlowStage> = None;
        for stage in &self.stages {
            if stage.when.iter().any(|w| visible.contains(w)) {
                matched = Some(stage);
            }
        }
        let name = matched?.name.clone();
        if self.current.as_deref() != Some(name.as_str()) {
            self.current = Some(name.clone());
            self.since = now;
            self.warned = false;
            return Some(name);
        }
        None
    }

    pub fn check_timeout(&mut self, now: f64) -> Option<(FlowStage, f64)> {
        let stage = self
            .stages
            .iter()
            .find(|s| Some(&s.name) == self.current.as_ref())?;
        if stage.timeout_sec > 0.0 && now - self.since > stage.timeout_sec {
            if self.warned {
                return None;
            }
            self.warned = true;
            return Some((stage.clone(), now - self.since));
        }
        None
    }

    pub fn reset(&mut self, now: f64) {
        self.current = None;
        self.since = now;
        self.warned = false;
    }
}

pub fn parse_flow(
    raw: Option<&Value>,
    source: &str,
    now: f64,
) -> Result<Option<FlowStateMachine>, String> {
    let raw = match raw {
        None | Some(Value::Null) => return Ok(None),
        Some(v) => v,
    };
    let Some(list) = raw.as_array().filter(|l| !l.is_empty()) else {
        return Err(format!(
            "{source}: \"_fluxo\" deve ser uma lista de etapas: [{{\"etapa\": \"nome\", \"quando\": [\"botao\"], \"timeout\": 300}}, ...]"
        ));
    };
    let mut stages = Vec::new();
    for (i, item) in list.iter().enumerate() {
        let n = i + 1;
        let Some(d) = item.as_object() else {
            return Err(format!(
                "{source}: a etapa #{n} de \"_fluxo\" deve ser um objeto."
            ));
        };
        let Some(name) = d
            .get("etapa")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            return Err(format!(
                "{source}: a etapa #{n} de \"_fluxo\" precisa de \"etapa\": \"nome\"."
            ));
        };
        let when: Vec<String> = match d.get("quando") {
            Some(Value::String(s)) => vec![s.clone()],
            Some(Value::Array(a)) => a.iter().map(|x| py_str(Some(x))).collect(),
            _ => vec![],
        };
        if when.is_empty() {
            return Err(format!(
                "{source}: a etapa \"{name}\" precisa de \"quando\": [\"botao_visivel\"]."
            ));
        }
        let on_timeout = py_str(Some(
            d.get("ao_estourar")
                .unwrap_or(&Value::String("avisar".into())),
        ))
        .to_lowercase();
        if !VALID_ON_TIMEOUT.contains(&on_timeout.as_str()) {
            return Err(format!(
                "{source}: \"ao_estourar\" da etapa \"{name}\" deve ser: {}.",
                VALID_ON_TIMEOUT.join(", ")
            ));
        }
        let timeout_sec = d.get("timeout").and_then(as_f64).unwrap_or(0.0);
        stages.push(FlowStage {
            name: name.to_string(),
            when,
            timeout_sec,
            on_timeout,
        });
    }
    Ok(Some(FlowStateMachine::new(stages, now)))
}

pub fn parse_flow_from_object(
    data: &Map<String, Value>,
    source: &str,
    now: f64,
) -> Result<Option<FlowStateMachine>, String> {
    parse_flow(data.get("_fluxo"), source, now)
}

pub fn check_rule_conditions(
    requires: &[String],
    ignore_if: &[String],
    stage: Option<&str>,
    vis: &VisibilityTracker,
    flow: Option<&FlowStateMachine>,
    now: f64,
) -> Result<(), String> {
    for n in requires {
        if !vis.is_visible(n, now) {
            return Err(format!("requer '{n}' à vista"));
        }
    }
    for n in ignore_if {
        if vis.is_visible(n, now) {
            return Err(format!("'{n}' está à vista"));
        }
    }
    if let Some(st) = stage {
        let current = flow.and_then(|f| f.current.as_deref());
        if current != Some(st) {
            return Err(format!(
                "só na etapa '{st}' (atual: {})",
                current.unwrap_or("nenhuma")
            ));
        }
    }
    Ok(())
}
