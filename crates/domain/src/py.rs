//! Python-compatible JSON value coercion and number formatting helpers for legacy config/scripts.

use serde_json::{Map, Value};

#[must_use]
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_none_or(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

#[must_use]
pub fn as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

#[must_use]
pub fn as_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)),
        Value::Bool(b) => Some(i64::from(*b)),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

#[must_use]
pub fn num(d: &Map<String, Value>, k: &str, default: f64) -> f64 {
    d.get(k).and_then(as_f64).unwrap_or(default)
}

#[must_use]
pub fn num_or(d: &Map<String, Value>, k: &str, default: f64, fallback: f64) -> f64 {
    match d.get(k) {
        None => {
            if default == 0.0 {
                fallback
            } else {
                default
            }
        }
        Some(v) if !truthy(v) => fallback,
        Some(v) => as_f64(v).unwrap_or(fallback),
    }
}

#[must_use]
pub fn int_or(d: &Map<String, Value>, k: &str, default: i64, fallback: i64) -> i64 {
    match d.get(k) {
        None => {
            if default == 0 {
                fallback
            } else {
                default
            }
        }
        Some(v) if !truthy(v) => fallback,
        Some(v) => as_i64(v).unwrap_or(fallback),
    }
}

#[must_use]
pub fn py_str(v: Option<&Value>) -> String {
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

#[must_use]
pub fn repr_float(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let a = f.abs();
    if a != 0.0 && !(1e-4..1e16).contains(&a) {
        let s = format!("{f:e}");
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        let e: i32 = e.parse().unwrap_or(0);
        return format!("{m}e{}{:02}", if e < 0 { "-" } else { "+" }, e.abs());
    }
    format!("{f:?}")
}

#[must_use]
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
    let exp = format!("{x:.5e}");
    let (mant, e) = exp.split_once('e').unwrap();
    let e: i32 = e.parse().unwrap();
    if !(-4..6).contains(&e) {
        let mant = trim_zeros(mant);
        return format!("{mant}e{}{:02}", if e < 0 { "-" } else { "+" }, e.abs());
    }
    let dec = (5 - e).max(0) as usize;
    trim_zeros(&format!("{x:.dec$}"))
}

fn trim_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

#[must_use]
pub fn round_ties_even(x: f64) -> i64 {
    x.round_ties_even() as i64
}

#[must_use]
pub fn round_1(x: f64) -> f64 {
    round_n(x, 1)
}

#[must_use]
pub fn round_n(x: f64, n: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    if n == 0 {
        let v = x.round_ties_even();
        return if v == 0.0 { 0.0 } else { v };
    }
    if n <= 12 {
        let f = 10_f64.powi(n as i32);
        let scaled = x * f;
        if scaled.is_finite() {
            let v = scaled.round_ties_even() / f;
            return if v == 0.0 { 0.0 } else { v };
        }
    }
    format!("{x:.n$}").parse().unwrap_or(x)
}
