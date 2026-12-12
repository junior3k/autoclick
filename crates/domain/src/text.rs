//! OCR word normalization and fuzzy line/sequence matching.

use crate::vision_types::{LabeledHit, dedupe_hits};

#[derive(Clone, Debug, PartialEq)]
pub struct OcrWord {
    pub text: String,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl OcrWord {
    #[must_use]
    pub fn new(raw: &str, x: i64, y: i64, w: i64, h: i64) -> Option<Self> {
        let text = normalize_text(raw);
        (!text.is_empty()).then_some(Self { text, x, y, w, h })
    }
}

const fn strip_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

#[must_use]
pub fn normalize_text(s: &str) -> String {
    let t: String = s.to_lowercase().chars().map(strip_accent).collect();
    t.trim_matches(|c: char| ".,:;!?\"'()[]{}|".contains(c))
        .to_string()
}

fn common_blocks(
    a: &[char],
    b: &[char],
    a0: usize,
    a1: usize,
    b0: usize,
    b1: usize,
    total: &mut usize,
) {
    let (mut ia, mut ib, mut n) = (a0, b0, 0usize);
    for i in a0..a1 {
        for j in b0..b1 {
            let mut k = 0;
            while i + k < a1 && j + k < b1 && a[i + k] == b[j + k] {
                k += 1;
            }
            if k > n {
                (ia, ib, n) = (i, j, k);
            }
        }
    }
    if n == 0 {
        return;
    }
    *total += n;
    common_blocks(a, b, a0, ia, b0, ib, total);
    common_blocks(a, b, ia + n, a1, ib + n, b1, total);
}

#[must_use]
pub fn similarity_ratio(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let t = a.len() + b.len();
    if t == 0 {
        return 1.0;
    }
    let mut m = 0;
    common_blocks(&a, &b, 0, a.len(), 0, b.len(), &mut m);
    2.0 * m as f64 / t as f64
}

#[must_use]
pub fn is_similar(read_text: &str, target: &str) -> bool {
    if read_text == target {
        return true;
    }
    if target.chars().count() < 4 {
        return false;
    }
    similarity_ratio(read_text, target) >= 0.8
}

#[must_use]
pub fn find_text_exact_words(lines: &[Vec<OcrWord>], targets: &[String]) -> Vec<LabeledHit> {
    let mut hits = Vec::new();
    for line in lines {
        for target in targets {
            let tw: Vec<String> = target.split_whitespace().map(normalize_text).collect();
            let n = tw.len();
            if n == 0 || line.len() < n {
                continue;
            }
            for s in 0..=line.len() - n {
                let seq = &line[s..s + n];
                if seq.iter().zip(&tw).all(|(w, t)| is_similar(&w.text, t)) {
                    let x = seq.iter().map(|w| w.x).min().unwrap_or(0);
                    let y = seq.iter().map(|w| w.y).min().unwrap_or(0);
                    let x2 = seq.iter().map(|w| w.x + w.w).max().unwrap_or(0);
                    let y2 = seq.iter().map(|w| w.y + w.h).max().unwrap_or(0);
                    hits.push(LabeledHit {
                        x,
                        y,
                        w: x2 - x,
                        h: y2 - y,
                        label: target.clone(),
                        score: 1.0,
                        scale: 1.0,
                    });
                }
            }
        }
    }
    dedupe_hits(hits, 15)
}

#[must_use]
pub fn find_text_in_line(lines: &[Vec<OcrWord>], targets: &[String]) -> Vec<LabeledHit> {
    let mut hits = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let joined = line
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let x = line.iter().map(|w| w.x).min().unwrap_or(0);
        let y = line.iter().map(|w| w.y).min().unwrap_or(0);
        let x2 = line.iter().map(|w| w.x + w.w).max().unwrap_or(0);
        let y2 = line.iter().map(|w| w.y + w.h).max().unwrap_or(0);
        for target in targets {
            let a = normalize_text(target);
            if !a.is_empty() && joined.contains(&a) {
                hits.push(LabeledHit {
                    x,
                    y,
                    w: x2 - x,
                    h: y2 - y,
                    label: target.clone(),
                    score: 1.0,
                    scale: 1.0,
                });
            }
        }
    }
    dedupe_hits(hits, 15)
}
