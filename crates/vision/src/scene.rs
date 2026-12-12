//! Thread-safe `Scene` with `Arc<OnceLock<...>>` caching for gray planes, downscaled pyramids, and integral tables.
//! Color BGR planes are extracted lazily only for small candidate ROIs instead of eagerly for the entire frame.

use crate::image_io::BgrImage;
use std::sync::{Arc, OnceLock};

#[derive(Clone)]
pub struct Plane {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

impl Plane {
    #[must_use]
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            v: vec![0.0; w * h],
        }
    }
}

pub struct IntegralTables {
    pub iw: usize,
    pub sum: Vec<f64>,
    pub sum_sq: Vec<f64>,
}

impl IntegralTables {
    #[must_use]
    pub fn compute(p: &Plane) -> Self {
        let (iw, ih) = (p.w + 1, p.h + 1);
        let mut sum = vec![0.0f64; iw * ih];
        let mut sum_sq = vec![0.0f64; iw * ih];
        for y in 0..p.h {
            let mut row_s = 0.0f64;
            let mut row_sq = 0.0f64;
            for x in 0..p.w {
                let v = f64::from(p.v[y * p.w + x]);
                row_s += v;
                row_sq += v * v;
                let dst = (y + 1) * iw + x + 1;
                let above = y * iw + x + 1;
                sum[dst] = sum[above] + row_s;
                sum_sq[dst] = sum_sq[above] + row_sq;
            }
        }
        Self { iw, sum, sum_sq }
    }
}

pub struct CachedPlane {
    pub plane: Plane,
    integrals: OnceLock<IntegralTables>,
}

impl CachedPlane {
    #[must_use]
    pub fn new(plane: Plane) -> Self {
        Self {
            plane,
            integrals: OnceLock::new(),
        }
    }

    pub fn integrals(&self) -> &IntegralTables {
        self.integrals
            .get_or_init(|| IntegralTables::compute(&self.plane))
    }

    #[must_use]
    pub fn has_cached_integrals(&self) -> bool {
        self.integrals.get().is_some()
    }
}

#[must_use]
pub fn bgr_planes(img: &BgrImage) -> [Plane; 3] {
    let mut b = Plane::new(img.w, img.h);
    let mut g = Plane::new(img.w, img.h);
    let mut r = Plane::new(img.w, img.h);
    for (i, px) in img.bgr.as_chunks::<3>().0.iter().enumerate() {
        b.v[i] = f32::from(px[0]);
        g.v[i] = f32::from(px[1]);
        r.v[i] = f32::from(px[2]);
    }
    [b, g, r]
}

/// Extract 3 BGR `CachedPlane`s only for the candidate ROI `[x0..x0+w, y0..y0+h]`.
#[must_use]
pub fn crop_bgr_planes(
    img: &BgrImage,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
) -> [CachedPlane; 3] {
    let mut b = Plane::new(w, h);
    let mut g = Plane::new(w, h);
    let mut r = Plane::new(w, h);
    for j in 0..h {
        let row_start = ((y0 + j) * img.w + x0) * 3;
        let row_bytes = &img.bgr[row_start..row_start + w * 3];
        let dst_row = j * w;
        for (x, px) in row_bytes.as_chunks::<3>().0.iter().enumerate() {
            let idx = dst_row + x;
            b.v[idx] = f32::from(px[0]);
            g.v[idx] = f32::from(px[1]);
            r.v[idx] = f32::from(px[2]);
        }
    }
    [
        CachedPlane::new(b),
        CachedPlane::new(g),
        CachedPlane::new(r),
    ]
}

#[must_use]
pub fn to_gray(img: &BgrImage) -> Plane {
    let mut g = Plane::new(img.w, img.h);
    for (i, px) in img.bgr.as_chunks::<3>().0.iter().enumerate() {
        let v =
            (u32::from(px[0]) * 1868 + u32::from(px[1]) * 9617 + u32::from(px[2]) * 4899 + 8192)
                >> 14;
        g.v[i] = v as f32;
    }
    g
}

#[must_use]
pub fn round_even(x: f64) -> usize {
    x.round_ties_even().max(0.0) as usize
}

#[must_use]
pub fn resize_plane(p: &Plane, w2: usize, h2: usize) -> Plane {
    let (w2, h2) = (w2.max(1), h2.max(1));
    let mut out = Plane::new(w2, h2);
    let (fx, fy) = (p.w as f64 / w2 as f64, p.h as f64 / h2 as f64);
    if fx >= 1.0 && fy >= 1.0 {
        for y in 0..h2 {
            let (y0, y1) = (y as f64 * fy, (y + 1) as f64 * fy);
            for x in 0..w2 {
                let (x0, x1) = (x as f64 * fx, (x + 1) as f64 * fx);
                let (mut sum, mut weight) = (0.0f64, 0.0f64);
                let mut j = y0.floor() as usize;
                while (j as f64) < y1 && j < p.h {
                    let wy = (y1.min((j + 1) as f64) - y0.max(j as f64)).max(0.0);
                    let mut i = x0.floor() as usize;
                    while (i as f64) < x1 && i < p.w {
                        let wx = (x1.min((i + 1) as f64) - x0.max(i as f64)).max(0.0);
                        sum += f64::from(p.v[j * p.w + i]) * wx * wy;
                        weight += wx * wy;
                        i += 1;
                    }
                    j += 1;
                }
                out.v[y * w2 + x] = if weight > 0.0 {
                    (sum / weight).round() as f32
                } else {
                    0.0
                };
            }
        }
    } else {
        for y in 0..h2 {
            let sy = ((y as f64 + 0.5) * fy - 0.5).clamp(0.0, (p.h - 1) as f64);
            let (j0, ty) = (sy.floor() as usize, sy.fract());
            let j1 = (j0 + 1).min(p.h - 1);
            for x in 0..w2 {
                let sx = ((x as f64 + 0.5) * fx - 0.5).clamp(0.0, (p.w - 1) as f64);
                let (i0, tx) = (sx.floor() as usize, sx.fract());
                let i1 = (i0 + 1).min(p.w - 1);
                let a =
                    f64::from(p.v[j0 * p.w + i0]) * (1.0 - tx) + f64::from(p.v[j0 * p.w + i1]) * tx;
                let b =
                    f64::from(p.v[j1 * p.w + i0]) * (1.0 - tx) + f64::from(p.v[j1 * p.w + i1]) * tx;
                out.v[y * w2 + x] = (a * (1.0 - ty) + b * ty).round() as f32;
            }
        }
    }
    out
}

#[must_use]
pub fn resize_image(img: &BgrImage, scale: f64) -> Option<BgrImage> {
    if (scale - 1.0).abs() < 0.005 {
        return Some(img.clone());
    }
    let (w, h) = (
        round_even(img.w as f64 * scale),
        round_even(img.h as f64 * scale),
    );
    if w < 8 || h < 8 {
        return None;
    }
    let planes: Vec<Plane> = bgr_planes(img)
        .iter()
        .map(|p| resize_plane(p, w, h))
        .collect();
    let mut out = BgrImage::new(w, h);
    for i in 0..w * h {
        for (c, plane) in planes.iter().enumerate() {
            out.bgr[i * 3 + c] = plane.v[i].clamp(0.0, 255.0) as u8;
        }
    }
    Some(out)
}

pub struct Scene {
    pub img: BgrImage,
    pub gray: Arc<CachedPlane>,
    half_gray: Arc<OnceLock<Arc<CachedPlane>>>,
    quarter_gray: Arc<OnceLock<Arc<CachedPlane>>>,
}

impl Scene {
    #[must_use]
    pub fn new(img: BgrImage) -> Self {
        let gray = Arc::new(CachedPlane::new(to_gray(&img)));
        Self {
            img,
            gray,
            half_gray: Arc::new(OnceLock::new()),
            quarter_gray: Arc::new(OnceLock::new()),
        }
    }

    #[must_use]
    pub fn reduced_gray(&self, factor: usize) -> Arc<CachedPlane> {
        let slot = if factor == 4 {
            &self.quarter_gray
        } else {
            &self.half_gray
        };
        slot.get_or_init(|| {
            let p = resize_plane(
                &self.gray.plane,
                round_even(self.gray.plane.w as f64 / factor as f64),
                round_even(self.gray.plane.h as f64 / factor as f64),
            );
            Arc::new(CachedPlane::new(p))
        })
        .clone()
    }
}
