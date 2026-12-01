//! Visão: achar os recortes (PNG dos botões) dentro de uma captura de tela, em várias escalas.
//! Mesma ideia do `deteccao.py` do Autoclick em Python (casamento por correlação normalizada, busca grossa
//! em cinza e reduzida, depois conferência fina em cor), escrita sem bibliotecas. Lógica pura: não captura a tela.

#![allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]

use crate::png::Img;
use std::thread;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub rotulo: String,
    pub score: f64,
    pub escala: f64,
}

impl Hit {
    pub fn centro(&self) -> (i64, i64) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

/// Remove acertos repetidos do mesmo lugar (fica o de maior pontuação).
pub fn dedupe(hits: Vec<Hit>, dist: i64) -> Vec<Hit> {
    let mut ordem = hits;
    ordem.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut saida: Vec<Hit> = Vec::new();
    for h in ordem {
        let (cx, cy) = h.centro();
        if saida.iter().all(|o| {
            let (ox, oy) = o.centro();
            (cx - ox).abs() > dist || (cy - oy).abs() > dist
        }) {
            saida.push(h);
        }
    }
    saida
}

// --------------------------------------------------------------------------- //
// Planos de cor
// --------------------------------------------------------------------------- //
#[derive(Clone)]
pub struct Plano {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

impl Plano {
    fn nova(w: usize, h: usize) -> Plano {
        Plano { w, h, v: vec![0.0; w * h] }
    }
}

/// Três planos B, G, R.
pub fn planos(img: &Img) -> Vec<Plano> {
    let mut p = vec![Plano::nova(img.w, img.h), Plano::nova(img.w, img.h), Plano::nova(img.w, img.h)];
    for (i, px) in img.bgr.chunks_exact(3).enumerate() {
        for c in 0..3 {
            p[c].v[i] = f32::from(px[c]);
        }
    }
    p
}

/// Cinza como o OpenCV (inteiros de 14 bits).
pub fn cinza(img: &Img) -> Plano {
    let mut g = Plano::nova(img.w, img.h);
    for (i, px) in img.bgr.chunks_exact(3).enumerate() {
        let v = (u32::from(px[0]) * 1868 + u32::from(px[1]) * 9617 + u32::from(px[2]) * 4899 + 8192) >> 14;
        g.v[i] = v as f32;
    }
    g
}

fn round_par(x: f64) -> usize {
    x.round_ties_even().max(0.0) as usize
}

/// Reduz um plano pela média das áreas (como `INTER_AREA`), ou amplia com interpolação bilinear.
fn redimensionar_plano(p: &Plano, w2: usize, h2: usize) -> Plano {
    let (w2, h2) = (w2.max(1), h2.max(1));
    let mut o = Plano::nova(w2, h2);
    let (fx, fy) = (p.w as f64 / w2 as f64, p.h as f64 / h2 as f64);
    if fx >= 1.0 && fy >= 1.0 {
        for y in 0..h2 {
            let (y0, y1) = (y as f64 * fy, (y + 1) as f64 * fy);
            for x in 0..w2 {
                let (x0, x1) = (x as f64 * fx, (x + 1) as f64 * fx);
                let (mut soma, mut peso) = (0.0f64, 0.0f64);
                let mut j = y0.floor() as usize;
                while (j as f64) < y1 && j < p.h {
                    let wy = (y1.min((j + 1) as f64) - y0.max(j as f64)).max(0.0);
                    let mut i = x0.floor() as usize;
                    while (i as f64) < x1 && i < p.w {
                        let wx = (x1.min((i + 1) as f64) - x0.max(i as f64)).max(0.0);
                        soma += f64::from(p.v[j * p.w + i]) * wx * wy;
                        peso += wx * wy;
                        i += 1;
                    }
                    j += 1;
                }
                o.v[y * w2 + x] = if peso > 0.0 { (soma / peso).round() as f32 } else { 0.0 };
            }
        }
    } else {
        for y in 0..h2 {
            let sy = ((y as f64 + 0.5) * fy - 0.5).clamp(0.0, (p.h - 1) as f64);
            let (j0, ty) = (sy.floor() as usize, sy.fract());
            let j1 = (j0 + 1).min(p.h - 1);
            for x in 0..w2 {
                let sx = ((x as f64 + 0.5) * fx - 0.5).clamp(0.0, (p.w - 1) as f64);
                let (i0, tx) = (sx.floor() as usize, sx.fract());
                let i1 = (i0 + 1).min(p.w - 1);
                let a = f64::from(p.v[j0 * p.w + i0]) * (1.0 - tx) + f64::from(p.v[j0 * p.w + i1]) * tx;
                let b = f64::from(p.v[j1 * p.w + i0]) * (1.0 - tx) + f64::from(p.v[j1 * p.w + i1]) * tx;
                o.v[y * w2 + x] = (a * (1.0 - ty) + b * ty).round() as f32;
            }
        }
    }
    o
}

pub fn redimensionar_img(img: &Img, escala: f64) -> Option<Img> {
    if (escala - 1.0).abs() < 0.005 {
        return Some(img.clone());
    }
    let (w, h) = (round_par(img.w as f64 * escala), round_par(img.h as f64 * escala));
    if w < 8 || h < 8 {
        return None;
    }
    let ps: Vec<Plano> = planos(img).iter().map(|p| redimensionar_plano(p, w, h)).collect();
    let mut o = Img::nova(w, h);
    for i in 0..w * h {
        for (c, plano) in ps.iter().enumerate() {
            o.bgr[i * 3 + c] = plano.v[i].clamp(0.0, 255.0) as u8;
        }
    }
    Some(o)
}

// --------------------------------------------------------------------------- //
// Correlação normalizada (TM_CCOEFF_NORMED)
// --------------------------------------------------------------------------- //
pub struct Mapa {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

fn soma_integral(p: &Plano, quadrado: bool) -> Vec<f64> {
    let (w, h) = (p.w + 1, p.h + 1);
    let mut s = vec![0.0f64; w * h];
    for y in 0..p.h {
        let mut linha = 0.0;
        for x in 0..p.w {
            let v = f64::from(p.v[y * p.w + x]);
            linha += if quadrado { v * v } else { v };
            s[(y + 1) * w + x + 1] = s[y * w + x + 1] + linha;
        }
    }
    s
}

fn produto(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0.0f32; 8];
    let (ca, cb) = (a.chunks_exact(8), b.chunks_exact(8));
    let (ra, rb) = (ca.remainder(), cb.remainder());
    for (x, y) in ca.zip(cb) {
        for k in 0..8 {
            acc[k] += x[k] * y[k];
        }
    }
    let mut s: f32 = acc.iter().sum();
    for (x, y) in ra.iter().zip(rb) {
        s += x * y;
    }
    s
}

/// Mapa de correlação do recorte `t` (1 ou 3 planos) sobre a cena `base` (mesma quantidade de planos).
/// Igual ao `cv2.matchTemplate(..., TM_CCOEFF_NORMED)`: soma dos canais, cada um sem a sua média.
pub fn correlacao(base: &[Plano], t: &[Plano]) -> Option<Mapa> {
    let (bw, bh, tw, th) = (base[0].w, base[0].h, t[0].w, t[0].h);
    if tw > bw || th > bh || tw == 0 || th == 0 {
        return None;
    }
    let (mw, mh) = (bw - tw + 1, bh - th + 1);
    let n = (tw * th) as f64;
    // recorte sem a média, e a sua norma
    let mut t0: Vec<Plano> = Vec::new();
    let mut norma2 = 0.0f64;
    for p in t {
        let m = p.v.iter().map(|&x| f64::from(x)).sum::<f64>() / n;
        let q = Plano { w: tw, h: th, v: p.v.iter().map(|&x| (f64::from(x) - m) as f32).collect() };
        norma2 += q.v.iter().map(|&x| f64::from(x) * f64::from(x)).sum::<f64>();
        t0.push(q);
    }
    let mut saida = Mapa { w: mw, h: mh, v: vec![0.0; mw * mh] };
    if norma2 < 1e-9 {
        return Some(saida);
    }
    let norma = norma2.sqrt();
    let (s1, s2): (Vec<Vec<f64>>, Vec<Vec<f64>>) = (base.iter().map(|p| soma_integral(p, false)).collect(), base.iter().map(|p| soma_integral(p, true)).collect());
    let iw = bw + 1;
    let fila = |y: usize, linha: &mut [f32]| {
        for (x, out) in linha.iter_mut().enumerate() {
            let mut num = 0.0f64;
            let mut var = 0.0f64;
            for c in 0..base.len() {
                let mut dot = 0.0f32;
                for j in 0..th {
                    let a = &t0[c].v[j * tw..(j + 1) * tw];
                    let o = (y + j) * bw + x;
                    dot += produto(a, &base[c].v[o..o + tw]);
                }
                num += f64::from(dot);
                let somar = |s: &Vec<f64>| s[(y + th) * iw + x + tw] - s[y * iw + x + tw] - s[(y + th) * iw + x] + s[y * iw + x];
                let (a1, a2) = (somar(&s1[c]), somar(&s2[c]));
                var += a2 - a1 * a1 / n;
            }
            let den = norma * var.max(0.0).sqrt();
            *out = if den > 1e-6 { (num / den) as f32 } else { 0.0 };
        }
    };
    let fios = thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    if fios <= 1 || mh < 16 {
        for (y, linha) in saida.v.chunks_mut(mw).enumerate() {
            fila(y, linha);
        }
    } else {
        let por = mh.div_ceil(fios);
        thread::scope(|s| {
            for (k, bloco) in saida.v.chunks_mut(por * mw).enumerate() {
                let fila = &fila;
                s.spawn(move || {
                    for (i, linha) in bloco.chunks_mut(mw).enumerate() {
                        fila(k * por + i, linha);
                    }
                });
            }
        });
    }
    for v in &mut saida.v {
        if !v.is_finite() {
            *v = 0.0;
        }
    }
    Some(saida)
}

// --------------------------------------------------------------------------- //
// Cena e detecção
// --------------------------------------------------------------------------- //
/// A captura com as versões em cinza (inteira, meia e quarta resolução), calculadas só quando precisa.
pub struct Cena {
    pub img: Img,
    cor: Vec<Plano>,
    cinza: Plano,
    reduzidas: std::cell::RefCell<Vec<Option<std::rc::Rc<Plano>>>>,
}

impl Cena {
    pub fn nova(img: Img) -> Cena {
        let cinza = cinza(&img);
        let cor = planos(&img);
        Cena { img, cor, cinza, reduzidas: std::cell::RefCell::new(vec![None, None]) }
    }
    /// Cinza na resolução `1/fator` (fator 2 ou 4).
    fn cinza_reduzida(&self, fator: usize) -> std::rc::Rc<Plano> {
        let i = usize::from(fator == 4);
        if let Some(p) = &self.reduzidas.borrow()[i] {
            return p.clone();
        }
        let p = std::rc::Rc::new(redimensionar_plano(&self.cinza, round_par(self.cinza.w as f64 / fator as f64), round_par(self.cinza.h as f64 / fator as f64)));
        self.reduzidas.borrow_mut()[i] = Some(p.clone());
        p
    }
}

fn limiar_grosso(confianca: f64) -> f64 {
    (confianca - 0.2).max(0.5)
}

/// Mapa grosso (cinza e reduzido) do recorte sobre a cena; devolve também o fator de redução (1, 2 ou 4).
fn resp_grossa(cena: &Cena, t: &Img) -> Option<(Mapa, usize)> {
    let (th, tw) = (t.h, t.w);
    if th > cena.img.h || tw > cena.img.w {
        return None;
    }
    let menor = th.min(tw);
    let maior = cena.img.h.max(cena.img.w);
    let fator = if menor >= 40 && maior >= 800 { 4 } else if menor >= 20 && maior >= 600 { 2 } else { 1 };
    let tg = cinza(t);
    let (base, tg) = if fator == 1 {
        (None, tg)
    } else {
        (Some(cena.cinza_reduzida(fator)), redimensionar_plano(&tg, round_par(tw as f64 / fator as f64), round_par(th as f64 / fator as f64)))
    };
    let (bw, bh) = base.as_ref().map_or((cena.cinza.w, cena.cinza.h), |b| (b.w, b.h));
    if tg.h > bh || tg.w > bw || tg.h.min(tg.w) < 4 {
        return None;
    }
    let m = match &base {
        Some(b) => correlacao(std::slice::from_ref(&**b), std::slice::from_ref(&tg))?,
        None => correlacao(std::slice::from_ref(&cena.cinza), std::slice::from_ref(&tg))?,
    };
    Some((m, fator))
}

fn casar(cena: &Cena, tpl: &Img, rotulo: &str, escala: f64, confianca: f64) -> Vec<Hit> {
    let Some(t) = redimensionar_img(tpl, escala) else { return Vec::new() };
    let Some((res, fator)) = resp_grossa(cena, &t) else { return Vec::new() };
    let (th, tw) = (t.h as i64, t.w as i64);
    let corte = limiar_grosso(confianca) as f32 - if fator == 4 { 0.05 } else { 0.0 };
    let mut cand: Vec<(f32, usize)> = res.v.iter().enumerate().filter(|(_, &v)| v >= corte).map(|(i, &v)| (v, i)).collect();
    if cand.is_empty() {
        return Vec::new();
    }
    cand.sort_by(|a, b| b.0.total_cmp(&a.0));
    cand.truncate(400);
    let sup = 4.max(th.min(tw) / 2);
    let mut picos: Vec<(i64, i64)> = Vec::new();
    for (_, i) in cand {
        let (x, y) = ((i % res.w * fator) as i64, (i / res.w * fator) as i64);
        if picos.iter().all(|&(px, py)| (x - px).abs() > sup || (y - py).abs() > sup) {
            picos.push((x, y));
            if picos.len() >= 25 {
                break;
            }
        }
    }
    let pad: i64 = match fator {
        1 => 4,
        2 => 7,
        _ => 12,
    };
    let tcor = planos(&t);
    let mut hits = Vec::new();
    for (fx, fy) in picos {
        let (x0, y0) = ((fx - pad).max(0), (fy - pad).max(0));
        let (x1, y1) = ((fx + tw + pad).min(cena.img.w as i64), (fy + th + pad).min(cena.img.h as i64));
        if y1 - y0 < th || x1 - x0 < tw {
            continue;
        }
        let roi: Vec<Plano> = cena.cor.iter().map(|p| recorte_plano(p, x0 as usize, y0 as usize, (x1 - x0) as usize, (y1 - y0) as usize)).collect();
        let Some(fino) = correlacao(&roi, &tcor) else { continue };
        let (mut mx, mut pos) = (f32::MIN, 0usize);
        for (i, &v) in fino.v.iter().enumerate() {
            if v > mx {
                mx = v;
                pos = i;
            }
        }
        if f64::from(mx) >= confianca {
            hits.push(Hit { x: x0 + (pos % fino.w) as i64, y: y0 + (pos / fino.w) as i64, w: tw, h: th, rotulo: rotulo.to_string(), score: f64::from(mx), escala });
        }
    }
    hits
}

fn recorte_plano(p: &Plano, x: usize, y: usize, w: usize, h: usize) -> Plano {
    let mut o = Plano::nova(w, h);
    for j in 0..h {
        o.v[j * w..(j + 1) * w].copy_from_slice(&p.v[(y + j) * p.w + x..(y + j) * p.w + x + w]);
    }
    o
}

fn hits_na_escala(cena: &Cena, tpls: &[(String, Img)], escala: f64, confianca: f64) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (nome, tpl) in tpls {
        hits.extend(casar(cena, tpl, nome, escala, confianca));
    }
    dedupe(hits, 15)
}

/// (quantos recortes diferentes casaram, soma da melhor pontuação de cada um).
fn pontuacao(hits: &[Hit]) -> (usize, f64) {
    let mut melhor: std::collections::BTreeMap<&str, f64> = std::collections::BTreeMap::new();
    for h in hits {
        let e = melhor.entry(h.rotulo.as_str()).or_insert(0.0);
        *e = e.max(h.score);
    }
    (melhor.len(), melhor.values().sum())
}

fn melhor_que(a: (usize, f64), b: (usize, f64)) -> bool {
    a.0 > b.0 || (a.0 == b.0 && a.1 > b.1)
}

/// Escala dos recortes em relação à tela atual (os PNGs são tirados no MAIOR tamanho da janela, escala 1.0).
#[derive(Clone, Debug)]
pub struct ConfigEscala {
    pub ativa: bool,
    pub fixa: Option<f64>,
    pub minima: f64,
    pub maxima: f64,
    pub passo: f64,
    pub atual: Option<f64>,
    pub busca_a_cada: f64,
    ultima_busca: f64,
    ultimo_refino: f64,
}

impl Default for ConfigEscala {
    fn default() -> Self {
        ConfigEscala { ativa: true, fixa: None, minima: 0.3, maxima: 1.0, passo: 0.04, atual: None, busca_a_cada: 8.0, ultima_busca: -1e9, ultimo_refino: 0.0 }
    }
}

impl ConfigEscala {
    /// A janela mudou de tamanho: prevê a nova escala e libera uma busca imediata.
    pub fn janela_mudou(&mut self, fator: f64) {
        if let (Some(a), true) = (self.atual, fator > 0.0) {
            self.atual = Some((a * fator).clamp(self.minima, self.maxima));
        }
        self.ultima_busca = -1e9;
        self.ultimo_refino = 0.0;
    }
    pub fn escala_atual(&self) -> Option<f64> {
        self.fixa.or(self.atual)
    }
}

fn buscar_escala(cena: &Cena, tpls: &[(String, Img)], confianca: f64, cfg: &ConfigEscala) -> Option<f64> {
    let limiar = limiar_grosso(confianca) as f32;
    let mut melhor: Option<(usize, f64, f64)> = None;
    let mut e = cfg.maxima;
    while e >= cfg.minima - 1e-9 {
        let (mut acertos, mut soma) = (0usize, 0.0f64);
        for (_, tpl) in tpls {
            if let Some(t) = redimensionar_img(tpl, e) {
                if let Some((m, _)) = resp_grossa(cena, &t) {
                    let v = m.v.iter().copied().fold(f32::MIN, f32::max);
                    if v >= limiar - 0.05 {
                        acertos += 1;
                        soma += f64::from(v);
                    }
                }
            }
        }
        if acertos > 0 && melhor.is_none_or(|m| melhor_que((acertos, soma), (m.0, m.1))) {
            melhor = Some((acertos, soma, e));
        }
        e *= 0.94;
    }
    let base = melhor?.2;
    let mut fino: Option<(usize, f64, f64)> = None;
    for k in [0.97, 0.985, 1.0, 1.015, 1.03] {
        let e2 = (base * k).clamp(cfg.minima, cfg.maxima);
        let p = pontuacao(&hits_na_escala(cena, tpls, e2, confianca));
        if p.0 > 0 && fino.is_none_or(|f| melhor_que(p, (f.0, f.1))) {
            fino = Some((p.0, p.1, e2));
        }
    }
    fino.map(|f| f.2)
}

/// Acha os recortes `tpls` (nome, imagem) na captura. `agora` em segundos (relógio qualquer, só para os intervalos).
pub fn detectar_imagens(img: Img, tpls: &[(String, Img)], confianca: f64, cfg: &mut ConfigEscala, agora: f64) -> Vec<Hit> {
    if tpls.is_empty() {
        return Vec::new();
    }
    let cena = Cena::nova(img);
    if !cfg.ativa {
        return hits_na_escala(&cena, tpls, 1.0, confianca);
    }
    if let Some(f) = cfg.fixa {
        return hits_na_escala(&cena, tpls, f, confianca);
    }
    let esc = cfg.atual.unwrap_or_else(|| 1.0f64.clamp(cfg.minima, cfg.maxima));
    let mut hits = hits_na_escala(&cena, tpls, esc, confianca);
    if !hits.is_empty() {
        cfg.atual = Some(esc);
        if agora - cfg.ultimo_refino > 3.0 {
            cfg.ultimo_refino = agora;
            let mut ref_ = pontuacao(&hits);
            for viz in [esc * (1.0 - cfg.passo), esc * (1.0 + cfg.passo)] {
                let viz = viz.clamp(cfg.minima, cfg.maxima);
                let hv = hits_na_escala(&cena, tpls, viz, confianca);
                let pv = pontuacao(&hv);
                if pv.0 >= ref_.0 && pv.1 > ref_.1 + 0.05 * ref_.0.max(1) as f64 {
                    hits = hv;
                    ref_ = pv;
                    cfg.atual = Some(viz);
                }
            }
        }
        return hits;
    }
    if agora - cfg.ultima_busca < cfg.busca_a_cada {
        return Vec::new();
    }
    cfg.ultima_busca = agora;
    let Some(nova) = buscar_escala(&cena, tpls, confianca, cfg) else { return Vec::new() };
    cfg.atual = Some(nova);
    hits_na_escala(&cena, tpls, nova, confianca)
}
