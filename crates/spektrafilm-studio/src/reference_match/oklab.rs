//! Exact linear Rec.2020 <-> linear sRGB <-> OKLab color conversions with gamut-safe soft pullback.
//!
//! Uses Björn Ottosson's forward OKLab M1/M2 matrices paired with their exact analytical f64
//! 3x3 inverses so round-trip conversion error stays below 1e-12 in f64 (< 1e-6 in f32 ImageBuf).

use std::sync::LazyLock;

use spektrafilm_math::colorspace::{REC2020_TO_XYZ_F64, XYZ_TO_SRGB_F64};

/// Forward OKLab M1: linear sRGB -> LMS
const OKLAB_M1: [[f64; 3]; 3] = [
    [0.4122214708, 0.5363325363, 0.0514459929],
    [0.2119034982, 0.6806995451, 0.1073969566],
    [0.0883024619, 0.2817188376, 0.6299787005],
];

/// Forward OKLab M2: LMS^(1/3) -> OKLab (L, a, b)
const OKLAB_M2: [[f64; 3]; 3] = [
    [0.2104542553, 0.7936177850, -0.0040720468],
    [1.9779984951, -2.4285922050, 0.4505937099],
    [0.0259040371, 0.7827717662, -0.8086757660],
];

struct ExactOklabMatrices {
    rec2020_to_srgb: [[f64; 3]; 3],
    srgb_to_rec2020: [[f64; 3]; 3],
    m1_inv: [[f64; 3]; 3],
    m2_inv: [[f64; 3]; 3],
}

static MATS: LazyLock<ExactOklabMatrices> = LazyLock::new(|| {
    let rec2020_to_srgb = matmul3(&XYZ_TO_SRGB_F64, &REC2020_TO_XYZ_F64);
    let srgb_to_rec2020 = invert3(&rec2020_to_srgb);
    let m1_inv = invert3(&OKLAB_M1);
    let m2_inv = invert3(&OKLAB_M2);
    ExactOklabMatrices {
        rec2020_to_srgb,
        srgb_to_rec2020,
        m1_inv,
        m2_inv,
    }
});

#[inline]
fn matmul3(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0_f64; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

#[inline]
fn mul3(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn invert3(m: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let c10 = -(m[0][1] * m[2][2] - m[0][2] * m[2][1]);
    let c11 = m[0][0] * m[2][2] - m[0][2] * m[2][0];
    let c12 = -(m[0][0] * m[2][1] - m[0][1] * m[2][0]);
    let c20 = m[0][1] * m[1][2] - m[0][2] * m[1][1];
    let c21 = -(m[0][0] * m[1][2] - m[0][2] * m[1][0]);
    let c22 = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    let inv = 1.0 / det;
    [
        [c00 * inv, c10 * inv, c20 * inv],
        [c01 * inv, c11 * inv, c21 * inv],
        [c02 * inv, c12 * inv, c22 * inv],
    ]
}

#[inline]
pub fn linear_srgb_to_oklab(rgb: [f64; 3]) -> [f64; 3] {
    let clean = [
        if rgb[0].is_finite() { rgb[0] } else { 0.0 },
        if rgb[1].is_finite() { rgb[1] } else { 0.0 },
        if rgb[2].is_finite() { rgb[2] } else { 0.0 },
    ];
    let lms = mul3(&OKLAB_M1, clean);
    // Signed cube root preserves exact invertibility even for wide-gamut Rec.2020 colors
    // whose linear sRGB coordinates can be slightly negative.
    let lms_cbrt = [lms[0].cbrt(), lms[1].cbrt(), lms[2].cbrt()];
    mul3(&OKLAB_M2, lms_cbrt)
}

#[inline]
pub fn oklab_to_linear_srgb(lab: [f64; 3]) -> [f64; 3] {
    let mats = &*MATS;
    let lms_cbrt = mul3(&mats.m2_inv, lab);
    let lms = [
        lms_cbrt[0] * lms_cbrt[0] * lms_cbrt[0],
        lms_cbrt[1] * lms_cbrt[1] * lms_cbrt[1],
        lms_cbrt[2] * lms_cbrt[2] * lms_cbrt[2],
    ];
    mul3(&mats.m1_inv, lms)
}

#[inline]
pub fn linear_rec2020_to_oklab(rgb_2020: [f64; 3]) -> [f64; 3] {
    let clean = [
        if rgb_2020[0].is_finite() {
            rgb_2020[0].max(0.0)
        } else {
            0.0
        },
        if rgb_2020[1].is_finite() {
            rgb_2020[1].max(0.0)
        } else {
            0.0
        },
        if rgb_2020[2].is_finite() {
            rgb_2020[2].max(0.0)
        } else {
            0.0
        },
    ];
    let lin_srgb = mul3(&MATS.rec2020_to_srgb, clean);
    linear_srgb_to_oklab(lin_srgb)
}

#[inline]
pub fn oklab_to_linear_rec2020_gamut_safe(lab: [f64; 3]) -> [f64; 3] {
    let l = if lab[0].is_finite() {
        lab[0].clamp(0.0, 2.5)
    } else {
        0.0
    };
    let a = if lab[1].is_finite() {
        lab[1].clamp(-0.8, 0.8)
    } else {
        0.0
    };
    let b = if lab[2].is_finite() {
        lab[2].clamp(-0.8, 0.8)
    } else {
        0.0
    };

    let mats = &*MATS;
    let lin_srgb = oklab_to_linear_srgb([l, a, b]);
    let rec2020 = mul3(&mats.srgb_to_rec2020, lin_srgb);
    if rec2020[0] >= -1e-12 && rec2020[1] >= -1e-12 && rec2020[2] >= -1e-12 {
        return [
            rec2020[0].max(0.0),
            rec2020[1].max(0.0),
            rec2020[2].max(0.0),
        ];
    }

    // Hue-preserving chroma pullback toward neutral gray [l, 0, 0] until all Rec.2020 channels >= 0
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..14 {
        let mid = 0.5 * (lo + hi);
        let cand_srgb = oklab_to_linear_srgb([l, a * mid, b * mid]);
        let cand_2020 = mul3(&mats.srgb_to_rec2020, cand_srgb);
        if cand_2020[0] >= 0.0 && cand_2020[1] >= 0.0 && cand_2020[2] >= 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let final_srgb = oklab_to_linear_srgb([l, a * lo, b * lo]);
    let final_2020 = mul3(&mats.srgb_to_rec2020, final_srgb);
    [
        final_2020[0].max(0.0),
        final_2020[1].max(0.0),
        final_2020[2].max(0.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use spektrafilm_math::colorspace::{SRGB_TO_XYZ_F64, XYZ_TO_REC2020_F64, convert_rgb_linear};

    #[test]
    fn test_oklab_rec2020_roundtrip_and_gamut_clip() {
        let mut max_err = 0.0_f64;
        for bi in 0..8 {
            for gi in 0..8 {
                for ri in 0..8 {
                    let srgb = [ri as f64 / 7.0, gi as f64 / 7.0, bi as f64 / 7.0];
                    let rec2020 = convert_rgb_linear(srgb, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64);
                    let lab = linear_rec2020_to_oklab(rec2020);
                    assert!(lab.iter().all(|v| v.is_finite()), "non-finite OKLab: {lab:?}");
                    let back = oklab_to_linear_rec2020_gamut_safe(lab);
                    for c in 0..3 {
                        assert!(back[c].is_finite() && back[c] >= -1e-6);
                        max_err = max_err.max((back[c] - rec2020[c]).abs());
                    }
                }
            }
        }
        assert!(
            max_err < 1e-5,
            "OKLab round-trip max error too large: {max_err}"
        );

        let extreme = oklab_to_linear_rec2020_gamut_safe([0.5, 0.45, -0.45]);
        assert!(
            extreme.iter().all(|v| v.is_finite() && *v >= 0.0),
            "out-of-gamut clip failed: {extreme:?}"
        );
    }
}
