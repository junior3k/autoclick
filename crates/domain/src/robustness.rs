//! Session robustness: final report, webhook payload builder, secret redaction, and stall detector.

use crate::py::fmt_g;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize, Type)]
pub struct SessionReport {
    pub inicio: String,
    pub duracao: f64,
    pub pausado: f64,
    pub partidas: i64,
    pub total_acoes: i64,
    pub cliques: BTreeMap<String, i64>,
    pub arrastos: BTreeMap<String, i64>,
    pub falhas: BTreeMap<String, i64>,
    pub avisos: Vec<String>,
    pub motivo: String,
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

impl SessionReport {
    #[must_use]
    pub fn to_json_value(&self) -> Value {
        json!({
            "inicio": self.inicio,
            "duracao_seg": round1(self.duracao),
            "pausado_seg": round1(self.pausado),
            "partidas": self.partidas,
            "total_acoes": self.total_acoes,
            "cliques": self.cliques,
            "arrastos": self.arrastos,
            "falhas": self.falhas,
            "avisos": self.avisos,
            "motivo": self.motivo,
        })
    }

    #[must_use]
    pub fn to_text(&self) -> String {
        let mut lines = vec![
            "Resumo da sessão".to_string(),
            format!("  início: {}", self.inicio),
            format!(
                "  duração: {}s (pausado: {}s)",
                fmt_g(round1(self.duracao)),
                fmt_g(round1(self.pausado))
            ),
            format!(
                "  partidas: {} | ações: {}",
                self.partidas, self.total_acoes
            ),
        ];
        for (title, map) in [
            ("cliques", &self.cliques),
            ("arrastos", &self.arrastos),
            ("falhas", &self.falhas),
        ] {
            if !map.is_empty() {
                let items = map
                    .iter()
                    .map(|(k, n)| format!("{k}={n}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                lines.push(format!("  {title}: {items}"));
            }
        }
        if !self.avisos.is_empty() {
            lines.push(format!("  avisos ({}):", self.avisos.len()));
            let start = self.avisos.len().saturating_sub(10);
            lines.extend(self.avisos[start..].iter().map(|a| format!("    - {a}")));
        }
        if !self.motivo.is_empty() {
            lines.push(format!("  terminou: {}", self.motivo));
        }
        lines.join("\n")
    }

    #[must_use]
    pub fn format_for_path(&self, path: &str) -> String {
        if path.to_lowercase().ends_with(".json") {
            serde_json::to_string_pretty(&self.to_json_value()).unwrap_or_default()
        } else {
            format!("# Relatório do autoclick\n\n```\n{}\n```\n", self.to_text())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebhookRequest {
    pub url: String,
    pub body: String,
}

pub fn build_webhook_request(
    destination: &str,
    title: &str,
    text: &str,
) -> Result<WebhookRequest, String> {
    let dest = destination.trim();
    if dest.is_empty() {
        return Err("nenhum webhook configurado".into());
    }
    let msg = format!("{title}\n{text}");
    let lower = dest.to_lowercase();
    if lower.starts_with("telegram:") {
        let rest = &dest["telegram:".len()..];
        let (token, chat) = rest.split_once('@').unwrap_or((rest, ""));
        if token.is_empty() || chat.is_empty() {
            return Err("formato do Telegram: telegram:TOKEN@CHAT_ID".into());
        }
        Ok(WebhookRequest {
            url: format!("https://api.telegram.org/bot{token}/sendMessage"),
            body: json!({"chat_id": chat, "text": msg}).to_string(),
        })
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        let short: String = msg.chars().take(1900).collect();
        Ok(WebhookRequest {
            url: dest.to_string(),
            body: json!({"content": short, "text": msg}).to_string(),
        })
    } else {
        Err("use uma URL http(s) ou telegram:TOKEN@CHAT_ID".into())
    }
}

#[must_use]
pub fn redact_secret(msg: &str, destination: &str) -> String {
    let mut out = msg.to_string();
    let d = destination.trim();
    if !d.is_empty() {
        out = out.replace(d, "(webhook)");
    }
    if let Some(r) = d
        .strip_prefix("telegram:")
        .or_else(|| d.strip_prefix("TELEGRAM:"))
    {
        let token = r.split('@').next().unwrap_or("");
        if !token.is_empty() {
            out = out.replace(token, "(token)");
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownscaledFrame {
    pub w: usize,
    pub h: usize,
    pub bgr: Vec<u8>,
}

#[must_use]
pub fn downscale_bgr_24(w: usize, h: usize, bgr: &[u8]) -> DownscaledFrame {
    let (dw, dh) = (w.div_ceil(24), h.div_ceil(24));
    let mut out = Vec::with_capacity(dw * dh * 3);
    for y in (0..h).step_by(24) {
        for x in (0..w).step_by(24) {
            let i = (y * w + x) * 3;
            if let Some(px) = bgr.get(i..i + 3) {
                out.extend_from_slice(px);
            }
        }
    }
    DownscaledFrame {
        w: dw,
        h: dh,
        bgr: out,
    }
}

#[must_use]
pub fn mean_abs_diff(a: &DownscaledFrame, b: &DownscaledFrame) -> f64 {
    if a.bgr.is_empty() || a.bgr.len() != b.bgr.len() {
        return f64::MAX;
    }
    let sum: u64 = a
        .bgr
        .iter()
        .zip(&b.bgr)
        .map(|(x, y)| u64::from(x.abs_diff(*y)))
        .sum();
    sum as f64 / a.bgr.len() as f64
}

#[derive(Clone, Debug)]
pub struct StallDetector {
    pub seconds: f64,
    pub threshold: f64,
    pub interval_sec: f64,
    prev: Option<DownscaledFrame>,
    stalled_since: Option<f64>,
    warned: bool,
    last_check: Option<f64>,
}

impl StallDetector {
    #[must_use]
    pub fn new(seconds: f64) -> Self {
        Self {
            seconds,
            threshold: 1.0,
            interval_sec: 2.0,
            prev: None,
            stalled_since: None,
            warned: false,
            last_check: None,
        }
    }

    pub fn reset(&mut self) {
        self.prev = None;
        self.stalled_since = None;
        self.warned = false;
        self.last_check = None;
    }

    pub fn observe(&mut self, w: usize, h: usize, bgr: &[u8], now: f64) -> bool {
        if self.seconds <= 0.0 {
            return false;
        }
        if self.last_check.is_some_and(|u| now - u < self.interval_sec) {
            return false;
        }
        self.last_check = Some(now);
        let curr = downscale_bgr_24(w, h, bgr);
        let same = self.prev.as_ref().is_some_and(|p| {
            p.w == curr.w && p.h == curr.h && mean_abs_diff(p, &curr) <= self.threshold
        });
        self.prev = Some(curr);
        if !same {
            self.stalled_since = None;
            self.warned = false;
            return false;
        }
        let since = *self.stalled_since.get_or_insert(now);
        if !self.warned && now - since >= self.seconds {
            self.warned = true;
            return true;
        }
        false
    }
}
