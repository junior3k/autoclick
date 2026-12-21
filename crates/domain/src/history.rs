//! Session history domain model, aggregation, and CSV export.

use crate::py::truthy;
use chrono::{Duration, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use specta::Type;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize, Type)]
pub struct SessionRecord {
    pub modo: String,
    pub motivo: String,
    pub jogo: String,
    pub segundos: f64,
    pub pausado_seg: f64,
    pub acoes: i64,
    pub partidas: i64,
    pub cliques: BTreeMap<String, i64>,
    pub arrastos: BTreeMap<String, i64>,
    pub falhas: BTreeMap<String, i64>,
}

fn iso(t: chrono::DateTime<Local>) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

impl SessionRecord {
    #[must_use]
    pub fn to_json_value(&self) -> Value {
        let fim = Local::now();
        let inicio = fim - Duration::milliseconds((self.segundos * 1000.0) as i64);
        json!({
            "inicio": iso(inicio),
            "fim": iso(fim),
            "duracao_seg": (self.segundos * 10.0).round() / 10.0,
            "pausado_seg": (self.pausado_seg * 10.0).round() / 10.0,
            "partidas": self.partidas,
            "total_acoes": self.acoes,
            "cliques": self.cliques,
            "arrastos": self.arrastos,
            "falhas": self.falhas,
            "modo": self.modo,
            "motivo": self.motivo,
            "jogo": self.jogo,
        })
    }
}

fn json_int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f as i64))
            .unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        Some(Value::Bool(b)) => i64::from(*b),
        _ => 0,
    }
}

fn json_real(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct HistoryAggregate {
    pub sessoes: i64,
    pub acoes: i64,
    pub partidas: i64,
    pub falhas: i64,
    pub segundos: f64,
    pub por_dia: Vec<(String, i64)>,
}

#[must_use]
pub fn aggregate_history(
    sessions: &[Map<String, Value>],
    days: i64,
    today: Option<&str>,
) -> HistoryAggregate {
    let end = today
        .and_then(|h| NaiveDate::parse_from_str(h, "%Y-%m-%d").ok())
        .unwrap_or_else(|| Local::now().date_naive());
    let last_days: Vec<String> = (0..days)
        .rev()
        .map(|i| (end - Duration::days(i)).format("%Y-%m-%d").to_string())
        .collect();
    let day_index: std::collections::HashMap<&str, usize> = last_days
        .iter()
        .enumerate()
        .map(|(i, d)| (d.as_str(), i))
        .collect();
    let mut by_day: Vec<i64> = vec![0; last_days.len()];
    let mut agg = HistoryAggregate {
        sessoes: sessions.len() as i64,
        acoes: 0,
        partidas: 0,
        falhas: 0,
        segundos: 0.0,
        por_dia: vec![],
    };
    for s in sessions {
        let n = json_int(s.get("total_acoes"));
        agg.acoes += n;
        agg.partidas += json_int(s.get("partidas"));
        agg.segundos += json_real(s.get("duracao_seg"));
        if let Some(Value::Object(f)) = s.get("falhas") {
            agg.falhas += f.values().map(|v| json_int(Some(v))).sum::<i64>();
        }
        if let Some(Value::String(t)) = s.get("fim").or_else(|| s.get("inicio"))
            && t.len() >= 10
            && let Some(&i) = day_index.get(&t[..10])
        {
            by_day[i] += n;
        }
    }
    agg.por_dia = last_days
        .iter()
        .zip(by_day)
        .map(|(d, n)| (d[5..].replace('-', "/"), n))
        .collect();
    agg
}

fn csv_cell(t: &str) -> String {
    if t.contains([';', '"', '\n']) {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t.to_string()
    }
}

#[must_use]
pub fn export_history_csv(sessions: &[Map<String, Value>]) -> String {
    let txt = |s: &Map<String, Value>, k: &str| match s.get(k) {
        Some(Value::String(t)) => t.clone(),
        Some(v) if truthy(v) => v.to_string(),
        _ => String::new(),
    };
    let mut out = String::from("inicio;fim;modo;duracao_seg;acoes;partidas;falhas;motivo;jogo\n");
    for s in sessions {
        let falhas = match s.get("falhas") {
            Some(Value::Object(f)) => f.values().map(|v| json_int(Some(v))).sum::<i64>(),
            _ => 0,
        };
        let cols = [
            txt(s, "inicio"),
            txt(s, "fim"),
            txt(s, "modo"),
            json_real(s.get("duracao_seg")).to_string(),
            json_int(s.get("total_acoes")).to_string(),
            json_int(s.get("partidas")).to_string(),
            falhas.to_string(),
            txt(s, "motivo"),
            txt(s, "jogo"),
        ];
        out.push_str(
            &cols
                .iter()
                .map(|c| csv_cell(c))
                .collect::<Vec<_>>()
                .join(";"),
        );
        out.push('\n');
    }
    out
}
