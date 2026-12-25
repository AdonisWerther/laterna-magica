use rayon::prelude::*;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

use crate::Lut3D;

#[inline]
fn normalize_coord(v: f32, lo: f32, hi: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    let span = (hi - lo).max(1e-6);
    ((v - lo) / span).clamp(0.0, 1.0)
}

#[inline]
pub fn sample_1d(lut: &Lut3D, rgb: [f32; 3]) -> [f32; 3] {
    let max_idx = (lut.size - 1) as f32;
    let mut out = [0.0_f32; 3];
    for c in 0..3 {
        let u = normalize_coord(rgb[c], lut.domain_min[c], lut.domain_max[c]) * max_idx;
        let i0 = (u.floor() as usize).min(lut.size - 1);
        let i1 = (i0 + 1).min(lut.size - 1);
        let t = u - i0 as f32;
        out[c] = lut.table[i0][c] * (1.0 - t) + lut.table[i1][c] * t;
    }
    out
}

/// Standard 6-tetrahedron tetrahedral interpolation on a red-fastest 3D LUT cube.
#[inline]
pub fn sample_tetrahedral_3d(lut: &Lut3D, rgb: [f32; 3]) -> [f32; 3] {
    let n = lut.size;
    let max_f = (n - 1) as f32;

    let rx = normalize_coord(rgb[0], lut.domain_min[0], lut.domain_max[0]) * max_f;
    let gy = normalize_coord(rgb[1], lut.domain_min[1], lut.domain_max[1]) * max_f;
    let bz = normalize_coord(rgb[2], lut.domain_min[2], lut.domain_max[2]) * max_f;

    let r0 = (rx.floor() as usize).min(n - 1);
    let g0 = (gy.floor() as usize).min(n - 1);
    let b0 = (bz.floor() as usize).min(n - 1);
    let r1 = (r0 + 1).min(n - 1);
    let g1 = (g0 + 1).min(n - 1);
    let b1 = (b0 + 1).min(n - 1);

    let dr = rx - r0 as f32;
    let dg = gy - g0 as f32;
    let db = bz - b0 as f32;

    let at = |r: usize, g: usize, b: usize| -> [f32; 3] { lut.table[r + n * (g + n * b)] };

    let c000 = at(r0, g0, b0);
    let c111 = at(r1, g1, b1);

    let mut out = [0.0_f32; 3];
    if dr >= dg {
        if dg >= db {
            // dr >= dg >= db
            let c100 = at(r1, g0, b0);
            let c110 = at(r1, g1, b0);
            for k in 0..3 {
                out[k] = (1.0 - dr) * c000[k]
                    + (dr - dg) * c100[k]
                    + (dg - db) * c110[k]
                    + db * c111[k];
            }
        } else if dr >= db {
            // dr >= db > dg
            let c100 = at(r1, g0, b0);
            let c101 = at(r1, g0, b1);
            for k in 0..3 {
                out[k] = (1.0 - dr) * c000[k]
                    + (dr - db) * c100[k]
                    + (db - dg) * c101[k]
                    + dg * c111[k];
            }
        } else {
            // db > dr >= dg
            let c001 = at(r0, g0, b1);
            let c101 = at(r1, g0, b1);
            for k in 0..3 {
                out[k] = (1.0 - db) * c000[k]
                    + (db - dr) * c001[k]
                    + (dr - dg) * c101[k]
                    + dg * c111[k];
            }
        }
    } else if db > dg {
        // db > dg > dr
        let c001 = at(r0, g0, b1);
        let c011 = at(r0, g1, b1);
        for k in 0..3 {
            out[k] = (1.0 - db) * c000[k]
                + (db - dg) * c001[k]
                + (dg - dr) * c011[k]
                + dr * c111[k];
        }
    } else if db > dr {
        // dg >= db > dr
        let c010 = at(r0, g1, b0);
        let c011 = at(r0, g1, b1);
        for k in 0..3 {
            out[k] = (1.0 - dg) * c000[k]
                + (dg - db) * c010[k]
                + (db - dr) * c011[k]
                + dr * c111[k];
        }
    } else {
        // dg > dr >= db
        let c010 = at(r0, g1, b0);
        let c110 = at(r1, g1, b0);
        for k in 0..3 {
            out[k] = (1.0 - dg) * c000[k]
                + (dg - dr) * c010[k]
                + (dr - db) * c110[k]
                + db * c111[k];
        }
    }
    out
}

/// Apply `lut` to an encoded `ImageBuf` with blend `strength` clamped to `[0.0, 1.0]`.
pub fn apply_encoded_image(lut: &Lut3D, img: &ImageBuf, strength: f32) -> ImageBuf {
    let s = strength.clamp(0.0, 1.0);
    if s <= 0.0 {
        return img.clone();
    }
    let mut out = img.clone();
    out.par_pixels_mut().for_each(|px| {
        let src = [to_f64(px[0]) as f32, to_f64(px[1]) as f32, to_f64(px[2]) as f32];
        let mapped = lut.sample_tetrahedral(src);
        for c in 0..3 {
            let blended = src[c] * (1.0 - s) + mapped[c] * s;
            px[c] = from_f64(blended as f64);
        }
    });
    out
}
