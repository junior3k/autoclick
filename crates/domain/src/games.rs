//! Game profile domain model, slugification, Roblox log ID extraction, and per-game stats.

use crate::py::{as_f64, as_i64, py_str, repr_float, round_1, round_ties_even, truthy};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use specta::Type;
use std::collections::HashMap;
use std::sync::OnceLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

pub const GAMES_ROOT: &str = "jogos";
pub const GENERAL_SLUG: &str = "geral";
pub const GENERAL_NAME: &str = "Geral";
pub const GAME_META_FILE: &str = "jogo.json";

pub const GAME_OPTION_KEYS: [&str; 16] = [
    "modo_auto",
    "intervalo",
    "cooldown",
    "variacao",
    "confianca",
    "escala",
    "repeticao",
    "voltas",
    "pausa_loop",
    "velocidade",
    "som_volta",
    "som_tipo",
    "som_volume",
    "inatividade",
    "ao_travar",
    "tela_parada",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct GameProfile {
    pub slug: String,
    pub nome: String,
    pub ids: Vec<String>,
    pub assinatura: Vec<String>,
    #[specta(skip)]
    pub opcoes: Map<String, Value>,
}

impl GameProfile {
    #[must_use]
    pub fn new(slug: &str, nome: &str) -> Self {
        Self {
            slug: slug.into(),
            nome: nome.into(),
            ids: vec![],
            assinatura: vec![],
            opcoes: Map::new(),
        }
    }

    #[must_use]
    pub fn is_general(&self) -> bool {
        self.slug == GENERAL_SLUG
    }
}

fn rx<'a>(cell: &'a OnceLock<Regex>, pattern: &str) -> &'a Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

#[must_use]
pub fn slugify_game_name(name: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let stripped: String = name
        .to_lowercase()
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect();
    let s = rx(&R, "[^a-z0-9]+").replace_all(&stripped, "-");
    let s = s.trim_matches('-');
    let s = if s.is_empty() { "jogo" } else { s };
    s.chars().take(40).collect()
}

#[must_use]
pub fn game_from_json(slug: &str, d: &Map<String, Value>) -> GameProfile {
    let list = |k: &str| -> Vec<String> {
        d.get(k).and_then(Value::as_array).map_or(vec![], |v| {
            v.iter()
                .map(|x| py_str(Some(x)).trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
    };
    let nome = match d.get("nome") {
        Some(v) if truthy(v) => py_str(Some(v)),
        _ => if slug == GENERAL_SLUG {
            GENERAL_NAME
        } else {
            slug
        }
        .to_string(),
    };
    GameProfile {
        slug: slug.into(),
        nome,
        ids: list("ids"),
        assinatura: list("assinatura"),
        opcoes: d
            .get("opcoes")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default(),
    }
}

#[must_use]
pub fn game_to_json(g: &GameProfile) -> Value {
    json!({
        "nome": g.nome,
        "ids": g.ids,
        "assinatura": g.assinatura,
        "opcoes": g.opcoes,
    })
}

fn id_patterns() -> &'static [Regex; 4] {
    static P: OnceLock<[Regex; 4]> = OnceLock::new();
    P.get_or_init(|| {
        [
            Regex::new(r#"(?i)place\s*_?id\s*[:=]\s*"?(\d{4,})"#).unwrap(),
            Regex::new(r#"(?i)universe\s*_?id\s*[:=]\s*"?(\d{4,})"#).unwrap(),
            Regex::new(r"(?i)\bplace\s+(\d{4,})").unwrap(),
            Regex::new(r"(?i)/games/(\d{4,})").unwrap(),
        ]
    })
}

#[must_use]
pub fn extract_ids_in_text(text: &str) -> Vec<String> {
    let mut found: Vec<(usize, String)> = vec![];
    for r in id_patterns() {
        for c in r.captures_iter(text) {
            found.push((c.get(0).expect("full match").start(), c[1].to_string()));
        }
    }
    found.sort();
    found.into_iter().map(|(_, i)| i).collect()
}

#[must_use]
pub fn extract_current_game_ids(text: &str) -> Vec<String> {
    static P: OnceLock<([Regex; 3], Regex)> = OnceLock::new();
    let (place, uni) = P.get_or_init(|| {
        (
            [
                Regex::new(r#"(?i)place\s*_?id\s*[:=]\s*"?(\d{4,})"#).unwrap(),
                Regex::new(r"(?i)\bplace\s+(\d{4,})").unwrap(),
                Regex::new(r"(?i)/games/(\d{4,})").unwrap(),
            ],
            Regex::new(r#"(?i)universe\s*_?id\s*[:=]\s*"?(\d{4,})"#).unwrap(),
        )
    });
    let mut last_place: Option<(usize, String)> = None;
    for r in place {
        for c in r.captures_iter(text) {
            let s = c.get(0).expect("full match").start();
            if last_place.as_ref().is_none_or(|(p, _)| s > *p) {
                last_place = Some((s, c[1].to_string()));
            }
        }
    }
    let Some((pos, place_id)) = last_place else {
        return uni
            .captures_iter(text)
            .last()
            .map_or_default(|c| vec![c[1].to_string()]);
    };
    let line_start = text[..pos].rfind('\n').map_or(0, |i| i + 1);
    let mut ids = vec![place_id];
    if let Some(c) = uni.captures(&text[line_start..]) {
        let u = c[1].to_string();
        if !ids.contains(&u) {
            ids.push(u);
        }
    }
    ids
}

#[must_use]
pub fn match_game_by_ids(games: &[GameProfile], ids: &[String]) -> (Option<String>, String) {
    let Some(first) = ids.first() else {
        return (None, String::new());
    };
    for id in ids {
        if let Some(g) = games.iter().find(|g| !g.is_general() && g.ids.contains(id)) {
            return (Some(g.slug.clone()), id.clone());
        }
    }
    (None, first.clone())
}

#[must_use]
pub fn sanitize_log_clues(log_name: &str, tail: &str, max_lines: usize) -> String {
    static CLUE: OnceLock<Regex> = OnceLock::new();
    static STAMP: OnceLock<Regex> = OnceLock::new();
    static SECRET: OnceLock<Regex> = OnceLock::new();
    let clue = rx(
        &CLUE,
        r"(?i)place\s*_?id|universe\s*_?id|\bplace\s+\d|/games/\d|joining game|game_join|teleport|disconnect",
    );
    let mut seen: Vec<String> = vec![];
    let mut seen_set = std::collections::HashSet::new();
    for ln in tail.lines() {
        if clue.is_match(ln) {
            let t = ln.trim();
            let t = rx(&STAMP, r"^\S+\s+").replace(t, "").into_owned();
            let t: String = t.chars().take(200).collect();
            let t = rx(&SECRET, r"(?i)(token|cookie|ticket|auth)\S*[:=]\s*\S+")
                .replace_all(&t, "${1}=***")
                .into_owned();
            if seen_set.insert(t.clone()) {
                seen.push(t);
            }
        }
    }
    let mut ids: Vec<String> = vec![];
    let mut ids_set = std::collections::HashSet::new();
    for i in extract_ids_in_text(&seen.join("\n")) {
        if ids_set.insert(i.clone()) {
            ids.push(i);
        }
    }
    let ids_txt = if ids.is_empty() {
        "nenhum".to_string()
    } else {
        ids.join(", ")
    };
    let mut lines = vec![
        format!("Log: {log_name}"),
        format!("Ids encontrados: {ids_txt}"),
        format!("Linhas úteis (últimas {max_lines}):"),
    ];
    lines.extend(
        seen.iter()
            .skip(seen.len().saturating_sub(max_lines))
            .cloned(),
    );
    lines.join("\n")
}

fn val_f(v: &Value, k: &str) -> f64 {
    v.get(k)
        .filter(|x| truthy(x))
        .and_then(as_f64)
        .unwrap_or(0.0)
}

fn val_i(v: &Value, k: &str) -> i64 {
    v.get(k).filter(|x| truthy(x)).and_then(as_i64).unwrap_or(0)
}

#[must_use]
pub fn game_statistics(sessions: &[Value]) -> Vec<Value> {
    struct Row {
        jogo: String,
        sessoes: i64,
        segundos: f64,
        voltas: i64,
        acoes: i64,
        botoes: Map<String, Value>,
    }
    let mut rows: Vec<Row> = vec![];
    let mut row_idx = std::collections::HashMap::<String, usize>::new();
    for s in sessions {
        let slug = match s.get("jogo") {
            Some(v) if truthy(v) => py_str(Some(v)),
            _ => GENERAL_SLUG.to_string(),
        };
        let pos = match row_idx.get(&slug).copied() {
            Some(idx) => idx,
            None => {
                let idx = rows.len();
                row_idx.insert(slug.clone(), idx);
                rows.push(Row {
                    jogo: slug,
                    sessoes: 0,
                    segundos: 0.0,
                    voltas: 0,
                    acoes: 0,
                    botoes: Map::new(),
                });
                idx
            }
        };
        let r = &mut rows[pos];
        r.sessoes += 1;
        r.segundos += val_f(s, "duracao_seg") - val_f(s, "pausado_seg");
        r.voltas += val_i(s, "partidas");
        r.acoes += val_i(s, "total_acoes");
        if let Some(Value::Object(c)) = s.get("cliques") {
            for (k, v) in c {
                let curr = r.botoes.get(k).and_then(Value::as_i64).unwrap_or(0);
                r.botoes
                    .insert(k.clone(), Value::from(curr + as_i64(v).unwrap_or(0)));
            }
        }
    }
    let mut out: Vec<(f64, Value)> = rows
        .into_iter()
        .map(|r| {
            let seg = r.segundos.max(0.0);
            let vh = if seg > 0.0 && r.voltas != 0 {
                round_1(r.voltas as f64 / (seg / 3600.0))
            } else {
                0.0
            };
            let sv = if r.voltas != 0 {
                round_1(seg / r.voltas as f64)
            } else {
                0.0
            };
            (
                seg,
                json!({
                    "jogo": r.jogo,
                    "sessoes": r.sessoes,
                    "segundos": seg,
                    "voltas": r.voltas,
                    "acoes": r.acoes,
                    "botoes": r.botoes,
                    "voltas_hora": vh,
                    "seg_por_volta": sv,
                }),
            )
        })
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|(_, v)| v).collect()
}

#[must_use]
pub fn statistics_to_csv(sessions: &[Value], names: &HashMap<String, String>) -> String {
    let mut lines =
        vec!["jogo;sessoes;tempo_seg;voltas;voltas_por_hora;seg_por_volta;acoes".to_string()];
    for r in game_statistics(sessions) {
        let jogo = r["jogo"].as_str().unwrap_or("");
        let name = names.get(jogo).cloned().unwrap_or_else(|| jogo.to_string());
        lines.push(
            [
                name,
                r["sessoes"].to_string(),
                round_ties_even(r["segundos"].as_f64().unwrap_or(0.0)).to_string(),
                r["voltas"].to_string(),
                repr_float(r["voltas_hora"].as_f64().unwrap_or(0.0)).replace('.', ","),
                repr_float(r["seg_por_volta"].as_f64().unwrap_or(0.0)).replace('.', ","),
                r["acoes"].to_string(),
            ]
            .join(";"),
        );
    }
    lines.join("\n") + "\n"
}

#[must_use]
pub fn parse_id_list(t: &str) -> Vec<String> {
    let mut out = vec![];
    for x in t
        .split([',', ';', '\n', '\r'])
        .map(str::trim)
        .filter(|x| !x.is_empty())
    {
        let s = x.to_string();
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}
