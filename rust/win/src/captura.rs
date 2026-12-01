//! Captura de tela (GDI): devolve os pixels de uma região da tela como imagem BGR.

#![allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]

use crate::sistema::{achar_janela, limites_tela, retangulo_janela, Regiao};
use autoclick_core::png::Img;
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
};

/// Copia a região `(x, y, largura, altura)` da tela (coordenadas de tela, como as do mouse).
pub fn capturar(regiao: Regiao) -> Option<Img> {
    let (x, y, w, h) = regiao;
    if w <= 0 || h <= 0 || w > 16384 || h > 16384 {
        return None;
    }
    unsafe {
        let tela = GetDC(std::ptr::null_mut());
        if tela.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(tela);
        let bmp = CreateCompatibleBitmap(tela, w as i32, h as i32);
        let mut img = None;
        if !mem.is_null() && !bmp.is_null() {
            let antigo = SelectObject(mem, bmp);
            if BitBlt(mem, 0, 0, w as i32, h as i32, tela, x as i32, y as i32, SRCCOPY | CAPTUREBLT) != 0 {
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // de cima para baixo
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                };
                let mut buf = vec![0u8; (w * h * 4) as usize];
                let linhas = GetDIBits(mem, bmp, 0, h as u32, buf.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
                if linhas == h as i32 {
                    let mut o = Img::nova(w as usize, h as usize);
                    for (i, px) in buf.chunks_exact(4).enumerate() {
                        o.bgr[i * 3..i * 3 + 3].copy_from_slice(&px[..3]);
                    }
                    img = Some(o);
                }
            }
            SelectObject(mem, antigo);
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        if !mem.is_null() {
            DeleteDC(mem);
        }
        ReleaseDC(std::ptr::null_mut(), tela);
        img
    }
}

/// Captura a área da janela cujo título contém `titulo`; sem título (ou janela não achada/minimizada) devolve `None`.
pub fn capturar_janela(titulo: &str) -> Option<(Img, Regiao)> {
    let r = retangulo_janela(achar_janela(titulo)?)?;
    capturar(r).map(|i| (i, r))
}

/// Captura a tela inteira (área virtual de todos os monitores).
pub fn capturar_tudo() -> Option<(Img, Regiao)> {
    let reg = limites_tela();
    capturar(reg).map(|i| (i, reg))
}
