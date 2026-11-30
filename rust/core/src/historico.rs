//! Histórico de sessões: `historico/sessoes.jsonl`, uma linha JSON por sessão (o mesmo arquivo e os
//! mesmos campos do Python, então o histórico antigo continua aparecendo).

use crate::py::verdadeiro;
use chrono::{Duration, Local, NaiveDate};
use serde_json::{json, Map, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const PASTA: &str = "historico";
pub const ARQUIVO: &str = "sessoes.jsonl";

pub fn arquivo(base: &Path) -> PathBuf {
    base.join(PASTA).join(ARQUIVO)
}

/// Uma sessão terminada, como o Python grava.
pub struct Sessao<'a> {
    pub modo: &'a str,   // "gravar" | "reproduzir" | "rotina"
    pub motivo: &'a str, // "concluído" | "parado" | "erro: …"
    pub jogo: &'a str,
    pub segundos: f64,
    pub acoes: i64,
}

fn iso(t: chrono::DateTime<Local>) -> String {
    t.format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Acrescenta a sessão ao histórico. Falhar ao gravar não pode atrapalhar o uso: devolve o erro só para quem quiser avisar.
pub fn registrar(arq: &Path, s: &Sessao) -> std::io::Result<()> {
    let fim = Local::now();
    let inicio = fim - Duration::milliseconds((s.segundos * 1000.0) as i64);
    let linha = json!({
        "inicio": iso(inicio), "fim": iso(fim),
        "duracao_seg": (s.segundos * 10.0).round() / 10.0,
        "partidas": 0, "total_acoes": s.acoes, "falhas": {},
        "modo": s.modo, "motivo": s.motivo, "jogo": s.jogo,
    });
    if let Some(pai) = arq.parent() {
        fs::create_dir_all(pai)?;
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(arq)?;
    writeln!(f, "{}", serde_json::to_string(&linha).unwrap_or_default())
}

/// Sessões do arquivo (linhas quebradas são ignoradas), da mais antiga para a mais nova.
pub fn ler(arq: &Path) -> Vec<Map<String, Value>> {
    let Ok(texto) = fs::read(arq) else { return vec![] };
    String::from_utf8_lossy(&texto)
        .lines()
        .filter_map(|l| match serde_json::from_str::<Value>(l) {
            Ok(Value::Object(m)) => Some(m),
            _ => None,
        })
        .collect()
}

pub fn limpar(arq: &Path) -> std::io::Result<()> {
    match fs::remove_file(arq) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn inteiro(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        Some(Value::Bool(b)) => i64::from(*b),
        _ => 0,
    }
}

fn real(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

#[derive(Debug, PartialEq)]
pub struct Agregado {
    pub sessoes: i64,
    pub acoes: i64,
    pub partidas: i64,
    pub falhas: i64,
    pub segundos: f64,
    /// (dia "DD/MM", ações) dos últimos `dias` dias, o mais antigo primeiro.
    pub por_dia: Vec<(String, i64)>,
}

/// Totais e ações por dia (últimos `dias`, terminando em `hoje` = AAAA-MM-DD; sem `hoje`, o dia de hoje).
pub fn agregar(sessoes: &[Map<String, Value>], dias: i64, hoje: Option<&str>) -> Agregado {
    let fim = hoje.and_then(|h| NaiveDate::parse_from_str(h, "%Y-%m-%d").ok()).unwrap_or_else(|| Local::now().date_naive());
    let ult: Vec<String> = (0..dias).rev().map(|i| (fim - Duration::days(i)).format("%Y-%m-%d").to_string()).collect();
    let mut por_dia: Vec<i64> = vec![0; ult.len()];
    let mut a = Agregado { sessoes: sessoes.len() as i64, acoes: 0, partidas: 0, falhas: 0, segundos: 0.0, por_dia: vec![] };
    for s in sessoes {
        let n = inteiro(s.get("total_acoes"));
        a.acoes += n;
        a.partidas += inteiro(s.get("partidas"));
        a.segundos += real(s.get("duracao_seg"));
        if let Some(Value::Object(f)) = s.get("falhas") {
            a.falhas += f.values().map(|v| inteiro(Some(v))).sum::<i64>();
        }
        let dia: String = match s.get("fim").or_else(|| s.get("inicio")) {
            Some(Value::String(t)) => t.chars().take(10).collect(),
            _ => String::new(),
        };
        if let Some(i) = ult.iter().position(|d| *d == dia) {
            por_dia[i] += n;
        }
    }
    a.por_dia = ult.iter().zip(por_dia).map(|(d, n)| (d[5..].replace('-', "/"), n)).collect();
    a
}

fn campo_csv(t: &str) -> String {
    if t.contains([';', '"', '\n']) {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t.to_string()
    }
}

/// Todas as sessões em CSV (separador `;`, que o Excel em português abre direto).
pub fn csv(sessoes: &[Map<String, Value>]) -> String {
    let txt = |s: &Map<String, Value>, k: &str| match s.get(k) {
        Some(Value::String(t)) => t.clone(),
        Some(v) if verdadeiro(v) => v.to_string(),
        _ => String::new(),
    };
    let mut o = String::from("inicio;fim;modo;duracao_seg;acoes;partidas;falhas;motivo;jogo\n");
    for s in sessoes {
        let falhas = match s.get("falhas") {
            Some(Value::Object(f)) => f.values().map(|v| inteiro(Some(v))).sum::<i64>(),
            _ => 0,
        };
        let cols = [txt(s, "inicio"), txt(s, "fim"), txt(s, "modo"), real(s.get("duracao_seg")).to_string(), inteiro(s.get("total_acoes")).to_string(),
            inteiro(s.get("partidas")).to_string(), falhas.to_string(), txt(s, "motivo"), txt(s, "jogo")];
        o.push_str(&cols.iter().map(|c| campo_csv(c)).collect::<Vec<_>>().join(";"));
        o.push('\n');
    }
    o
}
