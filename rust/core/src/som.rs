//! Sons de aviso gerados em memória (mesmas notas e timbres do `autoclick/som.py`).
//! Aqui só se calcula o WAV e se decide se toca; quem toca de fato é o `win`.

use std::f64::consts::PI;

pub const TAXA: usize = 22050;
pub const TIPOS: [&str; 4] = ["sino", "gota", "marimba", "discreto"];
pub const EVENTOS: [&str; 6] = ["volta", "gravar_inicio", "gravar_fim", "repro_inicio", "repro_fim", "tique"];
pub const GRUPOS: [&str; 4] = ["volta", "gravacao", "reproducao", "contagem"];

pub fn grupo_do_evento(evento: &str) -> &'static str {
    match evento {
        "gravar_inicio" | "gravar_fim" => "gravacao",
        "repro_inicio" | "repro_fim" => "reproducao",
        "tique" => "contagem",
        _ => "volta",
    }
}

fn n_amostras(seg: f64) -> usize {
    (TAXA as f64 * seg) as usize
}

fn nota(freq: f64, seg: f64, volume: f64) -> Vec<f64> {
    (0..n_amostras(seg))
        .map(|i| {
            let t = i as f64 / TAXA as f64;
            let env = (t / 0.015).min(1.0) * (-t * 7.5).exp();
            let v = (2.0 * PI * freq * t).sin() + 0.25 * (2.0 * PI * freq * 2.0 * t).sin();
            volume * env * v / 1.25
        })
        .collect()
}

fn nota_suave(freq: f64, seg: f64, volume: f64, queda: f64, harm: f64) -> Vec<f64> {
    (0..n_amostras(seg))
        .map(|i| {
            let t = i as f64 / TAXA as f64;
            let env = (t / 0.012).min(1.0) * (-t * queda).exp();
            let v = (2.0 * PI * freq * t).sin() + harm * (2.0 * PI * freq * 2.0 * t).sin();
            volume * env * v / (1.0 + harm)
        })
        .collect()
}

fn silencio(seg: f64) -> Vec<f64> {
    vec![0.0; n_amostras(seg)]
}

fn amostras_volta(tipo: &str, volume: f64) -> Vec<f64> {
    match tipo {
        "gota" => {
            let mut fase = 0.0;
            (0..n_amostras(0.28))
                .map(|i| {
                    let t = i as f64 / TAXA as f64;
                    let f = 1300.0 * (-t * 9.0).exp() + 420.0;
                    fase += 2.0 * PI * f / TAXA as f64;
                    volume * (t / 0.008).min(1.0) * (-t * 11.0).exp() * fase.sin()
                })
                .collect()
        }
        "marimba" => [523.25, 659.25, 783.99].iter().flat_map(|&f| nota_suave(f, 0.17, volume, 14.0, 0.5)).collect(),
        "discreto" => nota_suave(740.0, 0.16, volume * 0.8, 20.0, 0.1),
        _ => {
            let mut o = nota(554.37, 0.20, volume);
            o.extend(silencio(0.04));
            o.extend(nota(880.0, 0.32, volume));
            o.extend(silencio(0.02));
            o
        }
    }
}

fn notas_do_evento(evento: &str) -> Option<&'static [f64]> {
    Some(match evento {
        "gravar_inicio" => &[392.00, 587.33],
        "gravar_fim" => &[587.33, 392.00],
        "repro_inicio" => &[523.25, 659.25, 783.99],
        "repro_fim" => &[783.99, 659.25, 523.25],
        _ => return None,
    })
}

fn amostras_evento(evento: &str, tipo: &str, volume: f64) -> Vec<f64> {
    if evento == "tique" {
        let mut tq = nota_suave(1000.0, 0.05, volume * 0.6, 45.0, 0.0);
        let fade = n_amostras(0.012);
        let n = tq.len();
        for k in 0..fade.min(n) {
            tq[n - 1 - k] *= k as f64 / fade as f64;
        }
        return tq;
    }
    let (queda, harm) = match tipo {
        "gota" => (16.0, 0.05),
        "marimba" => (14.0, 0.5),
        "discreto" => (20.0, 0.1),
        _ => (9.0, 0.25),
    };
    let notas = notas_do_evento(evento).unwrap_or(&[]);
    let dur = if notas.len() == 2 { 0.16 } else { 0.11 };
    let mut out = Vec::new();
    for &f in notas {
        out.extend(nota_suave(f, dur, volume, queda, harm));
        out.extend(silencio(0.02));
    }
    out
}

fn para_wav(amostras: &[f64]) -> Vec<u8> {
    let dados: Vec<u8> = amostras.iter().flat_map(|a| ((a.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
    let mut w = Vec::with_capacity(44 + dados.len());
    w.extend(b"RIFF");
    w.extend((36 + dados.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes()); // PCM
    w.extend(1u16.to_le_bytes()); // mono
    w.extend((TAXA as u32).to_le_bytes());
    w.extend((TAXA as u32 * 2).to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend((dados.len() as u32).to_le_bytes());
    w.extend(dados);
    w
}

/// Amostras (de -1 a 1) do evento no timbre escolhido. `volume` de 0 a 1.
pub fn amostras(volume: f64, tipo: &str, evento: &str) -> Vec<f64> {
    let vol = volume.clamp(0.0, 1.0);
    let t = if TIPOS.contains(&tipo) { tipo } else { "sino" };
    if evento == "tique" || notas_do_evento(evento).is_some() {
        amostras_evento(evento, t, vol)
    } else {
        amostras_volta(t, vol)
    }
}

/// WAV 16 bits mono do evento.
pub fn gerar_wav(volume: f64, tipo: &str, evento: &str) -> Vec<u8> {
    para_wav(&amostras(volume, tipo, evento))
}

/// Controle de 0 a 100 % → volume da onda (100 % = 0,6; o padrão 37 % ≈ 0,22).
pub fn volume_do_controle(v: f64) -> f64 {
    (v / 100.0).clamp(0.0, 1.0) * 0.6
}

/// Escolhas de som (lidas do `autoclick_gui.json`).
#[derive(Clone, Debug)]
pub struct Som {
    pub grupos: [bool; 4], // volta, gravacao, reproducao, contagem
    pub tipo: String,
    pub volume: f64, // 0 a 100 %
    pub arquivo: String,
}

impl Default for Som {
    /// Mesmos padrões do Python: gravação e reprodução ligadas; volta e contagem desligadas.
    fn default() -> Self {
        Som { grupos: [false, true, true, false], tipo: "sino".into(), volume: 37.0, arquivo: String::new() }
    }
}

impl Som {
    pub fn do_json(cfg: &serde_json::Map<String, serde_json::Value>) -> Self {
        use crate::config_gui::{booleano, livre, numero, texto};
        let p = Som::default();
        Som {
            grupos: [
                booleano(cfg, "som_volta", p.grupos[0]),
                booleano(cfg, "som_gravacao", p.grupos[1]),
                booleano(cfg, "som_reproducao", p.grupos[2]),
                booleano(cfg, "som_contagem", p.grupos[3]),
            ],
            tipo: texto(cfg, "som_tipo", "sino").to_string(),
            volume: numero(cfg, "som_volume", p.volume),
            arquivo: livre(cfg, "som_arquivo").to_string(),
        }
    }

    pub fn grupo_ligado(&self, evento: &str) -> bool {
        let g = grupo_do_evento(evento);
        GRUPOS.iter().position(|x| *x == g).is_some_and(|i| self.grupos[i])
    }

    /// WAV do evento, ou `None` se o grupo está desligado (e `forcar` é falso).
    pub fn wav(&self, evento: &str, forcar: bool) -> Option<Vec<u8>> {
        if !(forcar || self.grupo_ligado(evento)) {
            return None;
        }
        if self.tipo == "arquivo" && !self.arquivo.is_empty() && evento != "tique" {
            if let Ok(d) = std::fs::read(&self.arquivo) {
                if d.len() <= 5_000_000 && d.starts_with(b"RIFF") && d.get(8..12) == Some(b"WAVE") {
                    return Some(d);
                }
            } // arquivo sumiu ou não é WAV: cai no som gerado
        }
        Some(gerar_wav(volume_do_controle(self.volume), &self.tipo, evento))
    }
}
