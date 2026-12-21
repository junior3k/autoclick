//! Button rules (`botoes.json`), target resolution, group selection, match state, and form conversion.

use crate::py::{as_f64, as_i64, fmt_g, py_str, round_ties_even, truthy};
use crate::vision_types::{LabeledHit, Region};
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const VALID_ACTIONS: [&str; 6] = ["clicar", "arrastar", "inicio", "ancora", "marcador", "erro"];
pub const NON_CLICKABLE_ACTIONS: [&str; 4] = ["inicio", "ancora", "marcador", "erro"];
pub const VALID_ON_SEE: [&str; 3] = ["avisar", "parar", "reconectar"];
pub const VALID_CHOICES: [&str; 3] = ["primeiro", "ultimo", "aleatorio"];

pub const MANAGED_FORM_KEYS: [&str; 18] = [
    "acao",
    "auto_detect",
    "vezes",
    "intervalo",
    "offset",
    "reiniciar_loop",
    "escolha",
    "grupo",
    "requer",
    "ignorar_se",
    "etapa",
    "confirmar_cinza",
    "queda_saturacao",
    "tentativas",
    "espera_confirmacao",
    "ao_ver",
    "reconectar_com",
    "destino",
];

pub type FormFields = BTreeMap<String, String>;
pub type Anchor = (f64, f64, f64, f64, f64);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Rule {
    pub acao: String,
    pub vezes: i64,
    pub intervalo: Option<f64>,
    pub destino: Option<(i64, i64)>,
    pub destino_janela: Option<(f64, f64)>,
    pub destino_ancora: Option<(String, i64, i64)>,
    pub offset: (i64, i64),
    pub confirmar_cinza: bool,
    pub queda_saturacao: f64,
    pub tentativas: i64,
    pub espera_confirmacao: f64,
    pub auto_detect: Option<bool>,
    pub escolha: Option<String>,
    pub grupo: Option<String>,
    pub reiniciar_loop: bool,
    pub requer: Vec<String>,
    pub ignorar_se: Vec<String>,
    pub etapa: Option<String>,
    pub ao_ver: String,
    pub reconectar_com: Option<String>,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            acao: "clicar".into(),
            vezes: 0,
            intervalo: None,
            destino: None,
            destino_janela: None,
            destino_ancora: None,
            offset: (0, 0),
            confirmar_cinza: false,
            queda_saturacao: 0.5,
            tentativas: 3,
            espera_confirmacao: 0.7,
            auto_detect: None,
            escolha: None,
            grupo: None,
            reiniciar_loop: false,
            requer: vec![],
            ignorar_se: vec![],
            etapa: None,
            ao_ver: "avisar".into(),
            reconectar_com: None,
        }
    }
}

pub type Rules = IndexMap<String, Rule>;

fn pair(v: &Value) -> Option<[&Value; 2]> {
    let a = v.as_array()?;
    (a.len() == 2).then(|| [&a[0], &a[1]])
}

fn parse_int(v: &Value, source: &str, name: &str) -> Result<i64, String> {
    as_i64(v).ok_or_else(|| {
        format!("{source}: valor inválido em '{name}' (era esperado um número inteiro).")
    })
}

fn parse_float(v: &Value, source: &str, name: &str) -> Result<f64, String> {
    as_f64(v)
        .ok_or_else(|| format!("{source}: valor inválido em '{name}' (era esperado um número)."))
}

pub fn parse_rules_from_value(raw: &Value, source: &str) -> Result<Rules, String> {
    let Value::Object(obj) = raw else {
        return Err(format!(
            "{source}: o arquivo deve ser um objeto JSON: {{\"botao\": {{...}}}}."
        ));
    };
    let mut rules = Rules::new();
    for (name, data) in obj {
        if name.starts_with('_') {
            continue;
        }
        let Value::Object(d) = data else {
            return Err(format!("{source}: a regra de '{name}' deve ser um objeto."));
        };
        rules.insert(name.clone(), parse_rule(d, source, name)?);
    }
    Ok(rules)
}

pub fn parse_rule(d: &Map<String, Value>, source: &str, name: &str) -> Result<Rule, String> {
    let acao = py_str(Some(
        d.get("acao").unwrap_or(&Value::String("clicar".into())),
    ))
    .to_lowercase();
    if !VALID_ACTIONS.contains(&acao.as_str()) {
        return Err(format!(
            "{source}: ação inválida em '{name}': '{acao}' (use: {}).",
            VALID_ACTIONS.join(", ")
        ));
    }
    let (mut destino, mut destino_janela, mut destino_ancora) = (None, None, None);
    let formats = "deve ser [x, y], {\"janela\": [fx, fy]} ou {\"ancora\": \"nome_do_png\", \"offset\": [dx, dy]}";
    if let Some(dr) = d.get("destino") {
        if let Some([x, y]) = pair(dr) {
            destino = Some((parse_int(x, source, name)?, parse_int(y, source, name)?));
        } else if let Value::Object(dd) = dr {
            if let Some(jr) = dd.get("janela") {
                let Some([jx, jy]) = pair(jr) else {
                    return Err(format!(
                        "{source}: \"janela\" em destino de '{name}' deve ser [fx, fy] (frações de 0 a 1 da janela)."
                    ));
                };
                let (fx, fy) = (
                    parse_float(jx, source, name)?,
                    parse_float(jy, source, name)?,
                );
                if !((0.0..=1.0).contains(&fx) && (0.0..=1.0).contains(&fy)) {
                    return Err(format!(
                        "{source}: destino.janela de '{name}' deve ter valores entre 0 e 1 (fração da largura e da altura da janela)."
                    ));
                }
                destino_janela = Some((fx, fy));
            } else if let Some(anc) = dd.get("ancora") {
                let def = Value::Array(vec![0.into(), 0.into()]);
                let Some([ox, oy]) = pair(dd.get("offset").unwrap_or(&def)) else {
                    return Err(format!(
                        "{source}: destino.offset de '{name}' deve ser [dx, dy]."
                    ));
                };
                destino_ancora = Some((
                    py_str(Some(anc)),
                    parse_int(ox, source, name)?,
                    parse_int(oy, source, name)?,
                ));
            } else {
                return Err(format!("{source}: 'destino' de '{name}' {formats}."));
            }
        } else {
            return Err(format!("{source}: 'destino' de '{name}' {formats}."));
        }
    }
    if acao == "arrastar"
        && destino.is_none()
        && destino_janela.is_none()
        && destino_ancora.is_none()
    {
        return Err(format!(
            "{source}: '{name}' é 'arrastar' mas não tem 'destino'."
        ));
    }
    let mut offset = (0, 0);
    if let Some(o) = d.get("offset") {
        let Some([ox, oy]) = pair(o) else {
            return Err(format!("{source}: 'offset' de '{name}' deve ser [dx, dy]."));
        };
        offset = (parse_int(ox, source, name)?, parse_int(oy, source, name)?);
    }
    let intervalo = match d.get("intervalo") {
        Some(v) if !v.is_null() => Some(parse_float(v, source, name)?),
        _ => None,
    };
    let auto_detect = match d.get("auto_detect") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => {
            return Err(format!(
                "{source}: 'auto_detect' de '{name}' deve ser true ou false."
            ));
        }
    };
    let grupo = d.get("grupo").filter(|v| !v.is_null());
    let mut escolha: Option<Value> = d.get("escolha").filter(|v| !v.is_null()).cloned();
    if escolha.is_none() && grupo.is_some() {
        escolha = Some(Value::String("primeiro".into()));
    }
    if let Some(e) = &escolha
        && !e.as_str().is_some_and(|s| VALID_CHOICES.contains(&s))
    {
        return Err(format!(
            "{source}: 'escolha' de '{name}' deve ser uma de: {}.",
            VALID_CHOICES.join(", ")
        ));
    }
    let reiniciar_loop = match d.get("reiniciar_loop") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => {
            return Err(format!(
                "{source}: 'reiniciar_loop' de '{name}' deve ser true ou false."
            ));
        }
    };
    let name_list = |key: &str| -> Result<Vec<String>, String> {
        match d.get(key) {
            None | Some(Value::Null) => Ok(vec![]),
            Some(Value::String(s)) => Ok(vec![s.clone()]),
            Some(Value::Array(a)) => Ok(a.iter().map(|x| py_str(Some(x))).collect()),
            Some(_) => Err(format!(
                "{source}: '{key}' de '{name}' deve ser um nome ou uma lista de nomes."
            )),
        }
    };
    let ao_ver = py_str(Some(
        d.get("ao_ver").unwrap_or(&Value::String("avisar".into())),
    ))
    .to_lowercase();
    if !VALID_ON_SEE.contains(&ao_ver.as_str()) {
        return Err(format!(
            "{source}: 'ao_ver' de '{name}' deve ser: {}.",
            VALID_ON_SEE.join(", ")
        ));
    }
    let requer = name_list("requer")?;
    let ignorar_se = name_list("ignorar_se")?;
    let is_drag = acao == "arrastar";
    let default_times = Value::from(i64::from(is_drag));
    Ok(Rule {
        requer,
        ignorar_se,
        etapa: d
            .get("etapa")
            .filter(|v| !v.is_null())
            .map(|v| py_str(Some(v))),
        ao_ver,
        reconectar_com: d
            .get("reconectar_com")
            .filter(|v| truthy(v))
            .map(|v| py_str(Some(v))),
        escolha: escolha.and_then(|e| e.as_str().map(str::to_string)),
        grupo: grupo.map(|v| py_str(Some(v))),
        reiniciar_loop,
        auto_detect,
        acao,
        vezes: parse_int(d.get("vezes").unwrap_or(&default_times), source, name)?,
        intervalo,
        destino,
        destino_janela,
        destino_ancora,
        offset,
        confirmar_cinza: d.get("confirmar_cinza").map_or(is_drag, truthy),
        queda_saturacao: d
            .get("queda_saturacao")
            .map_or(Ok(0.5), |v| parse_float(v, source, name))?,
        tentativas: d
            .get("tentativas")
            .map_or(Ok(3), |v| parse_int(v, source, name))?,
        espera_confirmacao: d
            .get("espera_confirmacao")
            .map_or(Ok(0.7), |v| parse_float(v, source, name))?,
    })
}

pub fn resolve_target(
    r: &Rule,
    window: Option<Region>,
    anchors: &HashMap<String, Anchor>,
    now: f64,
    ttl: f64,
) -> Result<(i64, i64), String> {
    if let Some(d) = r.destino {
        return Ok(d);
    }
    if let Some((fx, fy)) = r.destino_janela {
        let Some(w) = window else {
            return Err("janela do jogo não encontrada".into());
        };
        return Ok((
            round_ties_even(w.0 as f64 + fx * w.2 as f64),
            round_ties_even(w.1 as f64 + fy * w.3 as f64),
        ));
    }
    if let Some((name, dx, dy)) = &r.destino_ancora {
        return match anchors.get(name) {
            Some(a) if now - a.4 <= ttl => Ok((
                round_ties_even(a.0 + *dx as f64 * a.2),
                round_ties_even(a.1 + *dy as f64 * a.3),
            )),
            _ => Err(format!("a âncora '{name}' não está visível")),
        };
    }
    Err("regra sem destino".into())
}

pub struct GroupPicker {
    pub rearm_sec: f64,
    pub retry_after_sec: f64,
    locked: IndexMap<String, f64>,
    seen: HashMap<String, f64>,
    rng: Box<dyn FnMut(usize) -> usize>,
}

impl GroupPicker {
    #[must_use]
    pub fn new(rearm_sec: f64, retry_after_sec: f64) -> Self {
        let mut state: u64 = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(88_172_645_463_325_252, |d| d.as_nanos() as u64 | 1);
        let rng = move |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n.max(1) as u64) as usize
        };
        Self {
            rearm_sec,
            retry_after_sec,
            locked: IndexMap::new(),
            seen: HashMap::new(),
            rng: Box::new(rng),
        }
    }

    #[must_use]
    pub fn with_rng(mut self, f: impl FnMut(usize) -> usize + 'static) -> Self {
        self.rng = Box::new(f);
        self
    }

    #[must_use]
    pub fn group_of(h: &LabeledHit, rules: &Rules) -> Option<String> {
        let r = rules.get(&h.label)?;
        r.escolha.as_ref()?;
        Some(
            r.grupo
                .clone()
                .filter(|g| !g.is_empty())
                .unwrap_or_else(|| h.label.clone()),
        )
    }

    pub fn filter(&mut self, hits: &[LabeledHit], rules: &Rules, now: f64) -> Vec<LabeledHit> {
        let mut by_group: IndexMap<String, Vec<LabeledHit>> = IndexMap::new();
        let mut free: Vec<LabeledHit> = Vec::new();
        for h in hits {
            match Self::group_of(h, rules) {
                None => free.push(h.clone()),
                Some(g) => by_group.entry(g).or_default().push(h.clone()),
            }
        }
        let mut to_remove = Vec::new();
        for (g, &locked_at) in &self.locked {
            let visible = by_group.contains_key(g);
            let gone_long_enough =
                !visible && now - self.seen.get(g).copied().unwrap_or(0.0) >= self.rearm_sec;
            let no_response = visible && now - locked_at >= self.retry_after_sec;
            if gone_long_enough || no_response {
                to_remove.push(g.clone());
            }
        }
        for g in to_remove {
            self.locked.shift_remove(&g);
        }
        for (g, mut list) in by_group {
            if let Some(slot) = self.seen.get_mut(&g) {
                *slot = now;
            } else {
                self.seen.insert(g.clone(), now);
            }
            if self.locked.contains_key(&g) {
                continue;
            }
            let mode = rules[&list[0].label].escolha.as_deref();
            list.sort_by_key(|k| (k.x, k.y));
            let pick_idx = match mode {
                Some("ultimo") => list.len() - 1,
                Some("aleatorio") => (self.rng)(list.len()),
                _ => 0,
            };
            free.push(list.swap_remove(pick_idx));
        }
        free
    }

    pub fn lock(&mut self, h: &LabeledHit, rules: &Rules, now: f64) {
        if let Some(g) = Self::group_of(h, rules) {
            self.locked.insert(g.clone(), now);
            self.seen.insert(g, now);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchState {
    pub match_num: i64,
    pub done: HashMap<String, i64>,
    pub attempts: HashMap<String, i64>,
    pub gave_up: BTreeSet<String>,
    pub start_visible: bool,
}

impl Default for MatchState {
    fn default() -> Self {
        Self {
            match_num: 1,
            done: HashMap::new(),
            attempts: HashMap::new(),
            gave_up: BTreeSet::new(),
            start_visible: false,
        }
    }
}

impl MatchState {
    pub fn reset_match(&mut self) {
        self.match_num += 1;
        self.done.clear();
        self.attempts.clear();
        self.gave_up.clear();
    }
}

pub const CSV_HEADER: [&str; 9] = [
    "horario", "t_seg", "tipo", "botao", "x", "y", "x2", "y2", "detalhe",
];

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[must_use]
pub fn format_csv_row(cols: &[String]) -> String {
    let joined = cols
        .iter()
        .map(|c| csv_cell(c))
        .collect::<Vec<_>>()
        .join(",");
    format!("{joined}\r\n")
}

// ------------------------------------------------------------------ //
// Button form helpers (botoes.json <-> UI fields)
// ------------------------------------------------------------------ //

fn list_to_csv(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| py_str(Some(x)))
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

pub fn split_names(txt: &str) -> Vec<String> {
    txt.replace(';', ",")
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

#[must_use]
pub fn rule_to_fields(r: &Map<String, Value>) -> FormFields {
    let acao = py_str(Some(
        r.get("acao").unwrap_or(&Value::String("clicar".into())),
    ))
    .to_lowercase();
    let is_drag = acao == "arrastar";
    let mut c = FormFields::new();
    let mut put = |k: &str, v: String| {
        c.insert(k.to_string(), v);
    };
    put("acao", acao);
    put(
        "auto_detect",
        match r.get("auto_detect") {
            None | Some(Value::Null) => "padrão".into(),
            Some(v) => if truthy(v) { "sim" } else { "não" }.into(),
        },
    );
    put(
        "vezes",
        r.get("vezes").map_or_else(
            || if is_drag { "1" } else { "0" }.to_string(),
            |v| py_str(Some(v)),
        ),
    );
    put(
        "intervalo",
        match r.get("intervalo") {
            None | Some(Value::Null) => String::new(),
            Some(v) => fmt_g(as_f64(v).unwrap_or(0.0)),
        },
    );
    put("off_x", "0".into());
    put("off_y", "0".into());
    put(
        "reiniciar_loop",
        if r.get("reiniciar_loop").is_some_and(truthy) {
            "1"
        } else {
            "0"
        }
        .into(),
    );
    put(
        "escolha",
        r.get("escolha")
            .filter(|v| truthy(v))
            .map_or_default(|v| py_str(Some(v))),
    );
    put(
        "grupo",
        r.get("grupo")
            .filter(|v| truthy(v))
            .map_or_default(|v| py_str(Some(v))),
    );
    put("requer", list_to_csv(r.get("requer")));
    put("ignorar_se", list_to_csv(r.get("ignorar_se")));
    put(
        "etapa",
        r.get("etapa")
            .filter(|v| truthy(v))
            .map_or_default(|v| py_str(Some(v))),
    );
    put(
        "confirmar_cinza",
        if r.get("confirmar_cinza").map_or(is_drag, truthy) {
            "1"
        } else {
            "0"
        }
        .into(),
    );
    put(
        "queda",
        fmt_g(r.get("queda_saturacao").and_then(as_f64).unwrap_or(0.5)),
    );
    put(
        "tentativas",
        r.get("tentativas")
            .map_or_else(|| "3".to_string(), |v| py_str(Some(v))),
    );
    put(
        "espera_conf",
        fmt_g(r.get("espera_confirmacao").and_then(as_f64).unwrap_or(0.7)),
    );
    put(
        "ao_ver",
        r.get("ao_ver")
            .map_or_else(|| "avisar".to_string(), |v| py_str(Some(v))),
    );
    put(
        "reconectar_com",
        r.get("reconectar_com")
            .filter(|v| truthy(v))
            .map_or_default(|v| py_str(Some(v))),
    );
    for k in ["dest_x", "dest_y", "dest_fx", "dest_fy", "dest_ancora"] {
        put(k, String::new());
    }
    put("dest_tipo", "nenhum".into());
    put("dest_dx", "0".into());
    put("dest_dy", "0".into());
    if let Some(Value::Array(o)) = r.get("offset")
        && o.len() == 2
    {
        put("off_x", py_str(Some(&o[0])));
        put("off_y", py_str(Some(&o[1])));
    }
    match r.get("destino") {
        Some(Value::Array(d)) if d.len() == 2 => {
            put("dest_tipo", "fixo".into());
            put("dest_x", py_str(Some(&d[0])));
            put("dest_y", py_str(Some(&d[1])));
        }
        Some(Value::Object(d)) => {
            if let Some(Value::Array(j)) = d.get("janela")
                && j.len() == 2
            {
                put("dest_tipo", "janela".into());
                put("dest_fx", fmt_g(as_f64(&j[0]).unwrap_or(0.0)));
                put("dest_fy", fmt_g(as_f64(&j[1]).unwrap_or(0.0)));
            } else if let Some(a) = d.get("ancora") {
                put("dest_tipo", "ancora".into());
                put("dest_ancora", py_str(Some(a)));
                if let Some(Value::Array(o)) = d.get("offset")
                    && o.len() == 2
                {
                    put("dest_dx", py_str(Some(&o[0])));
                    put("dest_dy", py_str(Some(&o[1])));
                }
            }
        }
        _ => {}
    }
    c
}

fn form_int(txt: &str, name: &str, errors: &mut Vec<String>, min: Option<i64>) -> i64 {
    let t = txt.trim().replace(',', ".");
    let parsed = if t.is_empty() {
        Some(0.0)
    } else {
        t.parse::<f64>().ok().filter(|f| f.is_finite())
    };
    let Some(f) = parsed else {
        errors.push(format!("“{name}” deve ser um número inteiro."));
        return 0;
    };
    let v = f.trunc() as i64;
    if let Some(m) = min
        && v < m
    {
        errors.push(format!("“{name}” deve ser pelo menos {m}."));
    }
    v
}

fn form_float(txt: &str, name: &str, errors: &mut Vec<String>) -> f64 {
    let t = txt.trim().replace(',', ".");
    if t.is_empty() {
        return 0.0;
    }
    if let Some(f) = t.parse::<f64>().ok().filter(|f| f.is_finite()) {
        f
    } else {
        errors.push(format!("“{name}” deve ser um número."));
        0.0
    }
}

fn json_num(f: f64) -> Value {
    serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number)
}

fn json_pair(a: i64, b: i64) -> Value {
    Value::Array(vec![Value::from(a), Value::from(b)])
}

#[must_use]
pub fn fields_to_rule(
    original: &Map<String, Value>,
    c: &FormFields,
) -> (Map<String, Value>, Vec<String>) {
    let g = |k: &str, d: &str| c.get(k).map_or_else(|| d.to_string(), Clone::clone);
    let mut errors = Vec::new();
    let mut r: Map<String, Value> = original
        .iter()
        .filter(|(k, _)| !MANAGED_FORM_KEYS.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let acao = g("acao", "clicar");
    r.insert("acao".into(), Value::String(acao.clone()));
    match g("auto_detect", "padrão").as_str() {
        "sim" => {
            r.insert("auto_detect".into(), Value::Bool(true));
        }
        "não" => {
            r.insert("auto_detect".into(), Value::Bool(false));
        }
        _ => {}
    }
    let vezes = form_int(&g("vezes", "0"), "vezes", &mut errors, Some(0));
    if (acao == "arrastar" && vezes != 1) || (acao != "arrastar" && vezes != 0) {
        r.insert("vezes".into(), Value::from(vezes));
    }
    if !g("intervalo", "").trim().is_empty() {
        let iv = form_float(&g("intervalo", ""), "intervalo", &mut errors);
        if iv < 0.0 {
            errors.push("“intervalo” não pode ser negativo.".into());
        }
        r.insert("intervalo".into(), json_num(iv));
    }
    let ox = form_int(&g("off_x", "0"), "deslocamento X", &mut errors, None);
    let oy = form_int(&g("off_y", "0"), "deslocamento Y", &mut errors, None);
    if ox != 0 || oy != 0 {
        r.insert("offset".into(), json_pair(ox, oy));
    }
    if g("reiniciar_loop", "") == "1" {
        r.insert("reiniciar_loop".into(), Value::Bool(true));
    }
    if !g("escolha", "").is_empty() {
        r.insert("escolha".into(), Value::String(g("escolha", "")));
        if !g("grupo", "").trim().is_empty() {
            r.insert(
                "grupo".into(),
                Value::String(g("grupo", "").trim().to_string()),
            );
        }
    }
    for key in ["requer", "ignorar_se"] {
        let n = split_names(&g(key, ""));
        if !n.is_empty() {
            r.insert(
                key.into(),
                Value::Array(n.into_iter().map(Value::String).collect()),
            );
        }
    }
    if !g("etapa", "").trim().is_empty() {
        r.insert(
            "etapa".into(),
            Value::String(g("etapa", "").trim().to_string()),
        );
    }
    if acao == "arrastar" {
        if g("confirmar_cinza", "") != "1" {
            r.insert("confirmar_cinza".into(), Value::Bool(false));
        }
        let q = form_float(&g("queda", "0.5"), "queda de saturação", &mut errors);
        if !(q > 0.0 && q <= 1.0) {
            errors.push("“queda de saturação” deve estar entre 0 e 1.".into());
        } else if (q - 0.5).abs() > 1e-9 {
            r.insert("queda_saturacao".into(), json_num(q));
        }
        let t = form_int(&g("tentativas", "3"), "tentativas", &mut errors, Some(1));
        if t != 3 {
            r.insert("tentativas".into(), Value::from(t));
        }
        let e = form_float(
            &g("espera_conf", "0.7"),
            "espera de confirmação",
            &mut errors,
        );
        if (e - 0.7).abs() > 1e-9 {
            r.insert("espera_confirmacao".into(), json_num(e));
        }
        match g("dest_tipo", "nenhum").as_str() {
            "fixo" => {
                let x = form_int(&g("dest_x", ""), "destino X", &mut errors, None);
                let y = form_int(&g("dest_y", ""), "destino Y", &mut errors, None);
                r.insert("destino".into(), json_pair(x, y));
            }
            "janela" => {
                let fx = form_float(&g("dest_fx", ""), "destino fração X", &mut errors);
                let fy = form_float(&g("dest_fy", ""), "destino fração Y", &mut errors);
                if !((0.0..=1.0).contains(&fx) && (0.0..=1.0).contains(&fy)) {
                    errors.push(
                        "A fração do destino deve estar entre 0 e 1 (0.5 = meio da janela).".into(),
                    );
                }
                let mut d = Map::new();
                d.insert(
                    "janela".into(),
                    Value::Array(vec![json_num(fx), json_num(fy)]),
                );
                r.insert("destino".into(), Value::Object(d));
            }
            "ancora" => {
                if g("dest_ancora", "").trim().is_empty() {
                    errors.push("Escolha a imagem âncora do destino.".into());
                }
                let dx = form_int(
                    &g("dest_dx", "0"),
                    "deslocamento X da âncora",
                    &mut errors,
                    None,
                );
                let dy = form_int(
                    &g("dest_dy", "0"),
                    "deslocamento Y da âncora",
                    &mut errors,
                    None,
                );
                let mut d = Map::new();
                d.insert(
                    "ancora".into(),
                    Value::String(g("dest_ancora", "").trim().to_string()),
                );
                d.insert("offset".into(), json_pair(dx, dy));
                r.insert("destino".into(), Value::Object(d));
            }
            _ => errors.push(
                "“arrastar” precisa de um destino (fixo, fração da janela ou âncora).".into(),
            ),
        }
    } else if acao == "clicar" && g("confirmar_cinza", "") == "1" {
        r.insert("confirmar_cinza".into(), Value::Bool(true));
    }
    if acao == "erro" && g("ao_ver", "avisar") != "avisar" {
        r.insert("ao_ver".into(), Value::String(g("ao_ver", "avisar")));
    }
    if acao == "erro"
        && g("ao_ver", "") == "reconectar"
        && !g("reconectar_com", "").trim().is_empty()
    {
        r.insert(
            "reconectar_com".into(),
            Value::String(g("reconectar_com", "").trim().to_string()),
        );
    }
    (r, errors)
}

#[must_use]
pub fn stage_to_fields(e: &Map<String, Value>) -> FormFields {
    let mut c = FormFields::new();
    c.insert(
        "etapa".into(),
        e.get("etapa").map_or_default(|v| py_str(Some(v))),
    );
    c.insert("quando".into(), list_to_csv(e.get("quando")));
    c.insert(
        "timeout".into(),
        match e.get("timeout") {
            Some(v) if truthy(v) => fmt_g(as_f64(v).unwrap_or(0.0)),
            _ => String::new(),
        },
    );
    c.insert(
        "ao_estourar".into(),
        e.get("ao_estourar")
            .map_or_else(|| "avisar".to_string(), |v| py_str(Some(v))),
    );
    c
}

#[must_use]
pub fn fields_to_stage(c: &FormFields) -> (Map<String, Value>, Vec<String>) {
    let g = |k: &str, d: &str| c.get(k).map_or_else(|| d.to_string(), Clone::clone);
    let mut errors = Vec::new();
    let name = g("etapa", "").trim().to_string();
    let when = split_names(&g("quando", ""));
    if name.is_empty() {
        errors.push("Dê um nome à etapa.".into());
    }
    if when.is_empty() {
        errors.push("Informe ao menos um botão em “aparece quando”.".into());
    }
    let mut e = Map::new();
    e.insert("etapa".into(), Value::String(name));
    e.insert(
        "quando".into(),
        Value::Array(when.into_iter().map(Value::String).collect()),
    );
    if !g("timeout", "").trim().is_empty() {
        let t = form_float(&g("timeout", ""), "tempo limite", &mut errors);
        if t < 0.0 {
            errors.push("O tempo limite não pode ser negativo.".into());
        } else if t != 0.0 {
            e.insert("timeout".into(), json_num(t));
        }
    }
    if g("ao_estourar", "avisar") != "avisar" {
        e.insert(
            "ao_estourar".into(),
            Value::String(g("ao_estourar", "avisar")),
        );
    }
    (e, errors)
}

#[must_use]
pub fn summarize_rule(r: &Map<String, Value>) -> String {
    let mut p = Vec::new();
    let acao = py_str(Some(
        r.get("acao").unwrap_or(&Value::String("clicar".into())),
    ));
    p.push(
        match acao.as_str() {
            "clicar" => "clicar",
            "arrastar" => "arrastar",
            "inicio" => "início de partida",
            "ancora" => "âncora",
            "marcador" => "só marcador",
            "erro" => "tela de erro",
            o => o,
        }
        .to_string(),
    );
    if r.get("auto_detect").is_some_and(truthy) {
        p.push("sozinho".into());
    }
    if let Some(v) = r.get("intervalo").and_then(as_f64) {
        p.push(format!("a cada {} s", fmt_g(v)));
    }
    if r.get("reiniciar_loop").is_some_and(truthy) {
        p.push("reinicia o ciclo".into());
    }
    let req = list_to_csv(r.get("requer"));
    if !req.is_empty() {
        p.push(format!("só se “{req}” aparecer"));
    }
    let ign = list_to_csv(r.get("ignorar_se"));
    if !ign.is_empty() {
        p.push(format!("não se “{ign}” aparecer"));
    }
    if let Some(e) = r.get("etapa").filter(|v| truthy(v)) {
        p.push(format!("etapa {}", py_str(Some(e))));
    }
    p.join(" · ")
}
