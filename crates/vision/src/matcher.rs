//! Normalized cross-correlation (`TM_CCOEFF_NORMED`) using runtime AVX2+FMA SIMD,
//! cached integral images, lazy color ROIs, and `VisionPool`.

use crate::image_io::BgrImage;
use crate::pool::VisionPool;
use crate::scene::{
    CachedPlane, IntegralTables, Plane, Scene, bgr_planes, crop_bgr_planes, resize_image,
    resize_plane, round_even, to_gray,
};
use autoclick_domain::vision_types::{LabeledHit, dedupe_hits};
use rayon::prelude::*;
use std::borrow::Borrow;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

pub struct CorrelationMap {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

#[must_use]
pub fn dot_product_scalar(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0.0f32; 8];
    let (ca, ra) = a.as_chunks::<8>();
    let (cb, rb) = b.as_chunks::<8>();
    for (x, y) in ca.iter().zip(cb) {
        for k in 0..8 {
            acc[k] += x[k] * y[k];
        }
    }
    let mut s: f32 = acc.iter().sum();
    for (x, y) in ra.iter().zip(rb) {
        s += x * y;
    }
    s
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[allow(unsafe_code)]
#[target_feature(enable = "avx2,fma")]
unsafe fn dot_product_avx2(a: &[f32], b: &[f32]) -> f32 {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::{
        _mm_add_ps, _mm_add_ss, _mm_cvtss_f32, _mm_movehl_ps, _mm_shuffle_ps, _mm256_add_ps,
        _mm256_castps256_ps128, _mm256_extractf128_ps, _mm256_fmadd_ps, _mm256_loadu_ps,
        _mm256_setzero_ps,
    };
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::{
        _mm_add_ps, _mm_add_ss, _mm_cvtss_f32, _mm_movehl_ps, _mm_shuffle_ps, _mm256_add_ps,
        _mm256_castps256_ps128, _mm256_extractf128_ps, _mm256_fmadd_ps, _mm256_loadu_ps,
        _mm256_setzero_ps,
    };

    let len = a.len().min(b.len());
    let pa = a.as_ptr();
    let pb = b.as_ptr();
    let mut i = 0usize;

    // SAFETY: All pointer reads are bounded by `len <= a.len().min(b.len())` and AVX2+FMA are enabled via target_feature.
    unsafe {
        let mut acc0 = _mm256_setzero_ps();
        let mut acc1 = _mm256_setzero_ps();
        while i + 16 <= len {
            let va0 = _mm256_loadu_ps(pa.add(i));
            let vb0 = _mm256_loadu_ps(pb.add(i));
            acc0 = _mm256_fmadd_ps(va0, vb0, acc0);
            let va1 = _mm256_loadu_ps(pa.add(i + 8));
            let vb1 = _mm256_loadu_ps(pb.add(i + 8));
            acc1 = _mm256_fmadd_ps(va1, vb1, acc1);
            i += 16;
        }
        acc0 = _mm256_add_ps(acc0, acc1);
        while i + 8 <= len {
            let va = _mm256_loadu_ps(pa.add(i));
            let vb = _mm256_loadu_ps(pb.add(i));
            acc0 = _mm256_fmadd_ps(va, vb, acc0);
            i += 8;
        }
        let lo = _mm256_castps256_ps128(acc0);
        let hi = _mm256_extractf128_ps(acc0, 1);
        let sum128 = _mm_add_ps(lo, hi);
        let hi64 = _mm_movehl_ps(sum128, sum128);
        let sum64 = _mm_add_ps(sum128, hi64);
        let hi32 = _mm_shuffle_ps(sum64, sum64, 0x55);
        let sum32 = _mm_add_ss(sum64, hi32);
        let mut s = _mm_cvtss_f32(sum32);
        while i < len {
            s += *pa.add(i) * *pb.add(i);
            i += 1;
        }
        s
    }
}

fn center_template(t: &[Plane]) -> (Vec<Plane>, f64) {
    let (tw, th) = (t[0].w, t[0].h);
    let n = (tw * th) as f64;
    let mut t0 = Vec::with_capacity(t.len());
    let mut norm2 = 0.0f64;
    for p in t {
        let m = p.v.iter().map(|&x| f64::from(x)).sum::<f64>() / n;
        let q = Plane {
            w: tw,
            h: th,
            v: p.v.iter().map(|&x| (f64::from(x) - m) as f32).collect(),
        };
        norm2 +=
            q.v.iter()
                .map(|&x| f64::from(x) * f64::from(x))
                .sum::<f64>();
        t0.push(q);
    }
    (t0, norm2)
}

#[allow(unsafe_code)]
#[inline]
fn correlate_gray_row_impl(
    y: usize,
    row: &mut [f32],
    bw: usize,
    tw: usize,
    th: usize,
    bv: &[f32],
    t0: &[f32],
    tbl: &IntegralTables,
    inv_n: f64,
    norm: f64,
    dot_fn: unsafe fn(&[f32], &[f32]) -> f32,
) {
    let iw = tbl.iw;
    let sum = &tbl.sum;
    let sum_sq = &tbl.sum_sq;
    let row_y = y * iw;
    let row_yth = (y + th) * iw;
    for (x, dst) in row.iter_mut().enumerate() {
        let a1 = sum[row_yth + x + tw] - sum[row_y + x + tw] - sum[row_yth + x] + sum[row_y + x];
        let a2 = sum_sq[row_yth + x + tw] - sum_sq[row_y + x + tw] - sum_sq[row_yth + x]
            + sum_sq[row_y + x];
        let var = a2 - a1 * a1 * inv_n;
        if var <= 1e-6 {
            *dst = 0.0;
            continue;
        }
        let mut dot = 0.0f32;
        for j in 0..th {
            let a = &t0[j * tw..(j + 1) * tw];
            let o = (y + j) * bw + x;
            // SAFETY: Either `dot_product_scalar` or `dot_product_avx2` after CPU feature detection.
            dot += unsafe { dot_fn(a, &bv[o..o + tw]) };
        }
        let den = norm * var.sqrt();
        *dst = if den > 1e-6 {
            (f64::from(dot) / den) as f32
        } else {
            0.0
        };
    }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[allow(unsafe_code)]
#[target_feature(enable = "avx2,fma")]
unsafe fn correlate_gray_row_avx2(
    y: usize,
    row: &mut [f32],
    bw: usize,
    tw: usize,
    th: usize,
    bv: &[f32],
    t0: &[f32],
    tbl: &IntegralTables,
    inv_n: f64,
    norm: f64,
) {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::{
        _mm256_broadcast_ss, _mm256_fmadd_ps, _mm256_loadu_ps, _mm256_setzero_ps, _mm256_storeu_ps,
    };
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::{
        _mm256_broadcast_ss, _mm256_fmadd_ps, _mm256_loadu_ps, _mm256_setzero_ps, _mm256_storeu_ps,
    };

    let iw = tbl.iw;
    let sum = &tbl.sum;
    let sum_sq = &tbl.sum_sq;
    let row_y = y * iw;
    let row_yth = (y + th) * iw;
    let mw = row.len();
    let mut x = 0usize;

    // SAFETY: All pointer accesses stay within `bv[(y+j)*bw + x + k .. + 8]` where `x + 8 <= mw = bw - tw + 1`,
    // so max index is `(y+th-1)*bw + (mw-8) + (tw-1) + 7 = (y+th-1)*bw + bw - 1 < bv.len()`.
    unsafe {
        let mut dots = [0.0f32; 8];
        let mut vars = [0.0f64; 8];
        while x + 8 <= mw {
            let mut any_nonzero = false;
            for (lane, slot) in vars.iter_mut().enumerate() {
                let xl = x + lane;
                let a1 = sum[row_yth + xl + tw] - sum[row_y + xl + tw] - sum[row_yth + xl]
                    + sum[row_y + xl];
                let a2 = sum_sq[row_yth + xl + tw] - sum_sq[row_y + xl + tw] - sum_sq[row_yth + xl]
                    + sum_sq[row_y + xl];
                let var = a2 - a1 * a1 * inv_n;
                *slot = var;
                if var > 1e-6 {
                    any_nonzero = true;
                }
            }
            if !any_nonzero {
                for dst in &mut row[x..x + 8] {
                    *dst = 0.0;
                }
                x += 8;
                continue;
            }
            let mut acc = _mm256_setzero_ps();
            let p_t0 = t0.as_ptr();
            let p_bv = bv.as_ptr();
            for j in 0..th {
                let t_row = p_t0.add(j * tw);
                let b_row = p_bv.add((y + j) * bw + x);
                for k in 0..tw {
                    let tv = _mm256_broadcast_ss(&*t_row.add(k));
                    let bv_vec = _mm256_loadu_ps(b_row.add(k));
                    acc = _mm256_fmadd_ps(tv, bv_vec, acc);
                }
            }
            _mm256_storeu_ps(dots.as_mut_ptr(), acc);
            for lane in 0..8 {
                let var = vars[lane];
                let val = if var <= 1e-6 {
                    0.0
                } else {
                    let den = norm * var.sqrt();
                    if den > 1e-6 {
                        let r = (f64::from(dots[lane]) / den) as f32;
                        if r.is_finite() { r } else { 0.0 }
                    } else {
                        0.0
                    }
                };
                row[x + lane] = val;
            }
            x += 8;
        }
    }

    // Scalar tail for remaining `< 8` positions.
    for (off, dst) in row[x..].iter_mut().enumerate() {
        let xl = x + off;
        let a1 =
            sum[row_yth + xl + tw] - sum[row_y + xl + tw] - sum[row_yth + xl] + sum[row_y + xl];
        let a2 = sum_sq[row_yth + xl + tw] - sum_sq[row_y + xl + tw] - sum_sq[row_yth + xl]
            + sum_sq[row_y + xl];
        let var = a2 - a1 * a1 * inv_n;
        if var <= 1e-6 {
            *dst = 0.0;
            continue;
        }
        let mut dot = 0.0f32;
        for j in 0..th {
            let a = &t0[j * tw..(j + 1) * tw];
            let o = (y + j) * bw + xl;
            // SAFETY: AVX2+FMA enabled via `#[target_feature]`.
            dot += unsafe { dot_product_avx2(a, &bv[o..o + tw]) };
        }
        let den = norm * var.sqrt();
        let val = if den > 1e-6 {
            let r = (f64::from(dot) / den) as f32;
            if r.is_finite() { r } else { 0.0 }
        } else {
            0.0
        };
        *dst = val;
    }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[allow(unsafe_code)]
#[target_feature(enable = "avx2,fma")]
unsafe fn correlate_bgr_row_avx2(
    y: usize,
    row: &mut [f32],
    bw: usize,
    tw: usize,
    th: usize,
    base_v: [&[f32]; 3],
    t0_v: [&[f32]; 3],
    integrals: [&IntegralTables; 3],
    inv_n: f64,
    norm: f64,
) {
    for (x, dst) in row.iter_mut().enumerate() {
        let mut var = 0.0f64;
        for tbl in integrals {
            let iw = tbl.iw;
            let row_y = y * iw;
            let row_yth = (y + th) * iw;
            let a1 = tbl.sum[row_yth + x + tw] - tbl.sum[row_y + x + tw] - tbl.sum[row_yth + x]
                + tbl.sum[row_y + x];
            let a2 =
                tbl.sum_sq[row_yth + x + tw] - tbl.sum_sq[row_y + x + tw] - tbl.sum_sq[row_yth + x]
                    + tbl.sum_sq[row_y + x];
            var += a2 - a1 * a1 * inv_n;
        }
        if var <= 1e-6 {
            *dst = 0.0;
            continue;
        }
        let mut num = 0.0f64;
        for c in 0..3 {
            let mut dot = 0.0f32;
            let bv = base_v[c];
            let tv = t0_v[c];
            for j in 0..th {
                let a = &tv[j * tw..(j + 1) * tw];
                let o = (y + j) * bw + x;
                // SAFETY: AVX2+FMA enabled via `#[target_feature]`, inlined directly.
                dot += unsafe { dot_product_avx2(a, &bv[o..o + tw]) };
            }
            num += f64::from(dot);
        }
        let den = norm * var.sqrt();
        let val = if den > 1e-6 {
            let r = (num / den) as f32;
            if r.is_finite() { r } else { 0.0 }
        } else {
            0.0
        };
        *dst = val;
    }
}

fn dot_product_scalar_fn(a: &[f32], b: &[f32]) -> f32 {
    dot_product_scalar(a, b)
}

#[allow(unsafe_code)]
fn correlate_gray_centered(
    base: &CachedPlane,
    t0: &[f32],
    tw: usize,
    th: usize,
    norm2: f64,
    parallel_rows: bool,
) -> Option<CorrelationMap> {
    let (bw, bh) = (base.plane.w, base.plane.h);
    if tw > bw || th > bh || tw == 0 || th == 0 {
        return None;
    }
    let (mw, mh) = (bw - tw + 1, bh - th + 1);
    let inv_n = 1.0 / (tw * th) as f64;
    let mut out = CorrelationMap {
        w: mw,
        h: mh,
        v: vec![0.0; mw * mh],
    };
    if norm2 < 1e-9 {
        return Some(out);
    }
    let norm = norm2.sqrt();
    let tbl = base.integrals();
    let bv = &base.plane.v;

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    let use_avx2 = is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma");
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    let use_avx2 = false;

    let run_row = |y: usize, row: &mut [f32]| {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        if use_avx2 {
            // SAFETY: Guarded by `is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma")`.
            unsafe {
                correlate_gray_row_avx2(y, row, bw, tw, th, bv, t0, tbl, inv_n, norm);
            }
            return;
        }
        correlate_gray_row_impl(
            y,
            row,
            bw,
            tw,
            th,
            bv,
            t0,
            tbl,
            inv_n,
            norm,
            dot_product_scalar_fn,
        );
        for v in row.iter_mut() {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
    };

    if parallel_rows && mh >= 32 && rayon::current_num_threads() > 1 {
        out.v
            .par_chunks_mut(mw)
            .enumerate()
            .for_each(|(y, row)| run_row(y, row));
    } else {
        for (y, row) in out.v.chunks_mut(mw).enumerate() {
            run_row(y, row);
        }
    }
    Some(out)
}

#[allow(unsafe_code)]
fn correlate_gray_max(
    base: &CachedPlane,
    t0: &[f32],
    tw: usize,
    th: usize,
    norm2: f64,
) -> Option<f32> {
    let (bw, bh) = (base.plane.w, base.plane.h);
    if tw > bw || th > bh || tw == 0 || th == 0 {
        return None;
    }
    if norm2 < 1e-9 {
        return Some(0.0);
    }
    let (mw, mh) = (bw - tw + 1, bh - th + 1);
    let inv_n = 1.0 / (tw * th) as f64;
    let norm = norm2.sqrt();
    let tbl = base.integrals();
    let bv = &base.plane.v;

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    let use_avx2 = is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma");
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    let use_avx2 = false;

    let mut row_buf = vec![0.0f32; mw];
    let mut max_v = f32::MIN;
    for y in 0..mh {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        if use_avx2 {
            // SAFETY: Guarded by runtime CPU feature detection.
            unsafe {
                correlate_gray_row_avx2(y, &mut row_buf, bw, tw, th, bv, t0, tbl, inv_n, norm);
            }
        } else {
            correlate_gray_row_impl(
                y,
                &mut row_buf,
                bw,
                tw,
                th,
                bv,
                t0,
                tbl,
                inv_n,
                norm,
                dot_product_scalar_fn,
            );
        }
        #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
        correlate_gray_row_impl(
            y,
            &mut row_buf,
            bw,
            tw,
            th,
            bv,
            t0,
            tbl,
            inv_n,
            norm,
            dot_product_scalar_fn,
        );
        for &v in &row_buf {
            if v.is_finite() && v > max_v {
                max_v = v;
            }
        }
    }
    Some(max_v)
}

#[allow(unsafe_code)]
#[must_use]
pub fn correlate_gray(base: &CachedPlane, t: &Plane) -> Option<CorrelationMap> {
    let (t0_vec, norm2) = center_template(std::slice::from_ref(t));
    correlate_gray_centered(base, &t0_vec[0].v, t.w, t.h, norm2, true)
}

#[allow(unsafe_code)]
fn correlate_bgr_best_pos(
    base: &[CachedPlane; 3],
    t0: &[Plane; 3],
    norm2: f64,
) -> Option<(f32, usize, usize)> {
    let (bw, bh, tw, th) = (base[0].plane.w, base[0].plane.h, t0[0].w, t0[0].h);
    if tw > bw || th > bh || tw == 0 || th == 0 {
        return None;
    }
    if norm2 < 1e-9 {
        return Some((0.0, 0, 0));
    }
    let (mw, mh) = (bw - tw + 1, bh - th + 1);
    let inv_n = 1.0 / (tw * th) as f64;
    let norm = norm2.sqrt();
    let integrals = [
        base[0].integrals(),
        base[1].integrals(),
        base[2].integrals(),
    ];
    let base_v = [
        &base[0].plane.v[..],
        &base[1].plane.v[..],
        &base[2].plane.v[..],
    ];
    let t0_v = [&t0[0].v[..], &t0[1].v[..], &t0[2].v[..]];

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    let use_avx2 = is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma");
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    let use_avx2 = false;

    let mut row_buf = vec![0.0f32; mw];
    let (mut best_v, mut best_x, mut best_y) = (f32::MIN, 0usize, 0usize);
    for y in 0..mh {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        if use_avx2 {
            // SAFETY: Guarded by runtime CPU feature detection.
            unsafe {
                correlate_bgr_row_avx2(
                    y,
                    &mut row_buf,
                    bw,
                    tw,
                    th,
                    base_v,
                    t0_v,
                    integrals,
                    inv_n,
                    norm,
                );
            }
        } else {
            for (x, dst) in row_buf.iter_mut().enumerate() {
                let mut var = 0.0f64;
                for tbl in integrals {
                    let iw = tbl.iw;
                    let row_y = y * iw;
                    let row_yth = (y + th) * iw;
                    let a1 =
                        tbl.sum[row_yth + x + tw] - tbl.sum[row_y + x + tw] - tbl.sum[row_yth + x]
                            + tbl.sum[row_y + x];
                    let a2 = tbl.sum_sq[row_yth + x + tw]
                        - tbl.sum_sq[row_y + x + tw]
                        - tbl.sum_sq[row_yth + x]
                        + tbl.sum_sq[row_y + x];
                    var += a2 - a1 * a1 * inv_n;
                }
                if var <= 1e-6 {
                    *dst = 0.0;
                    continue;
                }
                let mut num = 0.0f64;
                for c in 0..3 {
                    let mut dot = 0.0f32;
                    for j in 0..th {
                        let o = (y + j) * bw + x;
                        dot += dot_product_scalar(
                            &t0_v[c][j * tw..(j + 1) * tw],
                            &base_v[c][o..o + tw],
                        );
                    }
                    num += f64::from(dot);
                }
                let den = norm * var.sqrt();
                let r = if den > 1e-6 { (num / den) as f32 } else { 0.0 };
                *dst = if r.is_finite() { r } else { 0.0 };
            }
        }
        #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
        for (x, dst) in row_buf.iter_mut().enumerate() {
            let mut var = 0.0f64;
            for tbl in integrals {
                let iw = tbl.iw;
                let row_y = y * iw;
                let row_yth = (y + th) * iw;
                let a1 = tbl.sum[row_yth + x + tw] - tbl.sum[row_y + x + tw] - tbl.sum[row_yth + x]
                    + tbl.sum[row_y + x];
                let a2 = tbl.sum_sq[row_yth + x + tw]
                    - tbl.sum_sq[row_y + x + tw]
                    - tbl.sum_sq[row_yth + x]
                    + tbl.sum_sq[row_y + x];
                var += a2 - a1 * a1 * inv_n;
            }
            if var <= 1e-6 {
                *dst = 0.0;
                continue;
            }
            let mut num = 0.0f64;
            for c in 0..3 {
                let mut dot = 0.0f32;
                for j in 0..th {
                    let o = (y + j) * bw + x;
                    dot +=
                        dot_product_scalar(&t0_v[c][j * tw..(j + 1) * tw], &base_v[c][o..o + tw]);
                }
                num += f64::from(dot);
            }
            let den = norm * var.sqrt();
            let r = if den > 1e-6 { (num / den) as f32 } else { 0.0 };
            *dst = if r.is_finite() { r } else { 0.0 };
        }
        for (x, &v) in row_buf.iter().enumerate() {
            if v > best_v {
                best_v = v;
                best_x = x;
                best_y = y;
            }
        }
    }
    Some((best_v, best_x, best_y))
}

#[allow(unsafe_code)]
#[must_use]
pub fn correlate(base: &[&CachedPlane], t: &[Plane]) -> Option<CorrelationMap> {
    if base.len() == 1 && t.len() == 1 {
        return correlate_gray(base[0], &t[0]);
    }
    let (bw, bh, tw, th) = (base[0].plane.w, base[0].plane.h, t[0].w, t[0].h);
    if tw > bw || th > bh || tw == 0 || th == 0 {
        return None;
    }
    let (mw, mh) = (bw - tw + 1, bh - th + 1);
    let n = (tw * th) as f64;
    let inv_n = 1.0 / n;
    let (t0, norm2) = center_template(t);
    let mut out = CorrelationMap {
        w: mw,
        h: mh,
        v: vec![0.0; mw * mh],
    };
    if norm2 < 1e-9 {
        return Some(out);
    }
    let norm = norm2.sqrt();
    let integrals: Vec<_> = base.iter().map(|p| p.integrals()).collect();

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    let use_avx2 = is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma");
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    let use_avx2 = false;

    let compute_row = |y: usize, row: &mut [f32]| {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        if use_avx2 && base.len() == 3 && t0.len() == 3 {
            let base_v = [
                &base[0].plane.v[..],
                &base[1].plane.v[..],
                &base[2].plane.v[..],
            ];
            let t0_v = [&t0[0].v[..], &t0[1].v[..], &t0[2].v[..]];
            let ints = [integrals[0], integrals[1], integrals[2]];
            // SAFETY: Guarded by `is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma")`.
            unsafe {
                correlate_bgr_row_avx2(y, row, bw, tw, th, base_v, t0_v, ints, inv_n, norm);
            }
            return;
        }
        for (x, dst) in row.iter_mut().enumerate() {
            let mut var = 0.0f64;
            for &tbl in &integrals {
                let iw = tbl.iw;
                let row_y = y * iw;
                let row_yth = (y + th) * iw;
                let a1 = tbl.sum[row_yth + x + tw] - tbl.sum[row_y + x + tw] - tbl.sum[row_yth + x]
                    + tbl.sum[row_y + x];
                let a2 = tbl.sum_sq[row_yth + x + tw]
                    - tbl.sum_sq[row_y + x + tw]
                    - tbl.sum_sq[row_yth + x]
                    + tbl.sum_sq[row_y + x];
                var += a2 - a1 * a1 * inv_n;
            }
            if var <= 1e-6 {
                *dst = 0.0;
                continue;
            }
            let mut num = 0.0f64;
            for c in 0..base.len() {
                let mut dot = 0.0f32;
                let bv = &base[c].plane.v;
                for j in 0..th {
                    let a = &t0[c].v[j * tw..(j + 1) * tw];
                    let o = (y + j) * bw + x;
                    dot += dot_product_scalar(a, &bv[o..o + tw]);
                }
                num += f64::from(dot);
            }
            let den = norm * var.sqrt();
            let r = if den > 1e-6 { (num / den) as f32 } else { 0.0 };
            *dst = if r.is_finite() { r } else { 0.0 };
        }
    };

    if mh >= 32 && rayon::current_num_threads() > 1 {
        out.v
            .par_chunks_mut(mw)
            .enumerate()
            .for_each(|(y, row)| compute_row(y, row));
    } else {
        for (y, row) in out.v.chunks_mut(mw).enumerate() {
            compute_row(y, row);
        }
    }

    Some(out)
}

fn coarse_threshold(confidence: f64) -> f64 {
    (confidence - 0.2).max(0.5)
}

struct PreparedTemplate {
    orig_bgr: Vec<u8>,
    w: usize,
    h: usize,
    coarse_1: (Plane, f64),
    coarse_2: Option<(Plane, f64)>,
    coarse_4: Option<(Plane, f64)>,
    bgr_t0: [Plane; 3],
    bgr_norm2: f64,
}

type PreparedTemplateCache = HashMap<(usize, usize, u32), Arc<PreparedTemplate>>;
static PREPARED_TEMPLATE_CACHE: LazyLock<Mutex<PreparedTemplateCache>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn prepare_template(tpl: &BgrImage, scale: f64) -> Option<Arc<PreparedTemplate>> {
    let scale_milli = (scale * 1000.0).round() as u32;
    let key = (tpl.w, tpl.h, scale_milli);
    if let Ok(g) = PREPARED_TEMPLATE_CACHE.lock()
        && let Some(hit) = g.get(&key)
        && hit.orig_bgr == tpl.bgr
    {
        return Some(Arc::clone(hit));
    }

    let t = resize_image(tpl, scale)?;
    let tg = to_gray(&t);
    let (c1_vec, c1_norm2) = center_template(std::slice::from_ref(&tg));
    let c1 = (c1_vec.into_iter().next()?, c1_norm2);
    let mk_coarse = |factor: usize| -> Option<(Plane, f64)> {
        let cw = round_even(t.w as f64 / factor as f64);
        let ch = round_even(t.h as f64 / factor as f64);
        if cw.min(ch) < 4 {
            return None;
        }
        let sc = resize_plane(&tg, cw, ch);
        let (v, n2) = center_template(std::slice::from_ref(&sc));
        Some((v.into_iter().next()?, n2))
    };
    let coarse_2 = mk_coarse(2);
    let coarse_4 = mk_coarse(4);
    let tcor = bgr_planes(&t);
    let (bgr_vec, bgr_norm2) = center_template(&tcor);
    let mut it = bgr_vec.into_iter();
    let bgr_t0 = [it.next()?, it.next()?, it.next()?];

    let prep = Arc::new(PreparedTemplate {
        orig_bgr: tpl.bgr.clone(),
        w: t.w,
        h: t.h,
        coarse_1: c1,
        coarse_2,
        coarse_4,
        bgr_t0,
        bgr_norm2,
    });
    if let Ok(mut g) = PREPARED_TEMPLATE_CACHE.lock() {
        if g.len() >= 256 {
            g.clear();
        }
        g.insert(key, Arc::clone(&prep));
    }
    Some(prep)
}

fn coarse_factor(th: usize, tw: usize, scene: &Scene) -> usize {
    let min_dim = th.min(tw);
    let max_dim = scene.img.h.max(scene.img.w);
    if min_dim >= 32 && max_dim >= 800 {
        4
    } else if min_dim >= 12 && max_dim >= 600 {
        2
    } else {
        1
    }
}

fn match_template(
    scene: &Scene,
    tpl: &BgrImage,
    label: &str,
    scale: f64,
    confidence: f64,
    parallel_rows: bool,
) -> Vec<LabeledHit> {
    let Some(prep) = prepare_template(tpl, scale) else {
        return Vec::new();
    };
    let (th, tw) = (prep.h, prep.w);
    if th > scene.img.h || tw > scene.img.w {
        return Vec::new();
    }
    let factor = coarse_factor(th, tw, scene);
    let (base, target_pair) = match factor {
        4 => (scene.reduced_gray(4), prep.coarse_4.as_ref()),
        2 => (scene.reduced_gray(2), prep.coarse_2.as_ref()),
        _ => (scene.gray.clone(), Some(&prep.coarse_1)),
    };
    let Some((t0_plane, norm2)) = target_pair else {
        return Vec::new();
    };
    if t0_plane.h > base.plane.h || t0_plane.w > base.plane.w || t0_plane.h.min(t0_plane.w) < 4 {
        return Vec::new();
    }
    let Some(res) = correlate_gray_centered(
        base.as_ref(),
        &t0_plane.v,
        t0_plane.w,
        t0_plane.h,
        *norm2,
        parallel_rows,
    ) else {
        return Vec::new();
    };
    let (th_i, tw_i) = (th as i64, tw as i64);
    let cutoff = coarse_threshold(confidence) as f32 - if factor == 4 { 0.05 } else { 0.0 };
    let mut cand: Vec<(f32, usize)> = res
        .v
        .iter()
        .enumerate()
        .filter(|(_, v)| **v >= cutoff)
        .map(|(i, v)| (*v, i))
        .collect();
    if cand.is_empty() {
        return Vec::new();
    }
    if cand.len() > 400 {
        cand.select_nth_unstable_by(400, |a, b| b.0.total_cmp(&a.0));
        cand.truncate(400);
    }
    cand.sort_by(|a, b| b.0.total_cmp(&a.0));
    let sup = 4.max(th_i.min(tw_i) / 2);
    let mut peaks: Vec<(i64, i64)> = Vec::new();
    for (_, i) in cand {
        let (x, y) = ((i % res.w * factor) as i64, (i / res.w * factor) as i64);
        if peaks
            .iter()
            .all(|&(px, py)| (x - px).abs() > sup || (y - py).abs() > sup)
        {
            peaks.push((x, y));
            if peaks.len() >= 25 {
                break;
            }
        }
    }
    let pad: i64 = match factor {
        1 => 4,
        2 => 7,
        _ => 12,
    };
    let mut hits = Vec::new();
    for (fx, fy) in peaks {
        let (x0, y0) = ((fx - pad).max(0), (fy - pad).max(0));
        let (x1, y1) = (
            (fx + tw_i + pad).min(scene.img.w as i64),
            (fy + th_i + pad).min(scene.img.h as i64),
        );
        if y1 - y0 < th_i || x1 - x0 < tw_i {
            continue;
        }
        let roi_planes = crop_bgr_planes(
            &scene.img,
            x0 as usize,
            y0 as usize,
            (x1 - x0) as usize,
            (y1 - y0) as usize,
        );
        let Some((mx, px, py)) = correlate_bgr_best_pos(&roi_planes, &prep.bgr_t0, prep.bgr_norm2)
        else {
            continue;
        };
        if f64::from(mx) >= confidence {
            hits.push(LabeledHit {
                x: x0 + px as i64,
                y: y0 + py as i64,
                w: tw_i,
                h: th_i,
                label: label.to_string(),
                score: f64::from(mx),
                scale,
            });
        }
    }
    hits
}

fn hits_at_scale<T: Borrow<BgrImage> + Sync>(
    scene: &Scene,
    tpls: &[(String, T)],
    scale: f64,
    confidence: f64,
) -> Vec<LabeledHit> {
    let use_par = tpls.len() > 1 && rayon::current_num_threads() > 1;
    if use_par {
        let mut need_4 = false;
        let mut need_2 = false;
        let mut need_1 = false;
        for (_, tpl) in tpls {
            let b = tpl.borrow();
            let th = round_even(b.h as f64 * scale);
            let tw = round_even(b.w as f64 * scale);
            match coarse_factor(th, tw, scene) {
                4 => need_4 = true,
                2 => need_2 = true,
                _ => need_1 = true,
            }
        }
        if need_4 {
            let _ = scene.reduced_gray(4).integrals();
        }
        if need_2 {
            let _ = scene.reduced_gray(2).integrals();
        }
        if need_1 {
            let _ = scene.gray.integrals();
        }
    }
    let all: Vec<LabeledHit> = if use_par {
        tpls.par_iter()
            .flat_map_iter(|(name, tpl)| {
                match_template(scene, tpl.borrow(), name, scale, confidence, false)
            })
            .collect()
    } else {
        let mut v = Vec::new();
        for (name, tpl) in tpls {
            v.extend(match_template(
                scene,
                tpl.borrow(),
                name,
                scale,
                confidence,
                true,
            ));
        }
        v
    };
    dedupe_hits(all, 15)
}

fn score_summary(hits: &[LabeledHit]) -> (usize, f64) {
    let mut best: std::collections::BTreeMap<&str, f64> = std::collections::BTreeMap::new();
    for h in hits {
        let e = best.entry(h.label.as_str()).or_insert(0.0);
        *e = e.max(h.score);
    }
    (best.len(), best.values().sum())
}

fn is_better(a: (usize, f64), b: (usize, f64)) -> bool {
    a.0 > b.0 || (a.0 == b.0 && a.1 > b.1)
}

#[derive(Clone, Debug)]
pub struct ScaleConfig {
    pub ativa: bool,
    pub fixa: Option<f64>,
    pub minima: f64,
    pub maxima: f64,
    pub passo: f64,
    pub atual: Option<f64>,
    pub busca_a_cada: f64,
    ultima_busca: f64,
    ultimo_refino: f64,
}

impl Default for ScaleConfig {
    fn default() -> Self {
        Self {
            ativa: true,
            fixa: None,
            minima: 0.3,
            maxima: 1.0,
            passo: 0.04,
            atual: None,
            busca_a_cada: 8.0,
            ultima_busca: -1e9,
            ultimo_refino: 0.0,
        }
    }
}

impl ScaleConfig {
    pub fn on_window_resized(&mut self, factor: f64) {
        if let (Some(a), true) = (self.atual, factor > 0.0) {
            self.atual = Some((a * factor).clamp(self.minima, self.maxima));
        }
        self.ultima_busca = -1e9;
        self.ultimo_refino = 0.0;
    }

    #[must_use]
    pub fn current_scale(&self) -> Option<f64> {
        self.fixa.or(self.atual)
    }
}

fn search_scale<T: Borrow<BgrImage> + Sync>(
    scene: &Scene,
    tpls: &[(String, T)],
    confidence: f64,
    cfg: &ScaleConfig,
) -> Option<(f64, Vec<LabeledHit>)> {
    let threshold = coarse_threshold(confidence) as f32;
    let mut scales = Vec::new();
    let mut e = cfg.maxima;
    while e >= cfg.minima - 1e-9 {
        scales.push(e);
        e *= 0.94;
    }

    // Pre-compute template gray planes once and warm only the downscaled scene integrals needed.
    let tpl_grays: Vec<Plane> = tpls.iter().map(|(_, t)| to_gray(t.borrow())).collect();
    let mut need_4 = false;
    let mut need_2 = false;
    let mut need_1 = false;
    for &sc in &scales {
        for tg in &tpl_grays {
            let w = round_even(tg.w as f64 * sc);
            let h = round_even(tg.h as f64 * sc);
            if w < 8 || h < 8 {
                continue;
            }
            match coarse_factor(h, w, scene) {
                4 => need_4 = true,
                2 => need_2 = true,
                _ => need_1 = true,
            }
        }
    }
    if need_4 {
        let _ = scene.reduced_gray(4).integrals();
    }
    if need_2 {
        let _ = scene.reduced_gray(2).integrals();
    }
    if need_1 {
        let _ = scene.gray.integrals();
    }

    let jobs: Vec<(usize, usize)> = (0..scales.len())
        .flat_map(|si| (0..tpl_grays.len()).map(move |ti| (si, ti)))
        .collect();

    let job_scores: Vec<(usize, f32)> = jobs
        .par_iter()
        .filter_map(|&(si, ti)| {
            let sc = scales[si];
            let tg = &tpl_grays[ti];
            let scaled = if (sc - 1.0).abs() < 0.005 {
                tg.clone()
            } else {
                let w = round_even(tg.w as f64 * sc);
                let h = round_even(tg.h as f64 * sc);
                if w < 8 || h < 8 {
                    return None;
                }
                resize_plane(tg, w, h)
            };
            let (th, tw) = (scaled.h, scaled.w);
            if th > scene.img.h || tw > scene.img.w {
                return None;
            }
            let factor = coarse_factor(th, tw, scene);
            let (base, target_plane) = if factor == 1 {
                (scene.gray.clone(), scaled)
            } else {
                let cw = round_even(tw as f64 / factor as f64);
                let ch = round_even(th as f64 / factor as f64);
                (scene.reduced_gray(factor), resize_plane(&scaled, cw, ch))
            };
            if target_plane.h > base.plane.h
                || target_plane.w > base.plane.w
                || target_plane.h.min(target_plane.w) < 4
            {
                return None;
            }
            let (t0_vec, norm2) = center_template(std::slice::from_ref(&target_plane));
            let v = correlate_gray_max(
                base.as_ref(),
                &t0_vec[0].v,
                target_plane.w,
                target_plane.h,
                norm2,
            )?;
            (v >= threshold - 0.05).then_some((si, v))
        })
        .collect();

    let mut agg = vec![(0usize, 0.0f64); scales.len()];
    for (si, v) in job_scores {
        agg[si].0 += 1;
        agg[si].1 += f64::from(v);
    }

    let mut best: Option<(usize, f64, f64)> = None;
    for (si, (count, sum)) in agg.into_iter().enumerate() {
        if count > 0 && best.is_none_or(|b| is_better((count, sum), (b.0, b.1))) {
            best = Some((count, sum, scales[si]));
        }
    }
    let base = best?.2;
    let mut fine: Option<(usize, f64, f64, Vec<LabeledHit>)> = None;
    let mut tested: Vec<f64> = Vec::with_capacity(5);
    for k in [0.97, 0.985, 1.0, 1.015, 1.03] {
        let e2 = (base * k).clamp(cfg.minima, cfg.maxima);
        if tested.iter().any(|&t| (t - e2).abs() < 1e-6) {
            continue;
        }
        tested.push(e2);
        let hv = hits_at_scale(scene, tpls, e2, confidence);
        let p = score_summary(&hv);
        if p.0 > 0 && fine.as_ref().is_none_or(|f| is_better(p, (f.0, f.1))) {
            fine = Some((p.0, p.1, e2, hv));
        }
    }
    fine.map(|f| (f.2, f.3))
}

pub fn detect_images<T: Borrow<BgrImage> + Sync>(
    img: BgrImage,
    tpls: &[(String, T)],
    confidence: f64,
    cfg: &mut ScaleConfig,
    now: f64,
) -> Vec<LabeledHit> {
    static DEFAULT_POOL: std::sync::LazyLock<VisionPool> =
        std::sync::LazyLock::new(VisionPool::default);
    detect_with_pool(&DEFAULT_POOL, img, tpls, confidence, cfg, now)
}

pub fn detect_with_pool<T: Borrow<BgrImage> + Sync>(
    pool: &VisionPool,
    img: BgrImage,
    tpls: &[(String, T)],
    confidence: f64,
    cfg: &mut ScaleConfig,
    now: f64,
) -> Vec<LabeledHit> {
    if tpls.is_empty() {
        return Vec::new();
    }
    pool.install(|| {
        let scene = Scene::new(img);
        detect_in_scene(&scene, tpls, confidence, cfg, now)
    })
}

pub fn detect_in_scene_with_pool<T: Borrow<BgrImage> + Sync>(
    pool: &VisionPool,
    scene: &Scene,
    tpls: &[(String, T)],
    confidence: f64,
    cfg: &mut ScaleConfig,
    now: f64,
) -> Vec<LabeledHit> {
    if tpls.is_empty() {
        return Vec::new();
    }
    pool.install(|| detect_in_scene(scene, tpls, confidence, cfg, now))
}

fn detect_in_scene<T: Borrow<BgrImage> + Sync>(
    scene: &Scene,
    tpls: &[(String, T)],
    confidence: f64,
    cfg: &mut ScaleConfig,
    now: f64,
) -> Vec<LabeledHit> {
    if !cfg.ativa {
        return hits_at_scale(scene, tpls, 1.0, confidence);
    }
    if let Some(f) = cfg.fixa {
        return hits_at_scale(scene, tpls, f, confidence);
    }
    let esc = cfg
        .atual
        .unwrap_or_else(|| 1.0f64.clamp(cfg.minima, cfg.maxima));
    let mut hits = hits_at_scale(scene, tpls, esc, confidence);
    if !hits.is_empty() {
        cfg.atual = Some(esc);
        if now - cfg.ultimo_refino > 3.0 {
            cfg.ultimo_refino = now;
            let mut ref_score = score_summary(&hits);
            let mut tested = vec![esc];
            for viz in [esc * (1.0 - cfg.passo), esc * (1.0 + cfg.passo)] {
                let viz = viz.clamp(cfg.minima, cfg.maxima);
                if tested.iter().any(|&t| (t - viz).abs() < 1e-6) {
                    continue;
                }
                tested.push(viz);
                let hv = hits_at_scale(scene, tpls, viz, confidence);
                let pv = score_summary(&hv);
                if pv.0 >= ref_score.0 && pv.1 > ref_score.1 + 0.05 * ref_score.0.max(1) as f64 {
                    hits = hv;
                    ref_score = pv;
                    cfg.atual = Some(viz);
                }
            }
        }
        return hits;
    }
    if now - cfg.ultima_busca < cfg.busca_a_cada {
        return Vec::new();
    }
    cfg.ultima_busca = now;
    let Some((new_scale, new_hits)) = search_scale(scene, tpls, confidence, cfg) else {
        return Vec::new();
    };
    cfg.atual = Some(new_scale);
    new_hits
}
