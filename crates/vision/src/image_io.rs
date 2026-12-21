//! PNG decoding/encoding backed by `image` crate with OpenCV-compatible BGR8 layout.

use autoclick_domain::scanner::FrameImage;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ColorType, DynamicImage, ImageEncoder, ImageFormat};
use std::fmt;
use std::io::Cursor;

#[derive(Clone, PartialEq, Eq)]
pub struct BgrImage {
    pub w: usize,
    pub h: usize,
    pub bgr: Vec<u8>,
}

impl fmt::Debug for BgrImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BgrImage({}x{})", self.w, self.h)
    }
}

impl BgrImage {
    #[must_use]
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            bgr: vec![0; w * h * 3],
        }
    }

    #[must_use]
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.bgr[i], self.bgr[i + 1], self.bgr[i + 2]]
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, p: [u8; 3]) {
        let i = (y * self.w + x) * 3;
        self.bgr[i..i + 3].copy_from_slice(&p);
    }

    #[must_use]
    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Self {
        let (x1, y1) = ((x + w).min(self.w), (y + h).min(self.h));
        let (x, y) = (x.min(self.w), y.min(self.h));
        let mut out = Self::new(x1 - x, y1 - y);
        for j in y..y1 {
            let (a, b) = ((j * self.w + x) * 3, (j * self.w + x1) * 3);
            let d = (j - y) * out.w * 3;
            out.bgr[d..d + (b - a)].copy_from_slice(&self.bgr[a..b]);
        }
        out
    }

    #[must_use]
    pub fn into_frame_image(self) -> FrameImage {
        FrameImage {
            w: self.w,
            h: self.h,
            bgr: self.bgr,
        }
    }

    #[must_use]
    pub fn to_frame_image(&self) -> FrameImage {
        FrameImage {
            w: self.w,
            h: self.h,
            bgr: self.bgr.clone(),
        }
    }

    #[must_use]
    pub fn from_frame_image_owned(frame: FrameImage) -> Self {
        Self {
            w: frame.w,
            h: frame.h,
            bgr: frame.bgr,
        }
    }

    #[must_use]
    pub fn from_frame_image(frame: &FrameImage) -> Self {
        Self {
            w: frame.w,
            h: frame.h,
            bgr: frame.bgr.clone(),
        }
    }
}

pub fn decode_png(data: &[u8]) -> Result<BgrImage, String> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("o arquivo não é um PNG válido".into());
    }
    let dyn_img = image::load_from_memory_with_format(data, ImageFormat::Png)
        .map_err(|e| format!("falha ao ler PNG: {e}"))?;
    Ok(dynamic_to_bgr(dyn_img))
}

fn dynamic_to_bgr(img: DynamicImage) -> BgrImage {
    let rgb = img.into_rgb8();
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    let mut raw = rgb.into_raw();
    for px in raw.as_chunks_mut::<3>().0 {
        px.swap(0, 2);
    }
    BgrImage { w, h, bgr: raw }
}

pub fn encode_png(img: &BgrImage) -> Result<Vec<u8>, String> {
    let mut rgb = Vec::with_capacity(img.bgr.len());
    for px in img.bgr.as_chunks::<3>().0 {
        rgb.extend_from_slice(&[px[2], px[1], px[0]]);
    }
    let mut out = Vec::new();
    let encoder = PngEncoder::new_with_quality(
        Cursor::new(&mut out),
        CompressionType::Fast,
        FilterType::Sub,
    );
    encoder
        .write_image(&rgb, img.w as u32, img.h as u32, ColorType::Rgb8.into())
        .map_err(|e| format!("falha ao gravar PNG: {e}"))?;
    Ok(out)
}
