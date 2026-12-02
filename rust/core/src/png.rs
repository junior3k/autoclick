//! Leitura e escrita de PNG sem bibliotecas: inflate (zlib), filtros e cores comuns; o que sai é BGR de 8 bits,
//! o mesmo formato que o OpenCV usa no Python. Não lê PNG entrelaçado nem JPEG (devolve erro claro).

use std::fmt;

/// Imagem BGR (3 bytes por pixel, linhas coladas).
#[derive(Clone, PartialEq, Eq)]
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub bgr: Vec<u8>,
}

impl fmt::Debug for Img {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Img({}x{})", self.w, self.h)
    }
}

impl Img {
    pub fn nova(w: usize, h: usize) -> Img {
        Img { w, h, bgr: vec![0; w * h * 3] }
    }
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.bgr[i], self.bgr[i + 1], self.bgr[i + 2]]
    }
    pub fn definir(&mut self, x: usize, y: usize, p: [u8; 3]) {
        let i = (y * self.w + x) * 3;
        self.bgr[i..i + 3].copy_from_slice(&p);
    }
    /// Recorte (limitado às bordas).
    pub fn recorte(&self, x: usize, y: usize, w: usize, h: usize) -> Img {
        let (x1, y1) = ((x + w).min(self.w), (y + h).min(self.h));
        let (x, y) = (x.min(self.w), y.min(self.h));
        let mut o = Img::nova(x1 - x, y1 - y);
        for j in y..y1 {
            let (a, b) = ((j * self.w + x) * 3, (j * self.w + x1) * 3);
            let d = (j - y) * o.w * 3;
            o.bgr[d..d + (b - a)].copy_from_slice(&self.bgr[a..b]);
        }
        o
    }
}

// --------------------------------------------------------------------------- //
// inflate
// --------------------------------------------------------------------------- //
struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    buf: u32,
    n: u32,
}

impl Bits<'_> {
    fn bits(&mut self, k: u32) -> Result<u32, String> {
        while self.n < k {
            let b = *self.d.get(self.pos).ok_or("PNG truncado")?;
            self.pos += 1;
            self.buf |= u32::from(b) << self.n;
            self.n += 8;
        }
        let v = if k == 0 { 0 } else { self.buf & ((1u32 << k) - 1) };
        self.buf = if k >= 32 { 0 } else { self.buf >> k };
        self.n -= k;
        Ok(v)
    }
}

struct Huff {
    cont: [u16; 16],
    simbolos: Vec<u16>,
}

impl Huff {
    fn novo(comprimentos: &[u8]) -> Huff {
        let mut cont = [0u16; 16];
        for &c in comprimentos {
            cont[c as usize] += 1;
        }
        cont[0] = 0;
        let mut desl = [0u16; 16];
        for i in 1..16 {
            desl[i] = desl[i - 1] + cont[i - 1];
        }
        let mut simbolos = vec![0u16; comprimentos.len()];
        for (s, &c) in comprimentos.iter().enumerate() {
            if c != 0 {
                simbolos[desl[c as usize] as usize] = s as u16;
                desl[c as usize] += 1;
            }
        }
        Huff { cont, simbolos }
    }
    fn ler(&self, b: &mut Bits) -> Result<u16, String> {
        let (mut codigo, mut primeiro, mut indice) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            codigo |= b.bits(1)? as i32;
            let c = i32::from(self.cont[len]);
            if codigo - c < primeiro {
                return Ok(self.simbolos[(indice + (codigo - primeiro)) as usize]);
            }
            indice += c;
            primeiro = (primeiro + c) << 1;
            codigo <<= 1;
        }
        Err("PNG inválido (código de Huffman)".into())
    }
}

const BASE_LEN: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const EXTRA_LEN: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const BASE_DIST: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const EXTRA_DIST: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// Descomprime dados "deflate" puros.
pub fn inflar(dados: &[u8], limite: usize) -> Result<Vec<u8>, String> {
    let mut b = Bits { d: dados, pos: 0, buf: 0, n: 0 };
    let mut o: Vec<u8> = Vec::new();
    loop {
        let ultimo = b.bits(1)?;
        match b.bits(2)? {
            0 => {
                b.buf = 0;
                b.n = 0;
                let p = b.pos;
                let cab = dados.get(p..p + 4).ok_or("PNG truncado")?;
                let len = usize::from(cab[0]) | (usize::from(cab[1]) << 8);
                let bloco = dados.get(p + 4..p + 4 + len).ok_or("PNG truncado")?;
                o.extend_from_slice(bloco);
                b.pos = p + 4 + len;
            }
            t @ (1 | 2) => {
                let (lit, dist) = if t == 1 {
                    let mut l = [8u8; 288];
                    l[144..256].fill(9);
                    l[256..280].fill(7);
                    (Huff::novo(&l), Huff::novo(&[5u8; 30]))
                } else {
                    let (nlen, ndist, ncod) = (b.bits(5)? as usize + 257, b.bits(5)? as usize + 1, b.bits(4)? as usize + 4);
                    const ORDEM: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    let mut cl = [0u8; 19];
                    for &i in ORDEM.iter().take(ncod) {
                        cl[i] = b.bits(3)? as u8;
                    }
                    let hc = Huff::novo(&cl);
                    let mut comp = vec![0u8; nlen + ndist];
                    let mut i = 0;
                    while i < nlen + ndist {
                        let s = hc.ler(&mut b)?;
                        if s < 16 {
                            comp[i] = s as u8;
                            i += 1;
                        } else {
                            let (v, rep) = match s {
                                16 => (*comp.get(i.wrapping_sub(1)).ok_or("PNG inválido")?, 3 + b.bits(2)? as usize),
                                17 => (0, 3 + b.bits(3)? as usize),
                                _ => (0, 11 + b.bits(7)? as usize),
                            };
                            if i + rep > nlen + ndist {
                                return Err("PNG inválido (tabela)".into());
                            }
                            comp[i..i + rep].fill(v);
                            i += rep;
                        }
                    }
                    (Huff::novo(&comp[..nlen]), Huff::novo(&comp[nlen..]))
                };
                loop {
                    let s = lit.ler(&mut b)? as usize;
                    if s < 256 {
                        o.push(s as u8);
                    } else if s == 256 {
                        break;
                    } else {
                        let s = s - 257;
                        if s >= 29 {
                            return Err("PNG inválido (comprimento)".into());
                        }
                        let len = usize::from(BASE_LEN[s]) + b.bits(u32::from(EXTRA_LEN[s]))? as usize;
                        let ds = dist.ler(&mut b)? as usize;
                        if ds >= 30 {
                            return Err("PNG inválido (distância)".into());
                        }
                        let d = usize::from(BASE_DIST[ds]) + b.bits(u32::from(EXTRA_DIST[ds]))? as usize;
                        if d > o.len() {
                            return Err("PNG inválido (distância)".into());
                        }
                        for _ in 0..len {
                            o.push(o[o.len() - d]);
                        }
                    }
                    if o.len() > limite {
                        return Err("imagem grande demais".into());
                    }
                }
            }
            _ => return Err("PNG inválido (bloco)".into()),
        }
        if o.len() > limite {
            return Err("imagem grande demais".into());
        }
        if ultimo == 1 {
            return Ok(o);
        }
    }
}

// --------------------------------------------------------------------------- //
// PNG
// --------------------------------------------------------------------------- //
const ASSINATURA: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (p, pa, pb, pc) = (i32::from(a) + i32::from(b) - i32::from(c), 0, 0, 0);
    let _ = (pa, pb, pc);
    let (da, db, dc) = ((p - i32::from(a)).abs(), (p - i32::from(b)).abs(), (p - i32::from(c)).abs());
    if da <= db && da <= dc {
        a
    } else if db <= dc {
        b
    } else {
        c
    }
}

/// Lê um PNG (não entrelaçado) e devolve BGR; a transparência é descartada, como o `cv2.imread` faz.
pub fn ler(dados: &[u8]) -> Result<Img, String> {
    if dados.len() < 8 || dados[..8] != ASSINATURA {
        return Err("não é um PNG (JPEG ainda não é lido: salve a imagem como PNG)".into());
    }
    let (mut p, mut ihdr, mut idat, mut paleta): (usize, Option<[u8; 13]>, Vec<u8>, Vec<u8>) = (8, None, Vec::new(), Vec::new());
    while p + 8 <= dados.len() {
        let len = u32::from_be_bytes([dados[p], dados[p + 1], dados[p + 2], dados[p + 3]]) as usize;
        let tipo = &dados[p + 4..p + 8];
        let corpo = dados.get(p + 8..p + 8 + len).ok_or("PNG truncado")?;
        match tipo {
            b"IHDR" if len == 13 => ihdr = Some(corpo.try_into().unwrap_or([0; 13])),
            b"PLTE" => paleta = corpo.to_vec(),
            b"IDAT" => idat.extend_from_slice(corpo),
            b"IEND" => break,
            _ => {}
        }
        p += 12 + len;
    }
    let h = ihdr.ok_or("PNG sem cabeçalho")?;
    let (w, alt) = (u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize, u32::from_be_bytes([h[4], h[5], h[6], h[7]]) as usize);
    let (prof, cor, entrelacado) = (h[8] as usize, h[9], h[12]);
    if entrelacado != 0 {
        return Err("PNG entrelaçado não é suportado: salve sem entrelaçamento".into());
    }
    if w == 0 || alt == 0 || w * alt > 50_000_000 {
        return Err("tamanho de imagem inválido".into());
    }
    let canais = match cor {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return Err("tipo de cor do PNG não suportado".into()),
    };
    if !matches!(prof, 1 | 2 | 4 | 8 | 16) || (cor != 0 && cor != 3 && prof < 8) {
        return Err("profundidade de cor do PNG não suportada".into());
    }
    let bits_pixel = canais * prof;
    let bpp = bits_pixel.div_ceil(8);
    let linha = (w * bits_pixel).div_ceil(8);
    if idat.len() < 6 {
        return Err("PNG sem dados".into());
    }
    let cru = inflar(&idat[2..], alt * (linha + 1) + 16)?;
    if cru.len() < alt * (linha + 1) {
        return Err("PNG truncado".into());
    }
    let mut img = vec![0u8; alt * linha];
    for y in 0..alt {
        let filtro = cru[y * (linha + 1)];
        let src = &cru[y * (linha + 1) + 1..(y + 1) * (linha + 1)];
        for i in 0..linha {
            let a = if i >= bpp { img[y * linha + i - bpp] } else { 0 };
            let b = if y > 0 { img[(y - 1) * linha + i] } else { 0 };
            let c = if y > 0 && i >= bpp { img[(y - 1) * linha + i - bpp] } else { 0 };
            let v = match filtro {
                0 => src[i],
                1 => src[i].wrapping_add(a),
                2 => src[i].wrapping_add(b),
                3 => src[i].wrapping_add(((u16::from(a) + u16::from(b)) / 2) as u8),
                4 => src[i].wrapping_add(paeth(a, b, c)),
                _ => return Err("filtro de PNG inválido".into()),
            };
            img[y * linha + i] = v;
        }
    }
    let mut o = Img::nova(w, alt);
    let amostra = |y: usize, idx: usize| -> u8 {
        // valor da amostra `idx` (contando canais) da linha y, levado a 8 bits
        let base = y * linha;
        match prof {
            8 => img[base + idx],
            16 => img[base + idx * 2],
            _ => {
                let bit = idx * prof;
                let byte = img[base + bit / 8];
                let sh = 8 - prof - (bit % 8);
                let v = (byte >> sh) & ((1u8 << prof) - 1);
                if cor == 3 { v } else { (u32::from(v) * 255 / ((1u32 << prof) - 1)) as u8 }
            }
        }
    };
    for y in 0..alt {
        for x in 0..w {
            let (r, g, b, a) = match cor {
                0 => {
                    let v = amostra(y, x);
                    (v, v, v, 255)
                }
                2 => (amostra(y, x * 3), amostra(y, x * 3 + 1), amostra(y, x * 3 + 2), 255),
                3 => {
                    let i = usize::from(amostra(y, x)) * 3;
                    let q = paleta.get(i..i + 3).ok_or("paleta do PNG inválida")?;
                    (q[0], q[1], q[2], 255)
                }
                4 => {
                    let v = amostra(y, x * 2);
                    (v, v, v, amostra(y, x * 2 + 1))
                }
                _ => (amostra(y, x * 4), amostra(y, x * 4 + 1), amostra(y, x * 4 + 2), amostra(y, x * 4 + 3)),
            };
            let _ = a; // o alfa é descartado, como no `cv2.imread` do Python
            o.definir(x, y, [b, g, r]);
        }
    }
    Ok(o)
}

// --------------------------------------------------------------------------- //
// escrita (sem compressão: serve para miniaturas e capturas mostradas na tela)
// --------------------------------------------------------------------------- //
pub(crate) fn crc32(dados: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in dados {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn adler32(dados: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in dados {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn bloco(fora: &mut Vec<u8>, tipo: &[u8; 4], corpo: &[u8]) {
    fora.extend((corpo.len() as u32).to_be_bytes());
    let mut t = tipo.to_vec();
    t.extend_from_slice(corpo);
    fora.extend_from_slice(&t);
    fora.extend(crc32(&t).to_be_bytes());
}

/// Escreve um PNG RGB (dados "stored", sem compressão).
pub fn escrever(img: &Img) -> Vec<u8> {
    let mut cru = Vec::with_capacity(img.h * (img.w * 3 + 1));
    for y in 0..img.h {
        cru.push(0);
        for x in 0..img.w {
            let [b, g, r] = img.pixel(x, y);
            cru.extend([r, g, b]);
        }
    }
    let mut z = vec![0x78, 0x01];
    let mut blocos = cru.chunks(65535).peekable();
    if blocos.peek().is_none() {
        z.extend([1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(c) = blocos.next() {
        z.push(u8::from(blocos.peek().is_none()));
        z.extend((c.len() as u16).to_le_bytes());
        z.extend((!(c.len() as u16)).to_le_bytes());
        z.extend_from_slice(c);
    }
    z.extend(adler32(&cru).to_be_bytes());
    let mut o = ASSINATURA.to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend((img.w as u32).to_be_bytes());
    ihdr.extend((img.h as u32).to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    bloco(&mut o, b"IHDR", &ihdr);
    bloco(&mut o, b"IDAT", &z);
    bloco(&mut o, b"IEND", &[]);
    o
}
