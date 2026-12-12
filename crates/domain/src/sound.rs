//! Synthesized WAV sound cues (16-bit mono PCM @ 22050 Hz).

use crate::py::{as_f64, truthy};
use serde_json::{Map, Value};
use std::f64::consts::PI;

pub const SAMPLE_RATE: usize = 22050;
pub const SOUND_TYPES: [&str; 4] = ["sino", "gota", "marimba", "discreto"];
pub const SOUND_EVENTS: [&str; 6] = [
    "volta",
    "gravar_inicio",
    "gravar_fim",
    "repro_inicio",
    "repro_fim",
    "tique",
];
pub const SOUND_GROUPS: [&str; 4] = ["volta", "gravacao", "reproducao", "contagem"];

#[must_use]
pub fn event_group(event: &str) -> &'static str {
    match event {
        "gravar_inicio" | "gravar_fim" => "gravacao",
        "repro_inicio" | "repro_fim" => "reproducao",
        "tique" => "contagem",
        _ => "volta",
    }
}

fn n_samples(sec: f64) -> usize {
    (SAMPLE_RATE as f64 * sec) as usize
}

fn note(freq: f64, sec: f64, volume: f64) -> Vec<f64> {
    (0..n_samples(sec))
        .map(|i| {
            let t = i as f64 / SAMPLE_RATE as f64;
            let env = (t / 0.015).min(1.0) * (-t * 7.5).exp();
            let v = (2.0 * PI * freq * t).sin() + 0.25 * (2.0 * PI * freq * 2.0 * t).sin();
            volume * env * v / 1.25
        })
        .collect()
}

fn soft_note(freq: f64, sec: f64, volume: f64, decay: f64, harm: f64) -> Vec<f64> {
    (0..n_samples(sec))
        .map(|i| {
            let t = i as f64 / SAMPLE_RATE as f64;
            let env = (t / 0.012).min(1.0) * (-t * decay).exp();
            let v = (2.0 * PI * freq * t).sin() + harm * (2.0 * PI * freq * 2.0 * t).sin();
            volume * env * v / (1.0 + harm)
        })
        .collect()
}

fn silence(sec: f64) -> Vec<f64> {
    vec![0.0; n_samples(sec)]
}

fn return_samples(kind: &str, volume: f64) -> Vec<f64> {
    match kind {
        "gota" => {
            let mut phase = 0.0;
            (0..n_samples(0.28))
                .map(|i| {
                    let t = i as f64 / SAMPLE_RATE as f64;
                    let f = 1300.0 * (-t * 9.0).exp() + 420.0;
                    phase += 2.0 * PI * f / SAMPLE_RATE as f64;
                    volume * (t / 0.008).min(1.0) * (-t * 11.0).exp() * phase.sin()
                })
                .collect()
        }
        "marimba" => [523.25, 659.25, 783.99]
            .iter()
            .flat_map(|&f| soft_note(f, 0.17, volume, 14.0, 0.5))
            .collect(),
        "discreto" => soft_note(740.0, 0.16, volume * 0.8, 20.0, 0.1),
        _ => {
            let mut o = note(554.37, 0.20, volume);
            o.extend(silence(0.04));
            o.extend(note(880.0, 0.32, volume));
            o.extend(silence(0.02));
            o
        }
    }
}

fn event_notes(event: &str) -> Option<&'static [f64]> {
    Some(match event {
        "gravar_inicio" => &[392.00, 587.33],
        "gravar_fim" => &[587.33, 392.00],
        "repro_inicio" => &[523.25, 659.25, 783.99],
        "repro_fim" => &[783.99, 659.25, 523.25],
        _ => return None,
    })
}

fn event_samples(event: &str, kind: &str, volume: f64) -> Vec<f64> {
    if event == "tique" {
        let mut tq = soft_note(1000.0, 0.05, volume * 0.6, 45.0, 0.0);
        let fade = n_samples(0.012);
        let n = tq.len();
        for k in 0..fade.min(n) {
            tq[n - 1 - k] *= k as f64 / fade as f64;
        }
        return tq;
    }
    let (decay, harm) = match kind {
        "gota" => (16.0, 0.05),
        "marimba" => (14.0, 0.5),
        "discreto" => (20.0, 0.1),
        _ => (9.0, 0.25),
    };
    let notes = event_notes(event).unwrap_or(&[]);
    let dur = if notes.len() == 2 { 0.16 } else { 0.11 };
    let mut out = Vec::new();
    for &f in notes {
        out.extend(soft_note(f, dur, volume, decay, harm));
        out.extend(silence(0.02));
    }
    out
}

fn encode_wav(samples: &[f64]) -> Vec<u8> {
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|a| ((a.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect();
    let mut w = Vec::with_capacity(44 + data.len());
    w.extend(b"RIFF");
    w.extend((36 + data.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes());
    w.extend(1u16.to_le_bytes());
    w.extend((SAMPLE_RATE as u32).to_le_bytes());
    w.extend((SAMPLE_RATE as u32 * 2).to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend((data.len() as u32).to_le_bytes());
    w.extend(data);
    w
}

#[must_use]
pub fn synthesize_samples(volume: f64, kind: &str, event: &str) -> Vec<f64> {
    let vol = volume.clamp(0.0, 1.0);
    let t = if SOUND_TYPES.contains(&kind) {
        kind
    } else {
        "sino"
    };
    if event == "tique" || event_notes(event).is_some() {
        event_samples(event, t, vol)
    } else {
        return_samples(t, vol)
    }
}

#[must_use]
pub fn generate_wav(volume: f64, kind: &str, event: &str) -> Vec<u8> {
    encode_wav(&synthesize_samples(volume, kind, event))
}

#[must_use]
pub fn slider_to_volume(v: f64) -> f64 {
    (v / 100.0).clamp(0.0, 1.0) * 0.6
}

#[derive(Clone, Debug)]
pub struct SoundSettings {
    pub groups: [bool; 4],
    pub kind: String,
    pub volume: f64,
    pub custom_file: String,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            groups: [false, true, true, false],
            kind: "sino".into(),
            volume: 37.0,
            custom_file: String::new(),
        }
    }
}

impl SoundSettings {
    #[must_use]
    pub fn from_json(cfg: &Map<String, Value>) -> Self {
        let d = Self::default();
        let b = |k: &str, def: bool| cfg.get(k).map_or(def, truthy);
        let s = |k: &str, def: &str| {
            cfg.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .unwrap_or(def)
                .to_string()
        };
        Self {
            groups: [
                b("som_volta", d.groups[0]),
                b("som_gravacao", d.groups[1]),
                b("som_reproducao", d.groups[2]),
                b("som_contagem", d.groups[3]),
            ],
            kind: s("som_tipo", "sino"),
            volume: cfg.get("som_volume").and_then(as_f64).unwrap_or(d.volume),
            custom_file: cfg
                .get("som_arquivo")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
        }
    }

    #[must_use]
    pub fn group_enabled(&self, event: &str) -> bool {
        let g = event_group(event);
        SOUND_GROUPS
            .iter()
            .position(|x| *x == g)
            .is_some_and(|i| self.groups[i])
    }

    #[must_use]
    pub fn wav_bytes(
        &self,
        event: &str,
        force: bool,
        custom_wav: Option<&[u8]>,
    ) -> Option<Vec<u8>> {
        if !(force || self.group_enabled(event)) {
            return None;
        }
        if self.kind == "arquivo"
            && event != "tique"
            && let Some(d) = custom_wav
            && d.len() <= 5_000_000
            && d.starts_with(b"RIFF")
            && d.get(8..12) == Some(b"WAVE")
        {
            return Some(d.to_vec());
        }
        Some(generate_wav(
            slider_to_volume(self.volume),
            &self.kind,
            event,
        ))
    }
}
