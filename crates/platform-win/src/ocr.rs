//! Windows Media OCR (`Windows.Media.Ocr`) with cached `OcrEngine`.

use autoclick_domain::text::OcrWord;
use autoclick_vision::image_io::BgrImage;
use std::sync::Mutex;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

static CACHED_ENGINE: Mutex<Option<OcrEngine>> = Mutex::new(None);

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

fn read_pass(motor: &OcrEngine, img: &BgrImage, divisor: f64) -> Result<Vec<Vec<OcrWord>>, String> {
    let mut bytes = Vec::with_capacity(img.w * img.h * 4);
    for px in img.bgr.as_chunks::<3>().0 {
        bytes.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    let writer = DataWriter::new().map_err(|e| win_err(&e))?;
    writer.WriteBytes(&bytes).map_err(|e| win_err(&e))?;
    let buffer = writer.DetachBuffer().map_err(|e| win_err(&e))?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        img.w as i32,
        img.h as i32,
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

fn upscale_2x(img: &BgrImage) -> BgrImage {
    let nw = img.w * 2;
    let nh = img.h * 2;
    let mut bgr = vec![0u8; nw * nh * 3];
    for y in 0..nh {
        let sy = y / 2;
        for x in 0..nw {
            let sx = x / 2;
            let si = (sy * img.w + sx) * 3;
            let di = (y * nw + x) * 3;
            bgr[di..di + 3].copy_from_slice(&img.bgr[si..si + 3]);
        }
    }
    BgrImage { w: nw, h: nh, bgr }
}

pub fn read_lines(img: &BgrImage) -> Result<Vec<Vec<OcrWord>>, String> {
    // SAFETY: Initializing WinRT multithreaded apartment; benign if already initialized.
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let motor = get_engine()?;
    let limite = OcrEngine::MaxImageDimension().unwrap_or(2600) as usize;
    let (base, divisor) = if img.w.max(img.h) * 2 <= limite.min(4000) {
        (upscale_2x(img), 2.0)
    } else {
        (img.clone(), 1.0)
    };
    if base.w.max(base.h) > limite {
        return Err(format!(
            "A imagem é grande demais para o OCR do Windows ({}×{}; máximo {limite}). Use uma janela menor.",
            base.w, base.h
        ));
    }
    let mut linhas = read_pass(&motor, &base, divisor)?;
    let mut invertida = base;
    for b in &mut invertida.bgr {
        *b = 255 - *b;
    }
    linhas.extend(read_pass(&motor, &invertida, divisor)?);
    Ok(linhas)
}
