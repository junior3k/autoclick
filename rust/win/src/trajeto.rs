//! Trajetória do mouse e conversões de coordenadas (sem tocar no sistema).

/// Pontos intermediários de `mover_suave`: desacelera ao chegar, termina exatamente no destino.
pub fn pontos_suaves(de: (i64, i64), para: (i64, i64), passos: i64) -> Vec<(i64, i64)> {
    (1..=passos.max(1))
        .map(|i| {
            let t = i as f64 / passos.max(1) as f64;
            let e = 1.0 - (1.0 - t).powi(2);
            (arred(de.0 as f64 + (para.0 - de.0) as f64 * e), arred(de.1 as f64 + (para.1 - de.1) as f64 * e))
        })
        .collect()
}

/// `round` do Python (metade para o par).
fn arred(x: f64) -> i64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 && (r as i64) % 2 != 0 {
        (r - x.signum()) as i64
    } else {
        r as i64
    }
}

/// Coordenada absoluta 0..65535 do SendInput para um pixel da área virtual.
///
/// O Windows converte de volta com `pixel = n * tamanho / 65536` (arredondando para baixo). Por isso o
/// valor certo é o menor `n` que cai dentro do pixel: `ceil(px * 65536 / tamanho)`. A fórmula antiga
/// (`px * 65535 / (tamanho - 1)`) errava 1 pixel em alguns pontos da tela (dezenas deles em 4K).
pub fn absoluta(px: i64, origem: i64, tamanho: i64) -> i64 {
    let t = tamanho.max(1);
    let v = (px - origem).clamp(0, t - 1);
    (v * 65536 + t - 1) / t
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn termina_no_destino() {
        let p = pontos_suaves((0, 0), (100, 50), 10);
        assert_eq!(p.len(), 10);
        assert_eq!(*p.last().unwrap(), (100, 50));
        assert!(p.windows(2).all(|w| w[0].0 <= w[1].0));
        // desacelera: o primeiro passo é o maior
        assert!(p[0].0 > p[9].0 - p[8].0);
    }

    #[test]
    fn absoluta_cobre_a_tela() {
        assert_eq!(absoluta(0, 0, 1920), 0);
        assert_eq!(absoluta(1919, 0, 1920), 65502);
        assert_eq!(absoluta(-1920, -1920, 3840), 0);
        assert!((0..=65535).contains(&absoluta(5000, 0, 1920))); // fora da tela não estoura
    }

    #[test]
    fn absoluta_cai_exatamente_no_pixel_pedido() {
        // o Windows faz n * tamanho / 65536 (para baixo)
        for tamanho in [1280, 1366, 1920, 2560, 3440, 3840, 5760, 7680] {
            for px in 0..tamanho {
                assert_eq!(absoluta(px, 0, tamanho) * tamanho / 65536, px, "tamanho {tamanho} pixel {px}");
            }
        }
    }
}
