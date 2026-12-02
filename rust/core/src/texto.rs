//! Procura de texto nas palavras lidas pelo OCR (a leitura em si é do Windows; aqui só a comparação).
//! Mesmas regras do `deteccao.py`: ignora maiúsculas, acentos e pontuação nas pontas, e tolera
//! uma ou duas letras erradas em palavras com 4 letras ou mais.

use crate::visao::{dedupe, Hit};

/// Uma palavra lida: texto já normalizado e a caixa na imagem.
#[derive(Clone, Debug, PartialEq)]
pub struct Palavra {
    pub texto: String,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl Palavra {
    /// `None` se, depois de normalizar, não sobrar nada.
    pub fn nova(bruto: &str, x: i64, y: i64, w: i64, h: i64) -> Option<Palavra> {
        let texto = normalizar(bruto);
        (!texto.is_empty()).then_some(Palavra { texto, x, y, w, h })
    }
}

fn sem_acento(c: char) -> char {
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

/// Minúsculas, sem acentos e sem pontuação nas pontas.
pub fn normalizar(s: &str) -> String {
    let t: String = s.to_lowercase().chars().map(sem_acento).collect();
    t.trim_matches(|c: char| ".,:;!?\"'()[]{}|".contains(c)).to_string()
}

fn blocos(a: &[char], b: &[char], a0: usize, a1: usize, b0: usize, b1: usize, total: &mut usize) {
    // maior trecho comum (o primeiro em `a`, depois em `b`, como o difflib)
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
    blocos(a, b, a0, ia, b0, ib, total);
    blocos(a, b, ia + n, a1, ib + n, b1, total);
}

/// Equivalente a `difflib.SequenceMatcher(None, a, b).ratio()`.
pub fn razao(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let t = a.len() + b.len();
    if t == 0 {
        return 1.0;
    }
    let mut m = 0;
    blocos(&a, &b, 0, a.len(), 0, b.len(), &mut m);
    2.0 * m as f64 / t as f64
}

/// Igual, ou quase igual (tolera 1-2 letras erradas do OCR em palavras longas).
pub fn parecido(lido: &str, alvo: &str) -> bool {
    if lido == alvo {
        return true;
    }
    if alvo.chars().count() < 4 {
        return false;
    }
    razao(lido, alvo) >= 0.8
}

/// Procura cada texto de `alvos` (uma ou mais palavras) em sequência dentro de cada linha lida.
pub fn procurar(linhas: &[Vec<Palavra>], alvos: &[String]) -> Vec<Hit> {
    let mut hits = Vec::new();
    for linha in linhas {
        for alvo in alvos {
            let tw: Vec<String> = alvo.split_whitespace().map(normalizar).collect();
            let n = tw.len();
            if n == 0 || linha.len() < n {
                continue;
            }
            for s in 0..=linha.len() - n {
                let seq = &linha[s..s + n];
                if seq.iter().zip(&tw).all(|(w, t)| parecido(&w.texto, t)) {
                    let x = seq.iter().map(|w| w.x).min().unwrap_or(0);
                    let y = seq.iter().map(|w| w.y).min().unwrap_or(0);
                    let x2 = seq.iter().map(|w| w.x + w.w).max().unwrap_or(0);
                    let y2 = seq.iter().map(|w| w.y + w.h).max().unwrap_or(0);
                    hits.push(Hit { x, y, w: x2 - x, h: y2 - y, rotulo: alvo.clone(), score: 1.0, escala: 1.0 });
                }
            }
        }
    }
    dedupe(hits, 15)
}

/// Modo "automático": procura cada texto de `alvos` DENTRO do texto de cada linha lida (basta estar contido,
/// sem exigir palavra inteira). O clique vai para o meio da linha. Ignora maiúsculas, acentos e pontuação.
pub fn procurar_na_linha(linhas: &[Vec<Palavra>], alvos: &[String]) -> Vec<Hit> {
    let mut hits = Vec::new();
    for linha in linhas {
        if linha.is_empty() {
            continue;
        }
        let corrida = linha.iter().map(|p| p.texto.as_str()).collect::<Vec<_>>().join(" ");
        let x = linha.iter().map(|w| w.x).min().unwrap_or(0);
        let y = linha.iter().map(|w| w.y).min().unwrap_or(0);
        let x2 = linha.iter().map(|w| w.x + w.w).max().unwrap_or(0);
        let y2 = linha.iter().map(|w| w.y + w.h).max().unwrap_or(0);
        for alvo in alvos {
            let a = normalizar(alvo);
            if !a.is_empty() && corrida.contains(&a) {
                hits.push(Hit { x, y, w: x2 - x, h: y2 - y, rotulo: alvo.clone(), score: 1.0, escala: 1.0 });
            }
        }
    }
    dedupe(hits, 15)
}
