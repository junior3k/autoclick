//! Pequenas funções que imitam o jeito do Python de converter e formatar valores,
//! para os arquivos e as mensagens saírem iguais aos do Autoclick em Python.

use serde_json::{Map, Value};
use std::fs;
use std::io;
use std::path::Path;

/// `bool(x)` do Python.
pub fn verdadeiro(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_none_or(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `float(x)`: números, bool e textos numéricos; qualquer outra coisa dá `None`.
pub fn como_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

/// `int(x)`: números (corta a parte decimal), bool e textos inteiros.
pub fn como_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)),
        Value::Bool(b) => Some(*b as i64),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

/// `float(d.get(k, padrao))`.
pub fn num(d: &Map<String, Value>, k: &str, padrao: f64) -> f64 {
    d.get(k).and_then(como_f64).unwrap_or(padrao)
}

/// `float(d.get(k, padrao) or ou)`: valor ausente usa `padrao`; valor "falso" (null, 0, "") vira `ou`.
pub fn num_ou(d: &Map<String, Value>, k: &str, padrao: f64, ou: f64) -> f64 {
    match d.get(k) {
        None => {
            if padrao == 0.0 {
                ou
            } else {
                padrao
            }
        }
        Some(v) if !verdadeiro(v) => ou,
        Some(v) => como_f64(v).unwrap_or(ou),
    }
}

/// `int(d.get(k, padrao) or ou)`.
pub fn int_ou(d: &Map<String, Value>, k: &str, padrao: i64, ou: i64) -> i64 {
    match d.get(k) {
        None => {
            if padrao == 0 {
                ou
            } else {
                padrao
            }
        }
        Some(v) if !verdadeiro(v) => ou,
        Some(v) => como_i64(v).unwrap_or(ou),
    }
}

/// `str(x)` do Python para valores vindos de JSON.
pub fn texto(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "None".into(),
        Some(Value::Bool(true)) => "True".into(),
        Some(Value::Bool(false)) => "False".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => match n.as_f64() {
            Some(f) if n.is_f64() => repr_float(f),
            _ => n.to_string(),
        },
        Some(o) => o.to_string(),
    }
}

/// `repr(float)` do Python (25.0, 0.1, 1e-05...).
pub fn repr_float(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let a = f.abs();
    if a != 0.0 && !(1e-4..1e16).contains(&a) {
        let s = format!("{:e}", f);
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        let e: i32 = e.parse().unwrap_or(0);
        return format!("{}e{}{:02}", m, if e < 0 { "-" } else { "+" }, e.abs());
    }
    format!("{:?}", f)
}

/// `f"{x:g}"` do Python (6 algarismos significativos, sem zeros sobrando).
pub fn fmt_g(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let exp = format!("{:.5e}", x);
    let (mant, e) = exp.split_once('e').unwrap();
    let e: i32 = e.parse().unwrap();
    if !(-4..6).contains(&e) {
        let mant = limpar_zeros(mant);
        return format!("{}e{}{:02}", mant, if e < 0 { "-" } else { "+" }, e.abs());
    }
    let casas = (5 - e).max(0) as usize;
    limpar_zeros(&format!("{:.*}", casas, x))
}

fn limpar_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

/// `round(x)` do Python: arredonda metades para o par.
pub fn arredondar(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// `round(x, 1)` do Python (olha o valor exato do número, como o Python).
pub fn arredondar_1(x: f64) -> f64 {
    format!("{:.1}", x).parse().unwrap_or(x)
}

/// `json.dumps(v, ensure_ascii=False, indent=2)`.
pub fn json_bonito(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// Lê um arquivo JSON; `None` se não existe ou não é JSON válido.
pub fn ler_json(caminho: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(caminho).ok()?).ok()
}

/// Grava JSON como o Python (UTF-8, 2 espaços), criando a pasta se preciso.
pub fn gravar_json(caminho: &Path, v: &Value) -> io::Result<()> {
    if let Some(p) = caminho.parent() {
        fs::create_dir_all(p)?;
    }
    fs::write(caminho, json_bonito(v))
}

/// `round(x, n)` do Python.
pub fn arredondar_n(x: f64, n: usize) -> f64 {
    format!("{:.*}", n, x).parse().unwrap_or(x)
}
