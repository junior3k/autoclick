//! Leitura de texto na imagem pelo OCR que já vem no Windows 10/11 (`Windows.Media.Ocr`).
//! Sem instalar nada: usa os idiomas do perfil do usuário (para português, o pacote de idioma precisa estar instalado).

use autoclick_core::png::Img;
use autoclick_core::texto::Palavra;
use autoclick_core::visao::redimensionar_img;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

fn erro(e: &windows::core::Error) -> String {
    format!("{} (0x{:08X})", e.message().trim(), e.code().0 as u32)
}

fn motor() -> Result<OcrEngine, String> {
    match OcrEngine::TryCreateFromUserProfileLanguages() {
        Ok(m) => Ok(m),
        Err(e) => Err(format!(
            "O Windows não tem o OCR para os seus idiomas ({}). Em Configurações › Hora e idioma › Idioma e região, adicione o Português (Brasil) com o recurso de “reconhecimento óptico de caracteres”.",
            erro(&e)
        )),
    }
}

/// Uma leitura: imagem BGR → linhas de palavras (coordenadas da imagem recebida).
fn ler_uma(motor: &OcrEngine, img: &Img, divisor: f64) -> Result<Vec<Vec<Palavra>>, String> {
    let mut bytes = Vec::with_capacity(img.w * img.h * 4);
    for px in img.bgr.chunks(3) {
        bytes.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    let escritor = DataWriter::new().map_err(|e| erro(&e))?;
    escritor.WriteBytes(&bytes).map_err(|e| erro(&e))?;
    let buffer = escritor.DetachBuffer().map_err(|e| erro(&e))?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, img.w as i32, img.h as i32).map_err(|e| erro(&e))?;
    let resultado = motor.RecognizeAsync(&bitmap).map_err(|e| erro(&e))?.join().map_err(|e| erro(&e))?;
    let mut linhas = Vec::new();
    for linha in resultado.Lines().map_err(|e| erro(&e))? {
        let mut palavras = Vec::new();
        for p in linha.Words().map_err(|e| erro(&e))? {
            let texto = p.Text().map_err(|e| erro(&e))?.to_string();
            let r = p.BoundingRect().map_err(|e| erro(&e))?;
            let d = divisor;
            if let Some(w) = Palavra::nova(&texto, (f64::from(r.X) / d) as i64, (f64::from(r.Y) / d) as i64, (f64::from(r.Width) / d) as i64, (f64::from(r.Height) / d) as i64) {
                palavras.push(w);
            }
        }
        if !palavras.is_empty() {
            linhas.push(palavras);
        }
    }
    Ok(linhas)
}

/// Lê o texto da imagem em duas passadas (normal e invertida, para botões escuros), ampliando
/// imagens pequenas para o OCR enxergar melhor. Devolve as linhas de palavras já normalizadas.
pub fn ler_linhas(img: &Img) -> Result<Vec<Vec<Palavra>>, String> {
    unsafe {
        // Já pode estar iniciado (de outro jeito) nesta thread: o erro não importa.
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let motor = motor()?;
    let limite = OcrEngine::MaxImageDimension().unwrap_or(2600) as usize;
    let (base, divisor) = if img.w.max(img.h) * 2 <= limite.min(4000) {
        match redimensionar_img(img, 2.0) {
            Some(g) => (g, 2.0),
            None => (img.clone(), 1.0),
        }
    } else {
        (img.clone(), 1.0)
    };
    if base.w.max(base.h) > limite {
        return Err(format!("A imagem é grande demais para o OCR do Windows ({}×{}; máximo {limite}). Use uma janela menor.", base.w, base.h));
    }
    let mut linhas = ler_uma(&motor, &base, divisor)?;
    let mut invertida = base;
    for b in &mut invertida.bgr {
        *b = 255 - *b;
    }
    linhas.extend(ler_uma(&motor, &invertida, divisor)?);
    Ok(linhas)
}
