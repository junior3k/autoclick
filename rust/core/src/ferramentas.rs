//! Ferramentas de apoio (lógica pura): analisar um recorte, recomendar a queda de saturação do cinza e
//! converter um clique na foto em `destino` do `botoes.json`. Mesmas regras do `ferramentas.py` do Python.

use crate::png::Img;
use crate::regras::{Ancora, Regiao};
use crate::visao::{cinza, detectar_imagens, ConfigEscala};
use serde_json::{json, Map, Value};

#[derive(Clone, Debug, Default)]
pub struct Analise {
    pub avisos: Vec<String>,
    /// Quantos lugares da foto casam com o recorte (1 = único, bom).
    pub ocorrencias: usize,
    pub certeza: f64,
}

/// Quantos lugares distintos da foto casam com o recorte, e a melhor certeza.
pub fn contar_ocorrencias(foto: &Img, recorte: &Img, limiar: f64) -> (usize, f64) {
    if recorte.w == 0 || recorte.h == 0 || recorte.w > foto.w || recorte.h > foto.h {
        return (0, 0.0);
    }
    let tpl = [("recorte".to_string(), recorte.clone())];
    let mut cfg = ConfigEscala::default();
    let fortes = detectar_imagens(foto.clone(), &tpl, limiar, &mut cfg, 0.0);
    if !fortes.is_empty() {
        let melhor = fortes.iter().map(|h| h.score).fold(0.0, f64::max);
        return (fortes.len(), melhor);
    }
    let fracos = detectar_imagens(foto.clone(), &tpl, 0.3, &mut cfg, 0.0);
    (0, fracos.iter().map(|h| h.score).fold(0.0, f64::max))
}

/// Desvio padrão do cinza (população, como o `numpy`).
fn desvio_do_cinza(img: &Img) -> f64 {
    let g = cinza(img);
    let n = g.v.len().max(1) as f64;
    let m = g.v.iter().map(|&x| f64::from(x)).sum::<f64>() / n;
    (g.v.iter().map(|&x| (f64::from(x) - m).powi(2)).sum::<f64>() / n).sqrt()
}

/// Recorta `(x, y, w, h)` da foto e confere se o recorte presta. Devolve (recorte, análise).
pub fn analisar_recorte(foto: &Img, rect: (i64, i64, i64, i64)) -> (Img, Analise) {
    let (x, y, w, h) = rect;
    let (x, y) = (x.max(0) as usize, y.max(0) as usize);
    let recorte = foto.recorte(x, y, w.max(0) as usize, h.max(0) as usize);
    let mut a = Analise::default();
    if recorte.w == 0 || recorte.h == 0 {
        a.avisos.push("a seleção está vazia.".into());
        return (recorte, a);
    }
    if recorte.w < 12 || recorte.h < 12 {
        a.avisos.push(format!("recorte muito pequeno ({}x{}px): pode casar com qualquer coisa.", recorte.w, recorte.h));
    }
    if (recorte.w * recorte.h) as f64 > 0.25 * (foto.w * foto.h) as f64 {
        a.avisos.push("recorte muito grande (mais de 25% da tela): prefira só o botão.".into());
    }
    if desvio_do_cinza(&recorte) < 8.0 {
        a.avisos.push("recorte quase de uma cor só (sem textura): o reconhecimento será instável. Inclua o texto/ícone ou a borda do botão.".into());
    }
    let (n, certeza) = contar_ocorrencias(foto, &recorte, 0.9);
    a.ocorrencias = n;
    a.certeza = certeza;
    if n == 0 {
        a.avisos.push("o recorte não casou nem com a própria tela (confira a seleção).".into());
    } else if n > 1 {
        a.avisos.push(format!("o recorte aparece {n}x na tela: é ambíguo. Se forem cartas/botões parecidos, use \"escolha\" no json; senão recorte de novo incluindo algo único."));
    }
    (recorte, a)
}

fn arred2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Valor para `queda_saturacao` (cinza = saturação <= normal × valor), com avisos. `None` se não dá para calibrar.
pub fn recomendar_queda(normal: f64, cinza: f64, hover: Option<f64>) -> (Option<f64>, Vec<String>) {
    let mut avisos = vec![];
    if normal < 15.0 {
        return (None, vec![format!("o botão normal quase não tem cor (saturação {normal:.0}): a confirmação por cinza não funciona nele; use \"confirmar_cinza\": false.")]);
    }
    let r_cinza = cinza / normal;
    if r_cinza > 0.85 {
        return (None, vec![format!("o estado cinza ({cinza:.0}) é quase igual ao normal ({normal:.0}): não dá para distinguir. O botão realmente ficou cinza?")]);
    }
    let mut limite = match hover {
        None => r_cinza + 0.5 * (1.0 - r_cinza),
        Some(h) => (r_cinza + (h / normal).max(r_cinza)) / 2.0,
    };
    if let Some(h) = hover {
        if h / normal <= r_cinza + 0.08 {
            avisos.push(format!("o hover ({h:.0}) fica muito perto do cinza ({cinza:.0}): risco de confundir; confirme no jogo."));
        }
    }
    limite = arred2(limite.clamp(0.05, 0.9));
    if r_cinza >= limite {
        limite = arred2((r_cinza + 0.1).min(0.95));
    }
    (Some(limite), avisos)
}

/// Converte um ponto da foto em `destino` do json: âncora (com `offset`), fração da janela ou posição fixa.
/// `origem` = canto da foto na tela; `ancora` = (nome, dados da âncora).
pub fn calcular_destino(ponto: (i64, i64), origem: (i64, i64), janela: Option<Regiao>, ancora: Option<(&str, Ancora)>) -> Value {
    let (sx, sy) = ((origem.0 + ponto.0) as f64, (origem.1 + ponto.1) as f64);
    if let Some((nome, a)) = ancora {
        return json!({"ancora": nome, "offset": [((sx - a.0) / a.2).round() as i64, ((sy - a.1) / a.3).round() as i64]});
    }
    if let Some(j) = janela.filter(|j| j.2 > 0 && j.3 > 0) {
        let f = |v: f64| ((v * 10000.0).round() / 10000.0).clamp(0.0, 1.0);
        return json!({"janela": [f((sx - j.0 as f64) / j.2 as f64), f((sy - j.1 as f64) / j.3 as f64)]});
    }
    json!([sx.round() as i64, sy.round() as i64])
}

fn regra_mut<'a>(dados: &'a mut Map<String, Value>, nome: &str, acao: &str) -> &'a mut Map<String, Value> {
    if !dados.get(nome).is_some_and(Value::is_object) {
        dados.insert(nome.to_string(), json!({"acao": acao}));
    }
    dados.get_mut(nome).and_then(Value::as_object_mut).expect("acabou de ser criada")
}

/// Põe o destino na regra (criando-a como "arrastar" se não existir).
pub fn gravar_destino(dados: &mut Map<String, Value>, nome: &str, destino: Value) {
    let r = regra_mut(dados, nome, "arrastar");
    r.insert("acao".into(), json!("arrastar"));
    r.insert("destino".into(), destino);
}

/// Põe `queda_saturacao` na regra (criando-a como "clicar" se não existir).
pub fn gravar_queda(dados: &mut Map<String, Value>, nome: &str, valor: f64) {
    regra_mut(dados, nome, "clicar").insert("queda_saturacao".into(), json!(valor));
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Foto de ruído repetível (xorshift).
    fn ruido(w: usize, h: usize, semente: u32) -> Img {
        let mut s = semente;
        let mut i = Img::nova(w, h);
        for b in &mut i.bgr {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            *b = (s >> 8) as u8;
        }
        i
    }

    #[test]
    fn recorte_unico_e_bom() {
        let f = ruido(160, 100, 7);
        let (r, a) = analisar_recorte(&f, (30, 20, 40, 30));
        assert_eq!((r.w, r.h), (40, 30));
        assert_eq!(a.ocorrencias, 1, "{a:?}");
        assert!(a.certeza > 0.95);
        assert!(a.avisos.is_empty(), "{:?}", a.avisos);
    }

    #[test]
    fn recorte_que_aparece_duas_vezes_e_ambiguo() {
        let mut f = ruido(200, 80, 3);
        let base = f.recorte(10, 10, 30, 30);
        for y in 0..30 {
            for x in 0..30 {
                f.definir(120 + x, 20 + y, base.pixel(x, y));
            }
        }
        let (_, a) = analisar_recorte(&f, (10, 10, 30, 30));
        assert_eq!(a.ocorrencias, 2);
        assert!(a.avisos.iter().any(|m| m.contains("ambíguo")));
    }

    #[test]
    fn recorte_vazio_pequeno_grande_e_liso() {
        let f = ruido(100, 80, 5);
        assert!(analisar_recorte(&f, (10, 10, 0, 0)).1.avisos[0].contains("vazia"));
        assert!(analisar_recorte(&f, (10, 10, 8, 8)).1.avisos.iter().any(|m| m.contains("muito pequeno")));
        assert!(analisar_recorte(&f, (0, 0, 90, 70)).1.avisos.iter().any(|m| m.contains("muito grande")));
        let mut liso = Img::nova(100, 80);
        liso.bgr.fill(120);
        assert!(analisar_recorte(&liso, (10, 10, 30, 30)).1.avisos.iter().any(|m| m.contains("uma cor só")));
    }

    #[test]
    fn queda_recomendada() {
        // normal 100, cinza 20: razão 0,2; sem hover o limite fica no meio do caminho (0,6).
        let (v, av) = recomendar_queda(100.0, 20.0, None);
        assert_eq!(v, Some(0.6));
        assert!(av.is_empty());
        // com hover 60: (0,2 + 0,6) / 2 = 0,4
        assert_eq!(recomendar_queda(100.0, 20.0, Some(60.0)).0, Some(0.4));
        // hover perto do cinza avisa
        let (_, av) = recomendar_queda(100.0, 20.0, Some(25.0));
        assert!(av[0].contains("hover"));
        // sem cor, cinza igual ao normal: não calibra
        assert_eq!(recomendar_queda(10.0, 2.0, None).0, None);
        assert_eq!(recomendar_queda(100.0, 95.0, None).0, None);
    }

    #[test]
    fn destinos() {
        // âncora no centro (500, 300), escala 2: ponto na tela (540, 280) → offset (20, -10)
        let d = calcular_destino((40, 80), (500, 200), None, Some(("ref", (500.0, 300.0, 2.0, 2.0, 0.0))));
        assert_eq!(d, json!({"ancora": "ref", "offset": [20, -10]}));
        // janela 1000x500 em (100, 50): ponto (400, 300) na foto com origem (100, 50) → tela (500, 350) → (0.4, 0.6)
        let d = calcular_destino((400, 300), (100, 50), Some((100, 50, 1000, 500)), None);
        assert_eq!(d, json!({"janela": [0.4, 0.6]}));
        // fora da janela: limita a 0..1
        assert_eq!(calcular_destino((5000, -10), (100, 50), Some((100, 50, 1000, 500)), None), json!({"janela": [1.0, 0.0]}));
        // sem nada: posição fixa
        assert_eq!(calcular_destino((10, 20), (3, 4), None, None), json!([13, 24]));
    }

    #[test]
    fn grava_nas_regras() {
        let mut d = Map::new();
        gravar_destino(&mut d, "torre", json!([1, 2]));
        assert_eq!(d["torre"], json!({"acao": "arrastar", "destino": [1, 2]}));
        d.insert("ok".into(), json!({"acao": "clicar", "vezes": 2}));
        gravar_queda(&mut d, "ok", 0.45);
        assert_eq!(d["ok"], json!({"acao": "clicar", "vezes": 2, "queda_saturacao": 0.45}));
        gravar_queda(&mut d, "novo", 0.5);
        assert_eq!(d["novo"], json!({"acao": "clicar", "queda_saturacao": 0.5}));
    }
}
