//! Windows Media OCR (`Windows.Media.Ocr`) with cached `OcrEngine`.

use autoclick_domain::text::OcrWord;
use autoclick_vision::image_io::BgrImage;
use std::sync::{Mutex, OnceLock};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

static CACHED_ENGINE: Mutex<Option<OcrEngine>> = Mutex::new(None);
static CACHED_MAX_DIM: OnceLock<usize> = OnceLock::new();

fn win_err(e: &windows::core::Error) -> String {
    format!("{} (0x{:08X})", e.message().trim(), e.code().0 as u32)
}

fn get_engine() -> Result<OcrEngine, String> {
    let mut guard = CACHED_ENGINE
        .lock()
        .map_err(|_| "OCR engine mutex poisoned".to_string())?;
    if let Some(ref eng) = *guard {
        return Ok(eng.clone());
    }
    let eng = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| {
        format!(
            "O Windows não tem o OCR para os seus idiomas ({}). Em Configurações › Hora e idioma › \
             Idioma e região, adicione o Português (Brasil) com o recurso de “reconhecimento óptico de caracteres”.",
            win_err(&e)
        )
    })?;
    *guard = Some(eng.clone());
    Ok(eng)
}

fn max_image_dim() -> usize {
    *CACHED_MAX_DIM.get_or_init(|| OcrEngine::MaxImageDimension().unwrap_or(2600) as usize)
}

#[inline]
fn bgr_to_gray_u8(px: &[u8; 3]) -> u8 {
    ((u32::from(px[0]) * 1868 + u32::from(px[1]) * 9617 + u32::from(px[2]) * 4899 + 8192) >> 14)
        as u8
}

/// Converts BGR to Gray8 (optionally fusing 2× nearest upscale) in a single buffer.
fn build_gray_buffer(img: &BgrImage, limite: usize, inverted: bool) -> (Vec<u8>, usize, usize, f64) {
    let upscale = img.w.max(img.h) * 2 <= limite.min(4000);
    if upscale {
        let nw = img.w * 2;
        let nh = img.h * 2;
        let mut gray = vec![0u8; nw * nh];
        for y in 0..img.h {
            let src_row = &img.bgr[y * img.w * 3..(y + 1) * img.w * 3];
            let dst_off0 = (y * 2) * nw;
            let dst_off1 = dst_off0 + nw;
            for (x, px) in src_row.as_chunks::<3>().0.iter().enumerate() {
                let g = bgr_to_gray_u8(px);
                let v = if inverted { 255 - g } else { g };
                gray[dst_off0 + x * 2] = v;
                gray[dst_off0 + x * 2 + 1] = v;
            }
            gray.copy_within(dst_off0..dst_off0 + nw, dst_off1);
        }
        (gray, nw, nh, 2.0)
    } else {
        let mut gray = Vec::with_capacity(img.w * img.h);
        for px in img.bgr.as_chunks::<3>().0 {
            let g = bgr_to_gray_u8(px);
            gray.push(if inverted { 255 - g } else { g });
        }
        (gray, img.w, img.h, 1.0)
    }
}

fn read_gray_pass(
    motor: &OcrEngine,
    gray: &[u8],
    w: usize,
    h: usize,
    divisor: f64,
) -> Result<Vec<Vec<OcrWord>>, String> {
    let writer = DataWriter::new().map_err(|e| win_err(&e))?;
    writer.WriteBytes(gray).map_err(|e| win_err(&e))?;
    let buffer = writer.DetachBuffer().map_err(|e| win_err(&e))?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Gray8,
        w as i32,
        h as i32,
    )
    .map_err(|e| win_err(&e))?;
    let resultado = motor
        .RecognizeAsync(&bitmap)
        .map_err(|e| win_err(&e))?
        .join()
        .map_err(|e| win_err(&e))?;
    let mut linhas = Vec::new();
    for linha in resultado.Lines().map_err(|e| win_err(&e))? {
        let mut palavras = Vec::new();
        for p in linha.Words().map_err(|e| win_err(&e))? {
            let texto = p.Text().map_err(|e| win_err(&e))?.to_string();
            let r = p.BoundingRect().map_err(|e| win_err(&e))?;
            if let Some(w) = OcrWord::new(
                &texto,
                (f64::from(r.X) / divisor) as i64,
                (f64::from(r.Y) / divisor) as i64,
                (f64::from(r.Width) / divisor) as i64,
                (f64::from(r.Height) / divisor) as i64,
            ) {
                palavras.push(w);
            }
        }
        if !palavras.is_empty() {
            linhas.push(palavras);
        }
    }
    Ok(linhas)
}

pub fn read_lines_pass(img: &BgrImage, inverted: bool) -> Result<Vec<Vec<OcrWord>>, String> {
    // SAFETY: Initializing WinRT multithreaded apartment; benign if already initialized.
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let motor = get_engine()?;
    let limite = max_image_dim();
    let (gray, w, h, divisor) = build_gray_buffer(img, limite, inverted);
    if w.max(h) > limite {
        return Err(format!(
            "A imagem é grande demais para o OCR do Windows ({w}×{h}; máximo {limite}). Use uma janela menor."
        ));
    }
    read_gray_pass(&motor, &gray, w, h, divisor)
}

pub fn read_lines(img: &BgrImage) -> Result<Vec<Vec<OcrWord>>, String> {
    // SAFETY: Initializing WinRT multithreaded apartment; benign if already initialized.
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let motor = get_engine()?;
    let limite = max_image_dim();
    let (mut gray, w, h, divisor) = build_gray_buffer(img, limite, false);
    if w.max(h) > limite {
        return Err(format!(
            "A imagem é grande demais para o OCR do Windows ({w}×{h}; máximo {limite}). Use uma janela menor."
        ));
    }
    let mut linhas = read_gray_pass(&motor, &gray, w, h, divisor)?;
    for b in &mut gray {
        *b = 255 - *b;
    }
    linhas.extend(read_gray_pass(&motor, &gray, w, h, divisor)?);
    Ok(linhas)
}
