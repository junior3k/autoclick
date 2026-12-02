//! SHA-256, SHA-512 e verificação de assinatura Ed25519 (RFC 8032) em Rust puro, sem bibliotecas:
//! é o que o atualizador usa para conferir o pacote. Só verifica (a chave privada nunca está aqui).
//! Não é de tempo constante, o que não importa: nada aqui é segredo. Conferido contra o Python
//! (`autoclick/ed25519.py` e `hashlib`) nos testes.

const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5,
    0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
    0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc,
    0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
    0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
    0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5,
    0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];
const H256: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
const K512: [u64; 80] = [
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc,
    0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
    0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2,
    0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65,
    0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
    0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4,
    0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df,
    0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
    0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30,
    0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8,
    0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec,
    0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178,
    0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
    0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c,
    0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
];
const H512: [u64; 8] = [
    0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
    0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
];

// --------------------------------------------------------------------------- //
// SHA-256 e SHA-512
// --------------------------------------------------------------------------- //
pub fn sha256(dados: &[u8]) -> [u8; 32] {
    let mut h = H256;
    let mut m = dados.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend(((dados.len() as u64) * 8).to_be_bytes());
    for bloco in m.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([bloco[4 * i], bloco[4 * i + 1], bloco[4 * i + 2], bloco[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K256[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut o = [0u8; 32];
    for (i, x) in h.iter().enumerate() {
        o[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
    }
    o
}

pub fn sha512(dados: &[u8]) -> [u8; 64] {
    let mut h = H512;
    let mut m = dados.to_vec();
    m.push(0x80);
    while m.len() % 128 != 112 {
        m.push(0);
    }
    m.extend(((dados.len() as u128) * 8).to_be_bytes());
    for bloco in m.chunks(128) {
        let mut w = [0u64; 80];
        for i in 0..16 {
            let mut b8 = [0u8; 8];
            b8.copy_from_slice(&bloco[8 * i..8 * i + 8]);
            w[i] = u64::from_be_bytes(b8);
        }
        for i in 16..80 {
            let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
            let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..80 {
            let s1 = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K512[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut o = [0u8; 64];
    for (i, x) in h.iter().enumerate() {
        o[8 * i..8 * i + 8].copy_from_slice(&x.to_be_bytes());
    }
    o
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Texto hexadecimal → bytes (`None` se for ímpar ou tiver caractere inválido).
pub fn de_hex(t: &str) -> Option<Vec<u8>> {
    let t = t.trim();
    if t.len() & 1 == 1 || !t.is_ascii() {
        return None;
    }
    (0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok()).collect()
}

// --------------------------------------------------------------------------- //
// Aritmética módulo p = 2^255 - 19 (números de 256 bits em 4 palavras, little-endian)
// --------------------------------------------------------------------------- //
type Fe = [u64; 4];

const P: Fe = [0xffff_ffff_ffff_ffed, 0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff, 0x7fff_ffff_ffff_ffff];
/// Ordem do grupo: 2^252 + 27742317777372353535851937790883648493.
const Q: Fe = [0x5812_631a_5cf5_d3ed, 0x14de_f9de_a2f7_9cd6, 0, 0x1000_0000_0000_0000];
/// p - 2 (para o inverso), (p + 3) / 8 (para a raiz) e (p - 1) / 4 (para a raiz de -1).
const EXP_INV: Fe = [0xffff_ffff_ffff_ffeb, 0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff, 0x7fff_ffff_ffff_ffff];
const EXP_RAIZ: Fe = [0xffff_ffff_ffff_fffe, 0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff, 0x0fff_ffff_ffff_ffff];
const EXP_M1: Fe = [0xffff_ffff_ffff_fffb, 0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff, 0x1fff_ffff_ffff_ffff];

fn maior_igual(a: &Fe, b: &Fe) -> bool {
    for i in (0..4).rev() {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

/// a - b, supondo a >= b.
fn sub_cru(a: &Fe, b: &Fe) -> Fe {
    let mut r = [0u64; 4];
    let mut emp = 0u64;
    for i in 0..4 {
        let (x, e1) = a[i].overflowing_sub(b[i]);
        let (y, e2) = x.overflowing_sub(emp);
        r[i] = y;
        emp = u64::from(e1 || e2);
    }
    r
}

fn reduz(mut a: Fe) -> Fe {
    while maior_igual(&a, &P) {
        a = sub_cru(&a, &P);
    }
    a
}

fn soma(a: &Fe, b: &Fe) -> Fe {
    let mut r = [0u64; 4];
    let mut c = 0u128;
    for i in 0..4 {
        let t = a[i] as u128 + b[i] as u128 + c;
        r[i] = t as u64;
        c = t >> 64;
    }
    reduz(r) // a, b < p < 2^255: a soma cabe em 256 bits
}

fn subtrai(a: &Fe, b: &Fe) -> Fe {
    if maior_igual(a, b) {
        sub_cru(a, b)
    } else {
        // a - b + p
        let mut r = [0u64; 4];
        let mut c = 0u128;
        for i in 0..4 {
            let t = a[i] as u128 + P[i] as u128 + c;
            r[i] = t as u64;
            c = t >> 64;
        }
        sub_cru(&r, b)
    }
}

fn mult(a: &Fe, b: &Fe) -> Fe {
    let mut r = [0u64; 8];
    for i in 0..4 {
        let mut c = 0u128;
        for j in 0..4 {
            let t = r[i + j] as u128 + (a[i] as u128) * (b[j] as u128) + c;
            r[i + j] = t as u64;
            c = t >> 64;
        }
        r[i + 4] = c as u64;
    }
    // 2^256 ≡ 38 (mod p): valor = baixo + 38 * alto
    let mut acc = [0u64; 5];
    let mut c = 0u128;
    for i in 0..4 {
        let t = r[i] as u128 + (r[i + 4] as u128) * 38 + c;
        acc[i] = t as u64;
        c = t >> 64;
    }
    acc[4] = c as u64;
    // 2^255 ≡ 19: dobra o que passa do bit 255
    let alto = (acc[4] << 1) | (acc[3] >> 63);
    acc[3] &= 0x7fff_ffff_ffff_ffff;
    let mut c = 19u128 * alto as u128;
    let mut out = [0u64; 4];
    for i in 0..4 {
        let t = acc[i] as u128 + c;
        out[i] = t as u64;
        c = t >> 64;
    }
    reduz(out)
}

fn potencia(base: &Fe, exp: &Fe) -> Fe {
    let mut r: Fe = [1, 0, 0, 0];
    for i in (0..4).rev() {
        for b in (0..64).rev() {
            r = mult(&r, &r);
            if (exp[i] >> b) & 1 == 1 {
                r = mult(&r, base);
            }
        }
    }
    r
}

fn inverso(x: &Fe) -> Fe {
    potencia(x, &EXP_INV)
}

fn pequeno(n: u64) -> Fe {
    [n, 0, 0, 0]
}

fn negativo(a: &Fe) -> Fe {
    subtrai(&[0; 4], a)
}

// --------------------------------------------------------------------------- //
// Curva Ed25519 (coordenadas estendidas, como no RFC 8032)
// --------------------------------------------------------------------------- //
#[derive(Clone, Copy)]
struct Ponto {
    x: Fe,
    y: Fe,
    z: Fe,
    t: Fe,
}

struct Curva {
    d: Fe,
    raiz_m1: Fe,
    g: Ponto,
}

impl Curva {
    fn nova() -> Curva {
        let d = mult(&negativo(&pequeno(121665)), &inverso(&pequeno(121666)));
        let raiz_m1 = potencia(&pequeno(2), &EXP_M1);
        let mut c = Curva { d, raiz_m1, g: Ponto { x: [0; 4], y: [0; 4], z: [1, 0, 0, 0], t: [0; 4] } };
        let gy = mult(&pequeno(4), &inverso(&pequeno(5)));
        let gx = c.recuperar_x(&gy, 0).unwrap_or([0; 4]);
        c.g = Ponto { x: gx, y: gy, z: [1, 0, 0, 0], t: mult(&gx, &gy) };
        c
    }

    fn recuperar_x(&self, y: &Fe, sinal: u64) -> Option<Fe> {
        if maior_igual(y, &P) {
            return None;
        }
        let y2 = mult(y, y);
        let x2 = mult(&subtrai(&y2, &[1, 0, 0, 0]), &inverso(&soma(&mult(&self.d, &y2), &[1, 0, 0, 0])));
        if x2 == [0; 4] {
            return if sinal == 1 { None } else { Some([0; 4]) };
        }
        let mut x = potencia(&x2, &EXP_RAIZ);
        if mult(&x, &x) != x2 {
            x = mult(&x, &self.raiz_m1);
        }
        if mult(&x, &x) != x2 {
            return None;
        }
        if (x[0] & 1) != sinal {
            x = subtrai(&P, &x);
        }
        Some(x)
    }

    fn somar(&self, a: &Ponto, b: &Ponto) -> Ponto {
        let aa = mult(&subtrai(&a.y, &a.x), &subtrai(&b.y, &b.x));
        let bb = mult(&soma(&a.y, &a.x), &soma(&b.y, &b.x));
        let cc = mult(&mult(&mult(&pequeno(2), &a.t), &b.t), &self.d);
        let dd = mult(&mult(&pequeno(2), &a.z), &b.z);
        let (e, f, g, h) = (subtrai(&bb, &aa), subtrai(&dd, &cc), soma(&dd, &cc), soma(&bb, &aa));
        Ponto { x: mult(&e, &f), y: mult(&g, &h), z: mult(&f, &g), t: mult(&e, &h) }
    }

    fn multiplicar(&self, s: &Fe, ponto: &Ponto) -> Ponto {
        let mut q = Ponto { x: [0; 4], y: [1, 0, 0, 0], z: [1, 0, 0, 0], t: [0; 4] };
        let mut p = *ponto;
        for palavra in s {
            for b in 0..64 {
                if (palavra >> b) & 1 == 1 {
                    q = self.somar(&q, &p);
                }
                p = self.somar(&p, &p);
            }
        }
        q
    }

    fn iguais(a: &Ponto, b: &Ponto) -> bool {
        mult(&a.x, &b.z) == mult(&b.x, &a.z) && mult(&a.y, &b.z) == mult(&b.y, &a.z)
    }

    fn descomprimir(&self, s: &[u8]) -> Option<Ponto> {
        if s.len() != 32 {
            return None;
        }
        let y = de_bytes(s);
        let sinal = y[3] >> 63;
        let mut y = y;
        y[3] &= 0x7fff_ffff_ffff_ffff;
        let x = self.recuperar_x(&y, sinal)?;
        Some(Ponto { x, y, z: [1, 0, 0, 0], t: mult(&x, &y) })
    }
}

fn de_bytes(b: &[u8]) -> Fe {
    let mut r = [0u64; 4];
    for (i, w) in r.iter_mut().enumerate() {
        let mut o = [0u8; 8];
        o.copy_from_slice(&b[8 * i..8 * i + 8]);
        *w = u64::from_le_bytes(o);
    }
    r
}

/// Os 512 bits do hash (little-endian) módulo Q, por divisão bit a bit (rápido o bastante: roda uma vez).
fn hash_mod_q(h: &[u8; 64]) -> Fe {
    let mut r: Fe = [0; 4];
    for byte in h.iter().rev() {
        for b in (0..8).rev() {
            // r = 2r + bit  (r < Q < 2^253, então cabe)
            let mut c = (byte >> b) & 1;
            for w in r.iter_mut() {
                let novo = (*w << 1) | u64::from(c);
                c = (*w >> 63) as u8;
                *w = novo;
            }
            if maior_igual(&r, &Q) {
                r = sub_cru(&r, &Q);
            }
        }
    }
    r
}

/// `true` só se `assinatura` (64 bytes) foi feita, com a chave privada de `publica` (32 bytes), sobre `mensagem`.
pub fn ed25519_verificar(publica: &[u8], mensagem: &[u8], assinatura: &[u8]) -> bool {
    if publica.len() != 32 || assinatura.len() != 64 {
        return false;
    }
    let c = Curva::nova();
    let (Some(a), Some(r)) = (c.descomprimir(publica), c.descomprimir(&assinatura[..32])) else { return false };
    let s = de_bytes(&assinatura[32..]);
    if maior_igual(&s, &Q) {
        return false;
    }
    let mut entrada = Vec::with_capacity(64 + mensagem.len());
    entrada.extend(&assinatura[..32]);
    entrada.extend(publica);
    entrada.extend(mensagem);
    let h = hash_mod_q(&sha512(&entrada));
    Curva::iguais(&c.multiplicar(&s, &c.g), &c.somar(&r, &c.multiplicar(&h, &a)))
}

/// Como `ed25519_verificar`, com chave e assinatura em hexadecimal (como vêm no manifesto).
pub fn ed25519_verificar_hex(publica_hex: &str, mensagem: &[u8], assinatura_hex: &str) -> bool {
    match (de_hex(publica_hex), de_hex(assinatura_hex)) {
        (Some(p), Some(s)) => ed25519_verificar(&p, mensagem, &s),
        _ => false,
    }
}

fn para_bytes(f: &Fe) -> [u8; 32] {
    let mut b = [0u8; 32];
    for (i, w) in f.iter().enumerate() {
        b[8 * i..8 * i + 8].copy_from_slice(&w.to_le_bytes());
    }
    b
}

impl Curva {
    fn comprimir(&self, p: &Ponto) -> [u8; 32] {
        let zi = inverso(&p.z);
        let (x, mut y) = (mult(&p.x, &zi), mult(&p.y, &zi));
        y[3] |= (x[0] & 1) << 63;
        para_bytes(&y)
    }
}

/// Soma módulo Q (os dois lados já são menores que Q).
fn soma_q(a: &Fe, b: &Fe) -> Fe {
    let mut r: Fe = [0; 4];
    let mut c = false;
    for i in 0..4 {
        let (v1, c1) = a[i].overflowing_add(b[i]);
        let (v2, c2) = v1.overflowing_add(u64::from(c));
        r[i] = v2;
        c = c1 || c2;
    }
    if maior_igual(&r, &Q) {
        r = sub_cru(&r, &Q);
    }
    r
}

/// (a · b) módulo Q; `a` e `b` já reduzidos.
fn mult_q(a: &Fe, b: &Fe) -> Fe {
    let mut r: Fe = [0; 4];
    for palavra in a.iter().rev() {
        for bit in (0..64).rev() {
            r = soma_q(&r, &r);
            if (palavra >> bit) & 1 == 1 {
                r = soma_q(&r, b);
            }
        }
    }
    r
}

/// (segredo `a` já "preso" como manda o RFC 8032, prefixo de 32 bytes) a partir da semente de 32 bytes.
fn expandir(semente: &[u8]) -> (Fe, [u8; 32]) {
    let h = sha512(semente);
    let mut a = de_bytes(&h[..32]);
    a[0] &= !7;
    a[3] = (a[3] & 0x3fff_ffff_ffff_ffff) | 0x4000_0000_0000_0000;
    let mut prefixo = [0u8; 32];
    prefixo.copy_from_slice(&h[32..]);
    (a, prefixo)
}

/// Chave pública (32 bytes) da chave privada (semente de 32 bytes). Só para quem publica versões:
/// o programa dos usuários apenas verifica.
pub fn ed25519_chave_publica(semente: &[u8]) -> Option<[u8; 32]> {
    if semente.len() != 32 {
        return None;
    }
    let c = Curva::nova();
    let (a, _) = expandir(semente);
    Some(c.comprimir(&c.multiplicar(&a, &c.g)))
}

/// Assina `mensagem` (RFC 8032). `None` se a semente não tem 32 bytes.
pub fn ed25519_assinar(semente: &[u8], mensagem: &[u8]) -> Option<[u8; 64]> {
    if semente.len() != 32 {
        return None;
    }
    let c = Curva::nova();
    let (a, prefixo) = expandir(semente);
    let publica = c.comprimir(&c.multiplicar(&a, &c.g));
    let mut e1 = prefixo.to_vec();
    e1.extend(mensagem);
    let r = hash_mod_q(&sha512(&e1));
    let grande_r = c.comprimir(&c.multiplicar(&r, &c.g));
    let mut e2 = grande_r.to_vec();
    e2.extend(publica);
    e2.extend(mensagem);
    let h = hash_mod_q(&sha512(&e2));
    let mut a_bytes = [0u8; 64];
    a_bytes[..32].copy_from_slice(&para_bytes(&a));
    let a_q = hash_mod_q(&a_bytes);
    let s = soma_q(&r, &mult_q(&h, &a_q));
    let mut saida = [0u8; 64];
    saida[..32].copy_from_slice(&grande_r);
    saida[32..].copy_from_slice(&para_bytes(&s));
    Some(saida)
}

#[cfg(test)]
mod testes_internos {
    use super::*;

    #[test]
    fn aritmetica_do_campo() {
        let a = pequeno(123456789);
        assert_eq!(mult(&a, &inverso(&a)), [1, 0, 0, 0]);
        let raiz = potencia(&pequeno(2), &EXP_M1);
        assert_eq!(mult(&raiz, &raiz), subtrai(&P, &[1, 0, 0, 0]), "raiz de -1 ao quadrado é -1");
        assert_eq!(soma(&subtrai(&P, &[1, 0, 0, 0]), &[1, 0, 0, 0]), [0; 4]);
        assert_eq!(subtrai(&[0; 4], &[1, 0, 0, 0]), subtrai(&P, &[1, 0, 0, 0]));
    }

    #[test]
    fn assinatura_bate_com_os_vetores_do_rfc_8032() {
        let casos = [
            ("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60", "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a", "", "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"),
            ("4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb", "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c", "72", "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00"),
        ];
        for (semente, publica, msg, assin) in casos {
            let semente = de_hex(semente).unwrap();
            let msg = de_hex(msg).unwrap();
            assert_eq!(hex(&ed25519_chave_publica(&semente).unwrap()), publica);
            let a = ed25519_assinar(&semente, &msg).unwrap();
            assert_eq!(hex(&a), assin);
            assert!(ed25519_verificar_hex(publica, &msg, assin));
        }
        assert!(ed25519_assinar(&[1, 2, 3], b"x").is_none());
    }

    #[test]
    fn hashes_conhecidos() {
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&sha512(b"abc"))[..32], *"ddaf35a193617abacc417349ae204131");
    }
}
