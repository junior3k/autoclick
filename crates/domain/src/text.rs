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

fn longest_common_substring(
    a: &[char],
    b: &[char],
    a0: usize,
    a1: usize,
    b0: usize,
    b1: usize,
    prev: &mut Vec<usize>,
    curr: &mut Vec<usize>,
) -> (usize, usize, usize) {
    let m = b1 - b0;
    if a1 <= a0 || m == 0 {
        return (a0, b0, 0);
    }
    prev.clear();
    prev.resize(m + 1, 0);
    curr.clear();
    curr.resize(m + 1, 0);
    let (mut best_i, mut best_j, mut best_n) = (a0, b0, 0usize);
    for (i, &ai) in a.iter().enumerate().take(a1).skip(a0) {
        curr[0] = 0;
        for (off, &bj) in b[b0..b1].iter().enumerate() {
            if ai == bj {
                let len = prev[off] + 1;
                curr[off + 1] = len;
                if len > best_n {
                    best_n = len;
                    best_i = i + 1 - len;
                    best_j = b0 + off + 1 - len;
                }
            } else {
                curr[off + 1] = 0;
            }
        }
        std::mem::swap(prev, curr);
    }
    (best_i, best_j, best_n)
}

fn matched_chars_count(a: &[char], b: &[char]) -> usize {
    let mut queue = vec![(0usize, a.len(), 0usize, b.len())];
    let mut prev = Vec::new();
    let mut curr = Vec::new();
    let mut total = 0usize;
    while let Some((a0, a1, b0, b1)) = queue.pop() {
        let (ia, ib, n) = longest_common_substring(a, b, a0, a1, b0, b1, &mut prev, &mut curr);
        if n == 0 {
            continue;
        }
        total += n;
        if ia > a0 && ib > b0 {
            queue.push((a0, ia, b0, ib));
        }
        if ia + n < a1 && ib + n < b1 {
            queue.push((ia + n, a1, ib + n, b1));
        }
    }
    total
}

#[must_use]
pub fn similarity_ratio(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let t = a.len() + b.len();
    if t == 0 {
        return 1.0;
    }
    let m = matched_chars_count(&a, &b);
    2.0 * m as f64 / t as f64
}

#[must_use]
pub fn is_similar(read_text: &str, target: &str) -> bool {
    if read_text == target {
        return true;
    }
    let lb = target.chars().count();
    if lb < 4 {
        return false;
    }
    let la = read_text.chars().count();
    // Upper bound for ratio is `2 * min(la, lb) / (la + lb)`. Skip DP when < 0.8.
    if 2 * la.min(lb) * 5 < (la + lb) * 4 {
        return false;
    }
    similarity_ratio(read_text, target) >= 0.8
}

#[must_use]
pub fn find_text_exact_words(lines: &[Vec<OcrWord>], targets: &[String]) -> Vec<LabeledHit> {
    let prepared: Vec<(&String, Vec<String>)> = targets
        .iter()
        .map(|target| {
            let tw: Vec<String> = target.split_whitespace().map(normalize_text).collect();
            (target, tw)
        })
        .filter(|(_, tw)| !tw.is_empty())
        .collect();
    let mut hits = Vec::new();
    for line in lines {
        for (target, tw) in &prepared {
            let n = tw.len();
            if line.len() < n {
                continue;
            }
            for s in 0..=line.len() - n {
                let seq = &line[s..s + n];
                if seq.iter().zip(tw).all(|(w, t)| is_similar(&w.text, t)) {
                    let x = seq.iter().map(|w| w.x).min().unwrap_or(0);
                    let y = seq.iter().map(|w| w.y).min().unwrap_or(0);
                    let x2 = seq.iter().map(|w| w.x + w.w).max().unwrap_or(0);
                    let y2 = seq.iter().map(|w| w.y + w.h).max().unwrap_or(0);
                    hits.push(LabeledHit {
                        x,
                        y,
                        w: x2 - x,
                        h: y2 - y,
                        label: (*target).clone(),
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
    let prepared: Vec<(&String, String)> = targets
        .iter()
        .map(|target| (target, normalize_text(target)))
        .filter(|(_, a)| !a.is_empty())
        .collect();
    let mut hits = Vec::new();
    let mut joined = String::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        joined.clear();
        for (idx, p) in line.iter().enumerate() {
            if idx > 0 {
                joined.push(' ');
            }
            joined.push_str(&p.text);
        }
        let x = line.iter().map(|w| w.x).min().unwrap_or(0);
        let y = line.iter().map(|w| w.y).min().unwrap_or(0);
        let x2 = line.iter().map(|w| w.x + w.w).max().unwrap_or(0);
        let y2 = line.iter().map(|w| w.y + w.h).max().unwrap_or(0);
        for (target, a) in &prepared {
            if joined.contains(a.as_str()) {
                hits.push(LabeledHit {
                    x,
                    y,
                    w: x2 - x,
                    h: y2 - y,
                    label: (*target).clone(),
                    score: 1.0,
                    scale: 1.0,
                });
            }
        }
    }
    dedupe_hits(hits, 15)
}
