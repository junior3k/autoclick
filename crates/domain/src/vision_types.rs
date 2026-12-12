use serde::{Deserialize, Serialize};
use specta::Type;

pub type Region = (i64, i64, i64, i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl From<Region> for Rect {
    fn from((x, y, w, h): Region) -> Self {
        Self { x, y, w, h }
    }
}

impl From<Rect> for Region {
    fn from(r: Rect) -> Self {
        (r.x, r.y, r.w, r.h)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct MatchHit {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub confidence: f64,
    pub scale: f64,
}

impl MatchHit {
    #[must_use]
    pub fn center(&self) -> (i64, i64) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct LabeledHit {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub label: String,
    pub score: f64,
    pub scale: f64,
}

impl LabeledHit {
    #[must_use]
    pub fn center(&self) -> (i64, i64) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

/// Remove near-duplicate hits keeping the highest-scoring hit within `dist` pixels.
#[must_use]
pub fn dedupe_hits(mut hits: Vec<LabeledHit>, dist: i64) -> Vec<LabeledHit> {
    hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<LabeledHit> = Vec::with_capacity(hits.len());
    for h in hits {
        let (cx, cy) = h.center();
        let close = kept.iter().any(|k| {
            let (kx, ky) = k.center();
            (cx - kx).abs() < dist && (cy - ky).abs() < dist
        });
        if !close {
            kept.push(h);
        }
    }
    kept
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "lowercase")]
pub enum CpuProfile {
    Leve,
    #[default]
    Normal,
    Rapido,
}

impl CpuProfile {
    #[must_use]
    pub fn max_threads(self, available_cores: usize) -> usize {
        let cores = available_cores.max(1);
        match self {
            Self::Leve => (cores / 2).clamp(1, 2),
            Self::Normal => cores.saturating_sub(2).max(1),
            Self::Rapido => cores,
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "leve" | "light" | "low" => Self::Leve,
            "rapido" | "rápido" | "fast" | "high" => Self::Rapido,
            _ => Self::Normal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type, Default)]
#[serde(rename_all = "lowercase")]
pub enum CaptureMode {
    #[default]
    Auto,
    Wgc,
    Gdi,
}

impl CaptureMode {
    #[must_use]
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "wgc" => Self::Wgc,
            "gdi" | "bitblt" => Self::Gdi,
            _ => Self::Auto,
        }
    }
}
