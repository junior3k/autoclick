//! Normalized cross-correlation (`TM_CCOEFF_NORMED`) using cached integral images and `VisionPool`.

use crate::image_io::BgrImage;
use crate::pool::VisionPool;
use crate::scene::{
    CachedPlane, Plane, Scene, bgr_planes, resize_image, resize_plane, round_even, to_gray,
};
use autoclick_domain::vision_types::{LabeledHit, dedupe_hits};
use rayon::prelude::*;

pub struct CorrelationMap {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

fn dot_product(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0.0f32; 8];
    let (ca, ra) = a.as_chunks::<8>();
    let (cb, rb) = b.as_chunks::<8>();
    for (x, y) in ca.iter().zip(cb) {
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

#[must_use]
pub fn correlate(base: &[&CachedPlane], t: &[Plane]) -> Option<CorrelationMap> {
    let (bw, bh, tw, th) = (base[0].plane.w, base[0].plane.h, t[0].w, t[0].h);
    if tw > bw || th > bh || tw == 0 || th == 0 {
        return None;
    }
    let (mw, mh) = (bw - tw + 1, bh - th + 1);
    let n = (tw * th) as f64;
    let mut t0: Vec<Plane> = Vec::with_capacity(t.len());
    let mut norm2 = 0.0f64;
    for p in t {
        let m = p.v.iter().map(|&x| f64::from(x)).sum::<f64>() / n;
        let q = Plane {
            w: tw,
            h: th,
            v: p.v.iter().map(|&x| (f64::from(x) - m) as f32).collect(),
        };
        norm2 +=
            q.v.iter()
                .map(|&x| f64::from(x) * f64::from(x))
                .sum::<f64>();
        t0.push(q);
    }
    let mut out = CorrelationMap {
        w: mw,
        h: mh,
        v: vec![0.0; mw * mh],
    };
    if norm2 < 1e-9 {
        return Some(out);
    }
    let norm = norm2.sqrt();
    let integrals: Vec<_> = base.iter().map(|p| p.integrals()).collect();

    let compute_row = |y: usize, row: &mut [f32]| {
        for (x, dst) in row.iter_mut().enumerate() {
            let mut num = 0.0f64;
            let mut var = 0.0f64;
            for c in 0..base.len() {
                let mut dot = 0.0f32;
                let bv = &base[c].plane.v;
                for j in 0..th {
                    let a = &t0[c].v[j * tw..(j + 1) * tw];
                    let o = (y + j) * bw + x;
                    dot += dot_product(a, &bv[o..o + tw]);
                }
                num += f64::from(dot);
                let tbl = integrals[c];
                let iw = tbl.iw;
                let box_sum = |s: &[f64]| {
                    s[(y + th) * iw + x + tw] - s[y * iw + x + tw] - s[(y + th) * iw + x]
                        + s[y * iw + x]
                };
                let (a1, a2) = (box_sum(&tbl.sum), box_sum(&tbl.sum_sq));
                var += a2 - a1 * a1 / n;
            }
            let den = norm * var.max(0.0).sqrt();
            *dst = if den > 1e-6 { (num / den) as f32 } else { 0.0 };
        }
    };

    if mh >= 32 && rayon::current_num_threads() > 1 {
        out.v
            .par_chunks_mut(mw)
            .enumerate()
            .for_each(|(y, row)| compute_row(y, row));
    } else {
        for (y, row) in out.v.chunks_mut(mw).enumerate() {
            compute_row(y, row);
        }
    }

    for v in &mut out.v {
        if !v.is_finite() {
            *v = 0.0;
        }
    }
    Some(out)
}

fn coarse_threshold(confidence: f64) -> f64 {
    (confidence - 0.2).max(0.5)
}

fn coarse_response(scene: &Scene, t: &BgrImage) -> Option<(CorrelationMap, usize)> {
    let (th, tw) = (t.h, t.w);
    if th > scene.img.h || tw > scene.img.w {
        return None;
    }
    let min_dim = th.min(tw);
    let max_dim = scene.img.h.max(scene.img.w);
    let factor = if min_dim >= 40 && max_dim >= 800 {
        4
    } else if min_dim >= 20 && max_dim >= 600 {
        2
    } else {
        1
    };
    let tg = to_gray(t);
    let (base, tg) = if factor == 1 {
        (scene.gray.clone(), tg)
    } else {
        (
            scene.reduced_gray(factor),
            resize_plane(
                &tg,
                round_even(tw as f64 / factor as f64),
                round_even(th as f64 / factor as f64),
            ),
        )
    };
    if tg.h > base.plane.h || tg.w > base.plane.w || tg.h.min(tg.w) < 4 {
        return None;
    }
    let m = correlate(&[base.as_ref()], std::slice::from_ref(&tg))?;
    Some((m, factor))
}

fn crop_plane(p: &Plane, x: usize, y: usize, w: usize, h: usize) -> Plane {
    let mut out = Plane::new(w, h);
    for j in 0..h {
        out.v[j * w..(j + 1) * w].copy_from_slice(&p.v[(y + j) * p.w + x..(y + j) * p.w + x + w]);
    }
    out
}

fn match_template(
    scene: &Scene,
    tpl: &BgrImage,
    label: &str,
    scale: f64,
    confidence: f64,
) -> Vec<LabeledHit> {
    let Some(t) = resize_image(tpl, scale) else {
        return Vec::new();
    };
    let Some((res, factor)) = coarse_response(scene, &t) else {
        return Vec::new();
    };
    let (th, tw) = (t.h as i64, t.w as i64);
    let cutoff = coarse_threshold(confidence) as f32 - if factor == 4 { 0.05 } else { 0.0 };
    let mut cand: Vec<(f32, usize)> = res
        .v
        .iter()
        .enumerate()
        .filter(|(_, v)| **v >= cutoff)
        .map(|(i, v)| (*v, i))
        .collect();
    if cand.is_empty() {
        return Vec::new();
    }
    cand.sort_by(|a, b| b.0.total_cmp(&a.0));
    cand.truncate(400);
    let sup = 4.max(th.min(tw) / 2);
    let mut peaks: Vec<(i64, i64)> = Vec::new();
    for (_, i) in cand {
        let (x, y) = ((i % res.w * factor) as i64, (i / res.w * factor) as i64);
        if peaks
            .iter()
            .all(|&(px, py)| (x - px).abs() > sup || (y - py).abs() > sup)
        {
            peaks.push((x, y));
            if peaks.len() >= 25 {
                break;
            }
        }
    }
    let pad: i64 = match factor {
        1 => 4,
        2 => 7,
        _ => 12,
    };
    let tcor = bgr_planes(&t);
    let mut hits = Vec::new();
    for (fx, fy) in peaks {
        let (x0, y0) = ((fx - pad).max(0), (fy - pad).max(0));
        let (x1, y1) = (
            (fx + tw + pad).min(scene.img.w as i64),
            (fy + th + pad).min(scene.img.h as i64),
        );
        if y1 - y0 < th || x1 - x0 < tw {
            continue;
        }
        let roi_planes: Vec<CachedPlane> = scene
            .color
            .iter()
            .map(|p| {
                CachedPlane::new(crop_plane(
                    &p.plane,
                    x0 as usize,
                    y0 as usize,
                    (x1 - x0) as usize,
                    (y1 - y0) as usize,
                ))
            })
            .collect();
        let roi_refs: Vec<&CachedPlane> = roi_planes.iter().collect();
        let Some(fine) = correlate(&roi_refs, &tcor) else {
            continue;
        };
        let (mut mx, mut pos) = (f32::MIN, 0usize);
        for (i, &v) in fine.v.iter().enumerate() {
            if v > mx {
                mx = v;
                pos = i;
            }
        }
        if f64::from(mx) >= confidence {
            hits.push(LabeledHit {
                x: x0 + (pos % fine.w) as i64,
                y: y0 + (pos / fine.w) as i64,
                w: tw,
                h: th,
                label: label.to_string(),
                score: f64::from(mx),
                scale,
            });
        }
    }
    hits
}

fn hits_at_scale(
    scene: &Scene,
    tpls: &[(String, BgrImage)],
    scale: f64,
    confidence: f64,
) -> Vec<LabeledHit> {
    let all: Vec<LabeledHit> = if tpls.len() > 1 && rayon::current_num_threads() > 1 {
        tpls.par_iter()
            .flat_map_iter(|(name, tpl)| match_template(scene, tpl, name, scale, confidence))
            .collect()
    } else {
        let mut v = Vec::new();
        for (name, tpl) in tpls {
            v.extend(match_template(scene, tpl, name, scale, confidence));
        }
        v
    };
    dedupe_hits(all, 15)
}

fn score_summary(hits: &[LabeledHit]) -> (usize, f64) {
    let mut best: std::collections::BTreeMap<&str, f64> = std::collections::BTreeMap::new();
    for h in hits {
        let e = best.entry(h.label.as_str()).or_insert(0.0);
        *e = e.max(h.score);
    }
    (best.len(), best.values().sum())
}

fn is_better(a: (usize, f64), b: (usize, f64)) -> bool {
    a.0 > b.0 || (a.0 == b.0 && a.1 > b.1)
}

#[derive(Clone, Debug)]
pub struct ScaleConfig {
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

impl Default for ScaleConfig {
    fn default() -> Self {
        Self {
            ativa: true,
            fixa: None,
            minima: 0.3,
            maxima: 1.0,
            passo: 0.04,
            atual: None,
            busca_a_cada: 8.0,
            ultima_busca: -1e9,
            ultimo_refino: 0.0,
        }
    }
}

impl ScaleConfig {
    pub fn on_window_resized(&mut self, factor: f64) {
        if let (Some(a), true) = (self.atual, factor > 0.0) {
            self.atual = Some((a * factor).clamp(self.minima, self.maxima));
        }
        self.ultima_busca = -1e9;
        self.ultimo_refino = 0.0;
    }

    #[must_use]
    pub fn current_scale(&self) -> Option<f64> {
        self.fixa.or(self.atual)
    }
}

fn search_scale(
    scene: &Scene,
    tpls: &[(String, BgrImage)],
    confidence: f64,
    cfg: &ScaleConfig,
) -> Option<f64> {
    let threshold = coarse_threshold(confidence) as f32;
    let mut scales = Vec::new();
    let mut e = cfg.maxima;
    while e >= cfg.minima - 1e-9 {
        scales.push(e);
        e *= 0.94;
    }
    // Pre-warm the reduced gray / integral cache in parallel-safe manner
    let results: Vec<(usize, f64, f64)> = scales
        .par_iter()
        .filter_map(|&sc| {
            let mut count = 0usize;
            let mut sum = 0.0f64;
            for (_, tpl) in tpls {
                if let Some(t) = resize_image(tpl, sc)
                    && let Some((m, _)) = coarse_response(scene, &t)
                {
                    let v = m.v.iter().copied().fold(f32::MIN, f32::max);
                    if v >= threshold - 0.05 {
                        count += 1;
                        sum += f64::from(v);
                    }
                }
            }
            (count > 0).then_some((count, sum, sc))
        })
        .collect();

    let mut best: Option<(usize, f64, f64)> = None;
    for r in results {
        if best.is_none_or(|b| is_better((r.0, r.1), (b.0, b.1))) {
            best = Some(r);
        }
    }
    let base = best?.2;
    let mut fine: Option<(usize, f64, f64)> = None;
    for k in [0.97, 0.985, 1.0, 1.015, 1.03] {
        let e2 = (base * k).clamp(cfg.minima, cfg.maxima);
        let p = score_summary(&hits_at_scale(scene, tpls, e2, confidence));
        if p.0 > 0 && fine.is_none_or(|f| is_better(p, (f.0, f.1))) {
            fine = Some((p.0, p.1, e2));
        }
    }
    fine.map(|f| f.2)
}

pub fn detect_images(
    img: BgrImage,
    tpls: &[(String, BgrImage)],
    confidence: f64,
    cfg: &mut ScaleConfig,
    now: f64,
) -> Vec<LabeledHit> {
    static DEFAULT_POOL: std::sync::LazyLock<VisionPool> =
        std::sync::LazyLock::new(VisionPool::default);
    detect_with_pool(&DEFAULT_POOL, img, tpls, confidence, cfg, now)
}

pub fn detect_with_pool(
    pool: &VisionPool,
    img: BgrImage,
    tpls: &[(String, BgrImage)],
    confidence: f64,
    cfg: &mut ScaleConfig,
    now: f64,
) -> Vec<LabeledHit> {
    if tpls.is_empty() {
        return Vec::new();
    }
    let scene = Scene::new(img);
    pool.install(|| detect_in_scene(&scene, tpls, confidence, cfg, now))
}

fn detect_in_scene(
    scene: &Scene,
    tpls: &[(String, BgrImage)],
    confidence: f64,
    cfg: &mut ScaleConfig,
    now: f64,
) -> Vec<LabeledHit> {
    if !cfg.ativa {
        return hits_at_scale(scene, tpls, 1.0, confidence);
    }
    if let Some(f) = cfg.fixa {
        return hits_at_scale(scene, tpls, f, confidence);
    }
    let esc = cfg
        .atual
        .unwrap_or_else(|| 1.0f64.clamp(cfg.minima, cfg.maxima));
    let mut hits = hits_at_scale(scene, tpls, esc, confidence);
    if !hits.is_empty() {
        cfg.atual = Some(esc);
        if now - cfg.ultimo_refino > 3.0 {
            cfg.ultimo_refino = now;
            let mut ref_score = score_summary(&hits);
            for viz in [esc * (1.0 - cfg.passo), esc * (1.0 + cfg.passo)] {
                let viz = viz.clamp(cfg.minima, cfg.maxima);
                let hv = hits_at_scale(scene, tpls, viz, confidence);
                let pv = score_summary(&hv);
                if pv.0 >= ref_score.0 && pv.1 > ref_score.1 + 0.05 * ref_score.0.max(1) as f64 {
                    hits = hv;
                    ref_score = pv;
                    cfg.atual = Some(viz);
                }
            }
        }
        return hits;
    }
    if now - cfg.ultima_busca < cfg.busca_a_cada {
        return Vec::new();
    }
    cfg.ultima_busca = now;
    let Some(new_scale) = search_scale(scene, tpls, confidence, cfg) else {
        return Vec::new();
    };
    cfg.atual = Some(new_scale);
    hits_at_scale(scene, tpls, new_scale, confidence)
}
