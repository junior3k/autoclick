//! Robustez do modo Automático: relatório final, aviso externo (webhook/Telegram) e vigia de tela parada.
//! Mesmas regras do `robustez.py`/`avisos.py` do Autoclick em Python. Só lógica pura: o envio fica no `win`.

use crate::png::Img;
use crate::py::fmt_g;
use serde_json::{json, Value};
use std::collections::BTreeMap;

// ------------------------------------------------------------------ //
// Relatório final
// ------------------------------------------------------------------ //

/// Tudo o que o relatório de uma sessão mostra.
#[derive(Clone, Debug, Default)]
pub struct Relatorio {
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

fn arred1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

impl Relatorio {
    /// Mesmas chaves do `resumo()` do Python, mais `motivo` (por que a sessão terminou).
    pub fn json(&self) -> Value {
        json!({
            "inicio": self.inicio,
            "duracao_seg": arred1(self.duracao),
            "pausado_seg": arred1(self.pausado),
            "partidas": self.partidas,
            "total_acoes": self.total_acoes,
            "cliques": self.cliques,
            "arrastos": self.arrastos,
            "falhas": self.falhas,
            "avisos": self.avisos,
            "motivo": self.motivo,
        })
    }

    /// Texto legível (igual ao do Python, com o motivo do fim).
    pub fn texto(&self) -> String {
        let mut l = vec![
            "Resumo da sessão".to_string(),
            format!("  início: {}", self.inicio),
            format!("  duração: {}s (pausado: {}s)", fmt_g(arred1(self.duracao)), fmt_g(arred1(self.pausado))),
            format!("  partidas: {} | ações: {}", self.partidas, self.total_acoes),
        ];
        for (titulo, d) in [("cliques", &self.cliques), ("arrastos", &self.arrastos), ("falhas", &self.falhas)] {
            if !d.is_empty() {
                l.push(format!("  {titulo}: {}", d.iter().map(|(k, n)| format!("{k}={n}")).collect::<Vec<_>>().join(", ")));
            }
        }
        if !self.avisos.is_empty() {
            l.push(format!("  avisos ({}):", self.avisos.len()));
            let ini = self.avisos.len().saturating_sub(10);
            l.extend(self.avisos[ini..].iter().map(|a| format!("    - {a}")));
        }
        if !self.motivo.is_empty() {
            l.push(format!("  terminou: {}", self.motivo));
        }
        l.join("\n")
    }

    /// Conteúdo do arquivo: JSON se o nome termina em `.json`; senão texto legível.
    pub fn conteudo(&self, caminho: &str) -> String {
        if caminho.to_lowercase().ends_with(".json") {
            serde_json::to_string_pretty(&self.json()).unwrap_or_default()
        } else {
            format!("# Relatório do autoclick\n\n```\n{}\n```\n", self.texto())
        }
    }
}

// ------------------------------------------------------------------ //
// Webhook
// ------------------------------------------------------------------ //

/// O pedido HTTP a fazer: endereço e corpo JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct PedidoWebhook {
    pub url: String,
    pub corpo: String,
}

/// Monta o pedido para Discord/URL (`{"content","text"}`) ou `telegram:TOKEN@CHAT_ID`.
pub fn pedido_webhook(destino: &str, titulo: &str, texto: &str) -> Result<PedidoWebhook, String> {
    let destino = destino.trim();
    if destino.is_empty() {
        return Err("nenhum webhook configurado".into());
    }
    let msg = format!("{titulo}\n{texto}");
    let baixo = destino.to_lowercase();
    if baixo.starts_with("telegram:") {
        let resto = &destino["telegram:".len()..];
        let (token, chat) = resto.split_once('@').unwrap_or((resto, ""));
        if token.is_empty() || chat.is_empty() {
            return Err("formato do Telegram: telegram:TOKEN@CHAT_ID".into());
        }
        Ok(PedidoWebhook { url: format!("https://api.telegram.org/bot{token}/sendMessage"), corpo: json!({"chat_id": chat, "text": msg}).to_string() })
    } else if baixo.starts_with("http://") || baixo.starts_with("https://") {
        let curto: String = msg.chars().take(1900).collect();
        Ok(PedidoWebhook { url: destino.to_string(), corpo: json!({"content": curto, "text": msg}).to_string() })
    } else {
        Err("use uma URL http(s) ou telegram:TOKEN@CHAT_ID".into())
    }
}

/// Tira de uma mensagem de erro qualquer pedaço do destino (a URL tem o segredo do webhook).
pub fn sem_segredo(msg: &str, destino: &str) -> String {
    let mut m = msg.to_string();
    let d = destino.trim();
    if !d.is_empty() {
        m = m.replace(d, "(webhook)");
    }
    if let Some(r) = d.strip_prefix("telegram:").or_else(|| d.strip_prefix("TELEGRAM:")) {
        let token = r.split('@').next().unwrap_or("");
        if !token.is_empty() {
            m = m.replace(token, "(token)");
        }
    }
    m
}

// ------------------------------------------------------------------ //
// Tela parada
// ------------------------------------------------------------------ //

/// Quadro bem pequeno (1 pixel a cada 24) para comparar telas sem gastar CPU.
pub fn reduzir(img: &Img) -> Img {
    let (w, h) = (img.w.div_ceil(24), img.h.div_ceil(24));
    let mut bgr = Vec::with_capacity(w * h * 3);
    for y in (0..img.h).step_by(24) {
        for x in (0..img.w).step_by(24) {
            let i = (y * img.w + x) * 3;
            bgr.extend_from_slice(&img.bgr[i..i + 3]);
        }
    }
    Img { w, h, bgr }
}

/// Diferença média absoluta (0 a 255) entre dois quadros do mesmo tamanho.
pub fn diferenca_media(a: &Img, b: &Img) -> f64 {
    if a.bgr.is_empty() || a.bgr.len() != b.bgr.len() {
        return f64::MAX;
    }
    let soma: u64 = a.bgr.iter().zip(&b.bgr).map(|(x, y)| u64::from(x.abs_diff(*y))).sum();
    soma as f64 / a.bgr.len() as f64
}

/// Vigia de tela parada: compara quadros de tempos em tempos.
#[derive(Clone, Debug)]
pub struct VigiaTela {
    pub segundos: f64,
    pub limiar: f64,
    /// Segundos entre uma comparação e outra.
    pub intervalo: f64,
    anterior: Option<Img>,
    parado_desde: Option<f64>,
    avisou: bool,
    ultima: Option<f64>,
}

impl VigiaTela {
    pub fn nova(segundos: f64) -> Self {
        VigiaTela { segundos, limiar: 1.0, intervalo: 2.0, anterior: None, parado_desde: None, avisou: false, ultima: None }
    }

    /// Esquece o que viu (depois de uma pausa, por exemplo).
    pub fn recomecar(&mut self) {
        self.anterior = None;
        self.parado_desde = None;
        self.avisou = false;
        self.ultima = None;
    }

    /// Olha o quadro atual. `true` = a tela está parada há `segundos` (avisa uma vez por período parado).
    pub fn olhar(&mut self, img: &Img, agora: f64) -> bool {
        if self.segundos <= 0.0 {
            return false;
        }
        if self.ultima.is_some_and(|u| agora - u < self.intervalo) {
            return false;
        }
        self.ultima = Some(agora);
        let atual = reduzir(img);
        let parou = self.anterior.as_ref().is_some_and(|a| a.w == atual.w && a.h == atual.h && diferenca_media(a, &atual) <= self.limiar);
        self.anterior = Some(atual);
        if !parou {
            self.parado_desde = None;
            self.avisou = false;
            return false;
        }
        let desde = *self.parado_desde.get_or_insert(agora);
        if !self.avisou && agora - desde >= self.segundos {
            self.avisou = true;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cor(v: u8) -> Img {
        Img { w: 100, h: 60, bgr: vec![v; 100 * 60 * 3] }
    }

    #[test]
    fn webhook_discord() {
        let p = pedido_webhook("https://discord.com/api/webhooks/1/x", "T", "texto").unwrap();
        assert_eq!(p.url, "https://discord.com/api/webhooks/1/x");
        let v: Value = serde_json::from_str(&p.corpo).unwrap();
        assert_eq!(v["content"], "T\ntexto");
        assert_eq!(v["text"], "T\ntexto");
    }

    #[test]
    fn webhook_corta_em_1900_caracteres() {
        let longo = "é".repeat(3000);
        let p = pedido_webhook("http://x.y/z", "T", &longo).unwrap();
        let v: Value = serde_json::from_str(&p.corpo).unwrap();
        assert_eq!(v["content"].as_str().unwrap().chars().count(), 1900);
    }

    #[test]
    fn webhook_telegram() {
        let p = pedido_webhook("telegram:123:ABC@-99", "T", "x").unwrap();
        assert_eq!(p.url, "https://api.telegram.org/bot123:ABC/sendMessage");
        let v: Value = serde_json::from_str(&p.corpo).unwrap();
        assert_eq!(v["chat_id"], "-99");
    }

    #[test]
    fn webhook_invalidos() {
        assert!(pedido_webhook("", "a", "b").is_err());
        assert!(pedido_webhook("telegram:so_token", "a", "b").is_err());
        assert!(pedido_webhook("ftp://x", "a", "b").is_err());
    }

    #[test]
    fn segredo_some_da_mensagem() {
        let m = sem_segredo("falhou https://x.com/segredo ok", "https://x.com/segredo");
        assert!(!m.contains("segredo"));
        let m = sem_segredo("erro em bot123:ABC", "telegram:123:ABC@5");
        assert!(!m.contains("123:ABC"));
    }

    #[test]
    fn relatorio_texto_e_json() {
        let mut r = Relatorio { inicio: "2026-01-01T10:00:00".into(), duracao: 61.26, partidas: 2, total_acoes: 3, motivo: "concluído".into(), ..Default::default() };
        r.cliques.insert("ok".into(), 3);
        r.avisos.push("12:00 algo".into());
        let t = r.texto();
        assert!(t.contains("duração: 61.3s (pausado: 0s)"));
        assert!(t.contains("cliques: ok=3"));
        assert!(t.contains("avisos (1):"));
        assert!(t.contains("terminou: concluído"));
        assert!(r.conteudo("a.txt").starts_with("# Relatório do autoclick"));
        let j: Value = serde_json::from_str(&r.conteudo("A.JSON")).unwrap();
        assert_eq!(j["total_acoes"], 3);
        assert_eq!(j["duracao_seg"], 61.3);
        assert_eq!(j["cliques"]["ok"], 3);
    }

    #[test]
    fn tela_parada_avisa_uma_vez() {
        let mut v = VigiaTela::nova(10.0);
        let img = cor(50);
        let mut avisos = 0;
        for i in 0..20 {
            if v.olhar(&img, i as f64 * 2.0) {
                avisos += 1;
            }
        }
        assert_eq!(avisos, 1);
    }

    #[test]
    fn tela_que_muda_nao_avisa_e_rearma() {
        let mut v = VigiaTela::nova(6.0);
        for i in 0..10 {
            assert!(!v.olhar(&cor(if i % 2 == 0 { 20 } else { 200 }), i as f64 * 2.0));
        }
        // parou: avisa; mexeu: rearma; parou de novo: avisa outra vez
        let img = cor(90);
        let disparos: Vec<bool> = (0..6).map(|i| v.olhar(&img, 100.0 + i as f64 * 2.0)).collect();
        assert_eq!(disparos.iter().filter(|d| **d).count(), 1);
        assert!(!v.olhar(&cor(5), 120.0));
        let outra: Vec<bool> = (0..6).map(|i| v.olhar(&cor(150), 130.0 + i as f64 * 2.0)).collect();
        assert_eq!(outra.iter().filter(|d| **d).count(), 1);
    }

    #[test]
    fn desligada_e_intervalo() {
        let mut v = VigiaTela::nova(0.0);
        assert!(!v.olhar(&cor(1), 0.0) && !v.olhar(&cor(1), 1000.0));
        let mut v = VigiaTela::nova(2.0);
        v.olhar(&cor(1), 0.0);
        assert!(!v.olhar(&cor(1), 1.0)); // ainda não deu o intervalo
        assert!(v.olhar(&cor(1), 2.0 + 0.0) || v.olhar(&cor(1), 4.0));
    }

    #[test]
    fn quadro_reduzido() {
        let r = reduzir(&cor(7));
        assert_eq!((r.w, r.h), (5, 3));
        assert_eq!(diferenca_media(&r, &r), 0.0);
        assert!(diferenca_media(&r, &reduzir(&cor(9))) > 1.9);
    }
}
