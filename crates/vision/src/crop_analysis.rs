//! Crop quality analysis (`analisar_recorte` / `contar_ocorrencias`).

use crate::image_io::BgrImage;
use crate::matcher::{ScaleConfig, detect_images};
use crate::scene::to_gray;
use autoclick_domain::tools::CropAnalysis;

#[must_use]
pub fn count_occurrences(photo: &BgrImage, crop: &BgrImage, threshold: f64) -> (usize, f64) {
    if crop.w == 0 || crop.h == 0 || crop.w > photo.w || crop.h > photo.h {
        return (0, 0.0);
    }
    let tpl = [("recorte".to_string(), crop.clone())];
    let mut cfg = ScaleConfig::default();
    let strong = detect_images(photo.clone(), &tpl, threshold, &mut cfg, 0.0);
    if !strong.is_empty() {
        let best = strong.iter().map(|h| h.score).fold(0.0, f64::max);
        return (strong.len(), best);
    }
    let weak = detect_images(photo.clone(), &tpl, 0.3, &mut cfg, 0.0);
    (0, weak.iter().map(|h| h.score).fold(0.0, f64::max))
}

fn gray_stddev(img: &BgrImage) -> f64 {
    let g = to_gray(img);
    let n = g.v.len().max(1) as f64;
    let m = g.v.iter().map(|&x| f64::from(x)).sum::<f64>() / n;
    (g.v.iter().map(|&x| (f64::from(x) - m).powi(2)).sum::<f64>() / n).sqrt()
}

#[must_use]
pub fn analyze_crop(photo: &BgrImage, rect: (i64, i64, i64, i64)) -> (BgrImage, CropAnalysis) {
    let (x, y, w, h) = rect;
    let (x, y) = (x.max(0) as usize, y.max(0) as usize);
    let crop = photo.crop(x, y, w.max(0) as usize, h.max(0) as usize);
    let mut a = CropAnalysis::default();
    if crop.w == 0 || crop.h == 0 {
        a.warnings.push("a seleção está vazia.".into());
        return (crop, a);
    }
    if crop.w < 12 || crop.h < 12 {
        a.warnings.push(format!(
            "recorte muito pequeno ({}x{}px): pode casar com qualquer coisa.",
            crop.w, crop.h
        ));
    }
    if (crop.w * crop.h) as f64 > 0.25 * (photo.w * photo.h) as f64 {
        a.warnings
            .push("recorte muito grande (mais de 25% da tela): prefira só o botão.".into());
    }
    if gray_stddev(&crop) < 8.0 {
        a.warnings.push(
            "recorte quase de uma cor só (sem textura): o reconhecimento será instável. Inclua o texto/ícone ou a borda do botão."
                .into(),
        );
    }
    let (n, confidence) = count_occurrences(photo, &crop, 0.9);
    a.occurrences = n;
    a.confidence = confidence;
    if n == 0 {
        a.warnings
            .push("o recorte não casou nem com a própria tela (confira a seleção).".into());
    } else if n > 1 {
        a.warnings.push(format!(
            "o recorte aparece {n}x na tela: é ambíguo. Se forem cartas/botões parecidos, use \"escolha\" no json; senão recorte de novo incluindo algo único."
        ));
    }
    (crop, a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(w: usize, h: usize, seed: u32) -> BgrImage {
        let mut s = seed;
        let mut i = BgrImage::new(w, h);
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
        let f = noise(160, 100, 7);
        let (r, a) = analyze_crop(&f, (30, 20, 40, 30));
        assert_eq!((r.w, r.h), (40, 30));
        assert_eq!(a.occurrences, 1, "{a:?}");
        assert!(a.confidence > 0.95);
        assert!(a.warnings.is_empty(), "{:?}", a.warnings);
    }

    #[test]
    fn recorte_que_aparece_duas_vezes_e_ambiguo() {
        let mut f = noise(200, 80, 3);
        let base = f.crop(10, 10, 30, 30);
        for y in 0..30 {
            for x in 0..30 {
                f.set_pixel(120 + x, 20 + y, base.pixel(x, y));
            }
        }
        let (_, a) = analyze_crop(&f, (10, 10, 30, 30));
        assert_eq!(a.occurrences, 2);
        assert!(a.warnings.iter().any(|m| m.contains("ambíguo")));
    }

    #[test]
    fn recorte_vazio_pequeno_grande_e_liso() {
        let f = noise(100, 80, 5);
        assert!(analyze_crop(&f, (10, 10, 0, 0)).1.warnings[0].contains("vazia"));
        assert!(
            analyze_crop(&f, (10, 10, 8, 8))
                .1
                .warnings
                .iter()
                .any(|m| m.contains("muito pequeno"))
        );
        assert!(
            analyze_crop(&f, (0, 0, 90, 70))
                .1
                .warnings
                .iter()
                .any(|m| m.contains("muito grande"))
        );
        let mut flat = BgrImage::new(100, 80);
        flat.bgr.fill(120);
        assert!(
            analyze_crop(&flat, (10, 10, 30, 30))
                .1
                .warnings
                .iter()
                .any(|m| m.contains("uma cor só"))
        );
    }
}
