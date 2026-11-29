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
pub fn absoluta(px: i64, origem: i64, tamanho: i64) -> i64 {
    arred((px - origem) as f64 * 65535.0 / (tamanho - 1).max(1) as f64)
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
        assert_eq!(absoluta(1919, 0, 1920), 65535);
        assert_eq!(absoluta(-1920, -1920, 3840), 0);
    }
}
