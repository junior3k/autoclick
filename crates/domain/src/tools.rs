//! Pure calibration and coordinate conversion helpers (`ferramentas` domain logic).

use serde_json::{Map, Value, json};

pub type AnchorInfo = (f64, f64, f64, f64, f64);

#[derive(Clone, Debug, Default)]
pub struct CropAnalysis {
    pub warnings: Vec<String>,
    pub occurrences: usize,
    pub confidence: f64,
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

#[must_use]
pub fn recommend_saturation_drop(
    normal: f64,
    gray: f64,
    hover: Option<f64>,
) -> (Option<f64>, Vec<String>) {
    let mut warnings = Vec::new();
    if normal < 15.0 {
        return (
            None,
            vec![format!(
                "o botão normal quase não tem cor (saturação {normal:.0}): a confirmação por cinza não funciona nele; use \"confirmar_cinza\": false."
            )],
        );
    }
    let r_gray = gray / normal;
    if r_gray > 0.85 {
        return (
            None,
            vec![format!(
                "o estado cinza ({gray:.0}) é quase igual ao normal ({normal:.0}): não dá para distinguir. O botão realmente ficou cinza?"
            )],
        );
    }
    let mut limit = match hover {
        None => r_gray + 0.5 * (1.0 - r_gray),
        Some(h) => (r_gray + (h / normal).max(r_gray)) / 2.0,
    };
    if let Some(h) = hover
        && h / normal <= r_gray + 0.08
    {
        warnings.push(format!(
            "o hover ({h:.0}) fica muito perto do cinza ({gray:.0}): risco de confundir; confirme no jogo."
        ));
    }
    limit = round2(limit.clamp(0.05, 0.9));
    if r_gray >= limit {
        limit = round2((r_gray + 0.1).min(0.95));
    }
    (Some(limit), warnings)
}

#[must_use]
pub fn calculate_target(
    point: (i64, i64),
    origin: (i64, i64),
    window: Option<(i64, i64, i64, i64)>,
    anchor: Option<(&str, AnchorInfo)>,
) -> Value {
    let (sx, sy) = ((origin.0 + point.0) as f64, (origin.1 + point.1) as f64);
    if let Some((name, a)) = anchor {
        return json!({
            "ancora": name,
            "offset": [
                ((sx - a.0) / a.2).round() as i64,
                ((sy - a.1) / a.3).round() as i64,
            ]
        });
    }
    if let Some(w) = window.filter(|w| w.2 > 0 && w.3 > 0) {
        let f = |v: f64| ((v * 10000.0).round() / 10000.0).clamp(0.0, 1.0);
        return json!({
            "janela": [
                f((sx - w.0 as f64) / w.2 as f64),
                f((sy - w.1 as f64) / w.3 as f64),
            ]
        });
    }
    json!([sx.round() as i64, sy.round() as i64])
}

fn rule_mut<'a>(
    data: &'a mut Map<String, Value>,
    name: &str,
    action: &str,
) -> &'a mut Map<String, Value> {
    if !data.get(name).is_some_and(Value::is_object) {
        data.insert(name.to_string(), json!({"acao": action}));
    }
    data.get_mut(name)
        .and_then(Value::as_object_mut)
        .expect("rule object was just inserted")
}

pub fn write_drag_target(data: &mut Map<String, Value>, name: &str, target: Value) {
    let r = rule_mut(data, name, "arrastar");
    r.insert("acao".into(), json!("arrastar"));
    r.insert("destino".into(), target);
}

pub fn write_saturation_drop(data: &mut Map<String, Value>, name: &str, value: f64) {
    rule_mut(data, name, "clicar").insert("queda_saturacao".into(), json!(value));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recommended_saturation_drop_matches_golden_cases() {
        let (v, av) = recommend_saturation_drop(100.0, 20.0, None);
        assert_eq!(v, Some(0.6));
        assert!(av.is_empty());
        assert_eq!(
            recommend_saturation_drop(100.0, 20.0, Some(60.0)).0,
            Some(0.4)
        );
        let (_, av) = recommend_saturation_drop(100.0, 20.0, Some(25.0));
        assert!(av[0].contains("hover"));
        assert_eq!(recommend_saturation_drop(10.0, 2.0, None).0, None);
        assert_eq!(recommend_saturation_drop(100.0, 95.0, None).0, None);
    }

    #[test]
    fn target_calculations_match_golden_cases() {
        let d = calculate_target(
            (40, 80),
            (500, 200),
            None,
            Some(("ref", (500.0, 300.0, 2.0, 2.0, 0.0))),
        );
        assert_eq!(d, json!({"ancora": "ref", "offset": [20, -10]}));
        let d = calculate_target((400, 300), (100, 50), Some((100, 50, 1000, 500)), None);
        assert_eq!(d, json!({"janela": [0.4, 0.6]}));
        assert_eq!(
            calculate_target((5000, -10), (100, 50), Some((100, 50, 1000, 500)), None),
            json!({"janela": [1.0, 0.0]})
        );
        assert_eq!(
            calculate_target((10, 20), (3, 4), None, None),
            json!([13, 24])
        );
    }

    #[test]
    fn writes_into_rules_map() {
        let mut d = Map::new();
        write_drag_target(&mut d, "torre", json!([1, 2]));
        assert_eq!(d["torre"], json!({"acao": "arrastar", "destino": [1, 2]}));
        d.insert("ok".into(), json!({"acao": "clicar", "vezes": 2}));
        write_saturation_drop(&mut d, "ok", 0.45);
        assert_eq!(
            d["ok"],
            json!({"acao": "clicar", "vezes": 2, "queda_saturacao": 0.45})
        );
        write_saturation_drop(&mut d, "novo", 0.5);
        assert_eq!(d["novo"], json!({"acao": "clicar", "queda_saturacao": 0.5}));
    }
}
