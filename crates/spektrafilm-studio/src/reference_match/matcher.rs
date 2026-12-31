//! Two-stage inverse Spektrafilm film matcher, scene-neutral darkroom optimizer,
//! portable motif-safe OKLab `ReferenceGradeParams` fitter, and live recipe composer.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::time::Instant;

use anyhow::{Result, bail};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spektrafilm_math::image::ImageBuf;

use crate::catalog::{ProfileSummary, apply_stock_physical_defaults};
use crate::engine::StudioEngine;
use crate::recipe::{ExportBackend, ReferenceGradeParams, StudioRecipe, WorkflowMode};
use crate::store::UserStore;

use super::analyze::{
    ColorSignature, ReferenceSignature, analyze_color_signature, measure_sharpness_score,
};
use super::profile_bank::{
    ProfileFingerprint, build_neutral_probe_chart, get_or_build_profile_bank, scalar_stock_rms,
    strip_spatial_for_probe, strip_spatial_keep_spectral,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferenceTransferControls {
    /// Residual color-grade strength (`0.0..=1.0`, default `0.45`).
    pub color_fidelity: f32,
    /// Apply measured optical softness, scanner blur, USM attenuation, and diffusion glow.
    pub apply_softness: bool,
    /// Softness multiplier (`0.0..=1.5`, default `1.0`).
    pub softness_amount: f32,
    /// Apply measured film grain and halation parameters.
    pub apply_grain_halation: bool,
    /// Grain & halation multiplier (`0.0..=1.5`, default `1.0`).
    pub grain_halation_amount: f32,
}

impl Default for ReferenceTransferControls {
    fn default() -> Self {
        Self {
            color_fidelity: 0.45,
            apply_softness: true,
            softness_amount: 1.0,
            apply_grain_halation: true,
            grain_halation_amount: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferenceMatchOptions {
    pub max_candidates: usize,
    pub include_approximate: bool,
    pub use_disk_cache: bool,
}

impl Default for ReferenceMatchOptions {
    fn default() -> Self {
        Self {
            max_candidates: 3,
            include_approximate: true,
            use_disk_cache: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceMatchCandidate {
    pub rank: usize,
    pub film_id: String,
    pub film_name: String,
    pub print_profile: Option<String>,
    pub print_name: Option<String>,
    pub scan_film: bool,
    pub score_pct: f32,
    pub is_bw: bool,
    pub is_positive: bool,
    pub darkroom_recipe: StudioRecipe,
    pub softness_delta: f32,
    pub bloom_strength: f32,
    pub estimated_grain_rms: f32,
    pub estimated_grain_chroma: f32,
    pub estimated_grain_clump: f32,
    pub estimated_halation_strength: f32,
    pub reference_grade: ReferenceGradeParams,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceMatchReport {
    pub signature: ReferenceSignature,
    pub target_sharpness_score: Option<f32>,
    pub candidates: Vec<ReferenceMatchCandidate>,
    pub elapsed_ms: u64,
}

/// Exposure- & scene-area-invariant perceptual OKLab distance between a candidate's natural-probe
/// `ColorSignature` and the reference photograph's `ColorSignature` (+ physical grain/halation prior).
fn score_candidate(
    cand: &ColorSignature,
    ref_sig: &ReferenceSignature,
    target_hue_cov: Option<&[f32; 6]>,
    stock_rms: f32,
    antihalation: &str,
    is_approximate: bool,
) -> f64 {
    let r = &ref_sig.color;

    // 1. Exposure-invariant tonal character: true black floor (q001), highlight ceiling (q995),
    //    and normalized contrast spread (never hijacked by high-key snow or low-key night scenes!).
    let d_black = (cand.black_floor - r.black_floor).abs() as f64;
    let d_white = (cand.white_ceiling - r.white_ceiling).abs() as f64;
    let d_contrast = (cand.contrast_spread - r.contrast_spread).abs() as f64;
    let d_tone = (1.6 * d_black + 1.3 * d_white + 1.3 * d_contrast) / 4.2;

    // 2. Neutral-confidence-weighted 3-zone OKLab split-toning tint distance
    let w_sh = (r.neutral_zone_conf[0] as f64).max(0.15);
    let w_mid = (r.neutral_zone_conf[1] as f64).max(0.20) * 1.3;
    let w_hi = (r.neutral_zone_conf[2] as f64).max(0.15);
    let d_sh = (cand.shadow_tint[0] - r.shadow_tint[0])
        .hypot(cand.shadow_tint[1] - r.shadow_tint[1]) as f64;
    let d_mid = (cand.midtone_tint[0] - r.midtone_tint[0])
        .hypot(cand.midtone_tint[1] - r.midtone_tint[1]) as f64;
    let d_hi = (cand.highlight_tint[0] - r.highlight_tint[0])
        .hypot(cand.highlight_tint[1] - r.highlight_tint[1]) as f64;
    let d_split = (w_sh * d_sh + w_mid * d_mid + w_hi * d_hi) / (w_sh + w_mid + w_hi);

    // 3. Snow-/neutral-area-invariant chromatic richness + highlight/shadow roll-off ratio
    let d_chroma = if r.is_monochrome {
        0.0
    } else {
        let d_rich = 0.5 * (cand.chromatic_c75 - r.chromatic_c75).abs() as f64
            + 0.5 * (cand.chromatic_c90 - r.chromatic_c90).abs() as f64;
        let cand_hi_roll = (cand.chroma_zones[2] / cand.chroma_zones[1].max(0.02)) as f64;
        let ref_hi_roll = (r.chroma_zones[2] / r.chroma_zones[1].max(0.02)) as f64;
        let d_roll = (cand_hi_roll - ref_hi_roll).abs().min(0.8) * 0.12;
        d_rich + d_roll
    };

    // 4. Observed 6-sector hue shift & relative chroma fidelity (weighted only where reference has coverage)
    let mut d_hue = 0.0_f64;
    if !r.is_monochrome {
        let mut w_sum = 0.0_f64;
        for k in 0..6 {
            let cov = r.hue_coverage[k] as f64;
            if cov < 0.04 {
                continue;
            }
            let tgt_boost = target_hue_cov
                .map(|tc| 0.70 + 0.30 * tc[k] as f64)
                .unwrap_or(1.0);
            let wk = cov * tgt_boost;
            let dh = (cand.hue_mean_offset_rad[k] - r.hue_mean_offset_rad[k]).abs() as f64;
            let dc = (cand.hue_median_chroma[k] - r.hue_median_chroma[k]).abs() as f64;
            d_hue += wk * (0.28 * dh + 0.85 * dc);
            w_sum += wk;
        }
        if w_sum > 1e-6 {
            d_hue /= w_sum;
        }
    }

    // 5. Physical grain & halation prior + strong preference for authentic datasheet-measured stocks
    let expected_rms = (ref_sig.grain.grain_rms_luma * 220.0).clamp(3.0, 26.0);
    let d_grain = ((stock_rms - expected_rms).abs() / 25.0) as f64;
    let halation_bonus = if ref_sig.halation.halation_detected
        && antihalation.eq_ignore_ascii_case("removed")
    {
        -0.025
    } else if !ref_sig.halation.halation_detected && antihalation.eq_ignore_ascii_case("removed") {
        0.015
    } else {
        0.0
    };
    let approx_tiebreak = if is_approximate { 0.035 } else { 0.0 };

    (1.8 * d_tone + 3.8 * d_split + 1.5 * d_chroma + 1.6 * d_hue + 0.14 * d_grain
        + halation_bonus
        + approx_tiebreak)
        .max(0.0)
}

/// Evaluate a candidate recipe's pure color science on the 16x16 scene-neutral probe.
fn eval_probe_sig(
    engine: &StudioEngine,
    store: &UserStore,
    probe: &ImageBuf,
    recipe: &StudioRecipe,
) -> Option<ColorSignature> {
    let mut probe_rec = recipe.clone();
    strip_spatial_for_probe(&mut probe_rec);
    let res = engine
        .render_image(probe, &probe_rec, store, None, Some(ExportBackend::CpuF64))
        .ok()?;
    Some(analyze_color_signature(&res.linear_rec2020))
}

/// Stage-2 darkroom optimization strictly against the neutral 16x16 probe chart, using ONLY
/// the UI-exposed physical knobs of `spektrafilm-core` (`enlarger.print_exposure` for negatives
/// with `print_exposure_compensation = true`, `camera.exposure_compensation_ev` for positives,
/// `density_curve_gamma`, `y_filter_shift`/`m_filter_shift`, `preflash_exposure` / `black_level`).
fn optimize_candidate_darkroom(
    engine: &StudioEngine,
    store: &UserStore,
    probe: &ImageBuf,
    fp: &ProfileFingerprint,
    film_summary: &ProfileSummary,
    ref_sig: &ReferenceSignature,
) -> Option<(StudioRecipe, ColorSignature, f64)> {
    let mut best_rec = StudioRecipe::default();
    apply_stock_physical_defaults(&mut best_rec, film_summary);
    best_rec.film_active = true;
    best_rec.scan_film = fp.scan_film;
    best_rec.print_profile = fp.print_profile.clone();
    best_rec.force_print_positive = false;
    best_rec.runtime.enlarger.print_exposure_compensation = true;
    best_rec.runtime.camera.exposure_compensation_ev = 0.0;

    let mut best_sig = eval_probe_sig(engine, store, probe, &best_rec)?;
    // Optimization loss is target-independent so darkroom knobs stay 100% portable!
    let mut best_loss = score_candidate(
        &best_sig,
        ref_sig,
        None,
        fp.stock_rms,
        &fp.antihalation,
        fp.is_approximate,
    );

    let try_recipe = |cand_rec: StudioRecipe,
                          best_rec: &mut StudioRecipe,
                          best_sig: &mut ColorSignature,
                          best_loss: &mut f64| {
        if let Some(sig) = eval_probe_sig(engine, store, probe, &cand_rec) {
            let loss = score_candidate(
                &sig,
                ref_sig,
                None,
                fp.stock_rms,
                &fp.antihalation,
                fp.is_approximate,
            );
            if loss + 1e-6 < *best_loss {
                *best_loss = loss;
                *best_sig = sig;
                *best_rec = cand_rec;
            }
        }
    };

    // 2 rounds of coarse -> fine coordinate search over exposure-safe physical darkroom knobs.
    // Deliberately keep enlarger.print_exposure = 1.0 and camera.exposure_compensation_ev = 0.0
    // so bright high-key (snow) or dark low-key (night) reference scenes never over/underexpose target photos!
    for round in 0..2 {
        // 1. Contrast slope: film_render.density_curve_gamma
        {
            let cur = best_rec.runtime.film_render.density_curve_gamma;
            let steps: &[f32] = if round == 0 {
                &[-0.12, -0.06, 0.06, 0.12]
            } else {
                &[-0.03, 0.03]
            };
            for &d in steps {
                let mut r = best_rec.clone();
                r.runtime.film_render.density_curve_gamma = (cur + d).clamp(0.86, 1.18);
                try_recipe(r, &mut best_rec, &mut best_sig, &mut best_loss);
            }
        }

        // 2. Gentle dichroic enlarger Y/M color filters (color negatives only, bounded +/-10)
        if !fp.scan_film && !fp.is_bw {
            let cur_y = best_rec.runtime.enlarger.y_filter_shift;
            let y_steps: &[f32] = if round == 0 {
                &[-8.0, -4.0, 4.0, 8.0]
            } else {
                &[-2.0, 2.0]
            };
            for &d in y_steps {
                let mut r = best_rec.clone();
                r.runtime.enlarger.y_filter_shift = (cur_y + d).clamp(-10.0, 10.0);
                try_recipe(r, &mut best_rec, &mut best_sig, &mut best_loss);
            }

            let cur_m = best_rec.runtime.enlarger.m_filter_shift;
            let m_steps: &[f32] = if round == 0 {
                &[-8.0, -4.0, 4.0, 8.0]
            } else {
                &[-2.0, 2.0]
            };
            for &d in m_steps {
                let mut r = best_rec.clone();
                r.runtime.enlarger.m_filter_shift = (cur_m + d).clamp(-10.0, 10.0);
                try_recipe(r, &mut best_rec, &mut best_sig, &mut best_loss);
            }
        }

        // 3. True black lift (only if genuine p0.1% shadow floor is lifted > 0.08!)
        if round == 0 {
            if !fp.scan_film && ref_sig.color.black_floor > 0.08 {
                for preflash in [0.015_f32, 0.035, 0.06] {
                    let mut r = best_rec.clone();
                    r.runtime.enlarger.preflash_exposure = preflash;
                    try_recipe(r, &mut best_rec, &mut best_sig, &mut best_loss);
                }
            } else if fp.scan_film && ref_sig.color.black_floor < 0.015 {
                let mut r = best_rec.clone();
                r.runtime.scanner.black_correction = true;
                r.runtime.scanner.black_level = 0.015;
                try_recipe(r, &mut best_rec, &mut best_sig, &mut best_loss);
            }
        }
    }

    Some((best_rec, best_sig, best_loss))
}

/// Exact eigendecomposition of a 2x2 symmetric matrix `[[a, b], [b, d]]`:
/// returns `(lambda1, lambda2, cos_theta, sin_theta)` where `A = R * diag(l1, l2) * R^T`.
fn sym_eig_2x2(a: f64, b: f64, d: f64) -> (f64, f64, f64, f64) {
    let tr = a + d;
    let diff = a - d;
    let disc = (diff * diff + 4.0 * b * b).sqrt();
    let l1 = 0.5 * (tr + disc);
    let l2 = 0.5 * (tr - disc);
    let theta = if b.abs() < 1e-12 && diff.abs() < 1e-12 {
        0.0
    } else {
        0.5 * (2.0 * b).atan2(diff)
    };
    let (s, c) = theta.sin_cos();
    (l1, l2, c, s)
}

fn sym_pow_2x2(m: [[f64; 2]; 2], power: f64) -> [[f64; 2]; 2] {
    let (l1, l2, c, s) = sym_eig_2x2(m[0][0], 0.5 * (m[0][1] + m[1][0]), m[1][1]);
    let p1 = l1.max(1e-7).powf(power);
    let p2 = l2.max(1e-7).powf(power);
    [
        [c * c * p1 + s * s * p2, c * s * (p1 - p2)],
        [c * s * (p1 - p2), s * s * p1 + c * c * p2],
    ]
}

fn matmul2(a: [[f64; 2]; 2], b: [[f64; 2]; 2]) -> [[f64; 2]; 2] {
    [
        [
            a[0][0] * b[0][0] + a[0][1] * b[1][0],
            a[0][0] * b[0][1] + a[0][1] * b[1][1],
        ],
        [
            a[1][0] * b[0][0] + a[1][1] * b[1][0],
            a[1][0] * b[0][1] + a[1][1] * b[1][1],
        ],
    ]
}

/// Closed-form regularized 2x2 Linear Monge-Kantorovich transport matrix in OKLab `(a, b)`,
/// blended 50% toward identity with singular values clamped to `[0.60, 1.40]` and polar rotation
/// clamped to `[-15 deg, +15 deg]`.
fn fit_monge_kantorovich_2x2(cov_cand: [[f32; 2]; 2], cov_ref: [[f32; 2]; 2]) -> [[f32; 2]; 2] {
    const LAMBDA: f64 = 0.0005;
    let sc = [
        [cov_cand[0][0] as f64 + LAMBDA, cov_cand[0][1] as f64],
        [cov_cand[1][0] as f64, cov_cand[1][1] as f64 + LAMBDA],
    ];
    let sr = [
        [cov_ref[0][0] as f64 + LAMBDA, cov_ref[0][1] as f64],
        [cov_ref[1][0] as f64, cov_ref[1][1] as f64 + LAMBDA],
    ];

    let sc_half = sym_pow_2x2(sc, 0.5);
    let sc_inv_half = sym_pow_2x2(sc, -0.5);
    let inner = matmul2(matmul2(sc_half, sr), sc_half);
    let inner_half = sym_pow_2x2(inner, 0.5);
    let t = matmul2(matmul2(sc_inv_half, inner_half), sc_inv_half);

    // Blend 50% toward identity for strong cross-motif safety
    let m = [
        [0.5 + 0.5 * t[0][0], 0.5 * t[0][1]],
        [0.5 * t[1][0], 0.5 + 0.5 * t[1][1]],
    ];

    // Clamp polar rotation angle (<= 15 deg) and singular values ([0.60, 1.40])
    let rot_angle = (m[1][0] - m[0][1]).atan2(m[0][0] + m[1][1]);
    let clamped_rot = rot_angle.clamp(-15.0_f64.to_radians(), 15.0_f64.to_radians());
    // Symmetric factor S = R(-rot_angle) * M, clamp eigenvalues of S, then reapply R(clamped_rot)
    let (sr_n, cr_n) = (-rot_angle).sin_cos();
    let r_neg = [[cr_n, -sr_n], [sr_n, cr_n]];
    let sym = matmul2(r_neg, m);
    let (l1, l2, c, s) = sym_eig_2x2(sym[0][0], 0.5 * (sym[0][1] + sym[1][0]), sym[1][1]);
    let cl1 = l1.clamp(0.60, 1.40);
    let cl2 = l2.clamp(0.60, 1.40);
    let sym_clamped = [
        [c * c * cl1 + s * s * cl2, c * s * (cl1 - cl2)],
        [c * s * (cl1 - cl2), s * s * cl1 + c * c * cl2],
    ];
    let (sr_p, cr_p) = clamped_rot.sin_cos();
    let r_pos = [[cr_p, -sr_p], [sr_p, cr_p]];
    let final_m = matmul2(r_pos, sym_clamped);
    [
        [final_m[0][0] as f32, final_m[0][1] as f32],
        [final_m[1][0] as f32, final_m[1][1] as f32],
    ]
}

/// Fit a portable, exposure-preserving, motif-safe `ReferenceGradeParams` strictly as the residual
/// delta between the finalist `hanatos2025` natural-probe render `cand_sig` and `ref_sig`.
fn fit_reference_grade(
    cand_sig: &ColorSignature,
    ref_sig: &ReferenceSignature,
) -> ReferenceGradeParams {
    let r = &ref_sig.color;

    // 1. Exposure-preserving 9-knot OKLab L residual tone curve:
    //    Anchors midtone exposure (`x = 0.50 -> 0.50`) so bright snow or dark night reference scenes
    //    never over/underexpose the target photo, transferring ONLY true black-floor lift, highlight
    //    ceiling roll-off, and gentle symmetric contrast S-curve!
    let black_lift_delta = if r.black_floor > 0.07 {
        ((r.black_floor - cand_sig.black_floor) * 0.55).clamp(-0.03, 0.07)
    } else {
        ((r.black_floor - cand_sig.black_floor) * 0.35).clamp(-0.03, 0.025)
    };
    let white_ceil_delta = ((r.white_ceiling - cand_sig.white_ceiling) * 0.55).clamp(-0.06, 0.035);
    let contrast_delta = ((r.contrast_spread - cand_sig.contrast_spread) * 0.14).clamp(-0.035, 0.035);

    let mut luma_knots = [0.0_f32; 9];
    for i in 0..9 {
        let x = i as f32 / 8.0;
        let w_black = (1.0 - x / 0.375).clamp(0.0, 1.0).powi(2);
        let w_white = ((x - 0.625) / 0.375).clamp(0.0, 1.0).powi(2);
        // Smooth symmetric S-curve: negative in shadows, zero at 0.5, positive in highlights
        let s_curve = -contrast_delta * (std::f32::consts::TAU * x).sin() * 0.5;
        let delta = w_black * black_lift_delta + w_white * white_ceil_delta + s_curve;
        luma_knots[i] = (x + delta).clamp(0.0, 1.0);
    }

    // 2. True neutral-confidence-weighted 3-zone OKLab split-toning residual (clamped +/-0.032)
    let clamp_tint = |rt: [f32; 2], ct: [f32; 2], conf: f32| -> [f32; 2] {
        let w = 0.65 * conf.clamp(0.0, 1.0);
        [
            ((rt[0] - ct[0]) * w).clamp(-0.032, 0.032),
            ((rt[1] - ct[1]) * w).clamp(-0.032, 0.032),
        ]
    };
    let shadow_tint = clamp_tint(r.shadow_tint, cand_sig.shadow_tint, r.neutral_zone_conf[0]);
    let midtone_tint = clamp_tint(r.midtone_tint, cand_sig.midtone_tint, r.neutral_zone_conf[1]);
    let highlight_tint = clamp_tint(r.highlight_tint, cand_sig.highlight_tint, r.neutral_zone_conf[2]);

    if r.is_monochrome {
        return ReferenceGradeParams {
            active: true,
            strength: 0.45,
            reference_name: ref_sig.reference_name.clone(),
            luma_knots,
            shadow_tint,
            midtone_tint,
            highlight_tint,
            chroma_matrix: [[0.0, 0.0], [0.0, 0.0]],
            sat_shadow: 0.0,
            sat_mid: 0.0,
            sat_highlight: 0.0,
            hue_shift_rad: [0.0; 6],
            hue_sat_gain: [1.0; 6],
        }
        .sanitized();
    }

    // 3. Regularized 2x2 Linear Monge-Kantorovich chroma transform (fitted on chromatic pixels only)
    let chroma_matrix = fit_monge_kantorovich_2x2(cand_sig.chroma_cov, r.chroma_cov);
    let det_m = (chroma_matrix[0][0] * chroma_matrix[1][1]
        - chroma_matrix[0][1] * chroma_matrix[1][0])
        .abs();
    let global_m_scale = det_m.sqrt().clamp(0.70, 1.35);

    // 4. Snow-proof per-zone saturation roll-off relative to `chroma_matrix` (gentle [0.74, 1.30]
    //    bounds so pale daylight/snow photos never bleach colorful target portraits!)
    let rich_ratio = (r.chromatic_c90 / cand_sig.chromatic_c90.max(0.03)).clamp(0.70, 1.35);
    let zone_sat = |rc: f32, cc: f32| -> f32 {
        let raw_ratio = rc / (cc.max(0.025) * global_m_scale);
        let blended = 0.55 * (rich_ratio / global_m_scale) + 0.45 * raw_ratio;
        (1.0 + 0.45 * (blended - 1.0)).clamp(0.74, 1.30)
    };
    let sat_shadow = zone_sat(r.chroma_zones[0], cand_sig.chroma_zones[0]);
    let sat_mid = zone_sat(r.chroma_zones[1], cand_sig.chroma_zones[1]);
    let sat_highlight = zone_sat(r.chroma_zones[2], cand_sig.chroma_zones[2]);

    // 5. Coverage-gated 6-sector hue shift & relative chroma gain (unobserved sectors stay 0.0 / 1.0!)
    let mut hue_shift_rad = [0.0_f32; 6];
    let mut hue_sat_gain = [1.0_f32; 6];
    let mid_total_scale = (global_m_scale * sat_mid).clamp(0.65, 1.45);
    for k in 0..6 {
        let cov = r.hue_coverage[k];
        if cov < 0.04 {
            continue;
        }
        let conf = (cov / 0.14).min(1.0);
        let mut dh = (r.hue_mean_offset_rad[k] - cand_sig.hue_mean_offset_rad[k]) as f64;
        while dh > PI {
            dh -= 2.0 * PI;
        }
        while dh < -PI {
            dh += 2.0 * PI;
        }
        hue_shift_rad[k] = ((dh as f32) * 0.60 * conf).clamp(-0.22, 0.22);
        let c_ratio = r.hue_median_chroma[k] / (cand_sig.hue_median_chroma[k].max(0.025) * mid_total_scale);
        hue_sat_gain[k] = (1.0 + 0.45 * conf * (c_ratio - 1.0)).clamp(0.80, 1.28);
    }

    ReferenceGradeParams {
        active: true,
        strength: 0.45,
        reference_name: ref_sig.reference_name.clone(),
        luma_knots,
        shadow_tint,
        midtone_tint,
        highlight_tint,
        chroma_matrix,
        sat_shadow,
        sat_mid,
        sat_highlight,
        hue_shift_rad,
        hue_sat_gain,
    }
    .sanitized()
}

/// Match an analyzed analog reference photograph against all bundled + overlay Spektrafilm
/// profiles and return the Top-N ranked recipes + portable `ReferenceGradeParams`.
pub fn match_reference_look(
    engine: &StudioEngine,
    store: &UserStore,
    ref_sig: &ReferenceSignature,
    target_img: Option<&ImageBuf>,
    options: &ReferenceMatchOptions,
) -> Result<ReferenceMatchReport> {
    let start = Instant::now();
    let max_cands = options.max_candidates.clamp(1, 5);
    let bank = get_or_build_profile_bank(engine, store, options.use_disk_cache)?;
    if bank.entries.is_empty() {
        bail!("ProfileColorBank contains no film profiles");
    }

    // Optional lightweight target-photo summaries:
    // (1) target sharpness for target-relative softness_delta
    // (2) target 6-sector hue coverage for gentle ranking tie-breaker (never corrupts LUT calibration!)
    let target_sharpness_score = target_img.map(measure_sharpness_score);
    let target_hue_cov = target_img.map(|img| analyze_color_signature(img).hue_coverage);

    let baseline_target_sharpness = target_sharpness_score.unwrap_or(0.88);
    let softness_delta =
        (baseline_target_sharpness - ref_sig.sharpness.sharpness_score).clamp(0.0, 0.85);

    // Stage 1: Fast whole-catalog screening with strict monochrome parity & exclusion of
    // false-color infrared/channel-swap stocks (and extreme bleach-bypass stocks unless reference
    // is genuinely ultra-desaturated even on its chromatic pixels!).
    let allow_bleach_bypass = !ref_sig.color.is_monochrome && ref_sig.color.chromatic_c90 < 0.052;
    let mut best_per_film: HashMap<String, (&ProfileFingerprint, f64)> = HashMap::new();
    for entry in &bank.entries {
        if entry.is_bw != ref_sig.color.is_monochrome {
            continue;
        }
        if entry.is_false_color {
            continue;
        }
        if entry.is_experimental_creative && !allow_bleach_bypass {
            continue;
        }
        if !options.include_approximate && entry.is_approximate {
            continue;
        }
        let loss = score_candidate(
            &entry.color,
            ref_sig,
            target_hue_cov.as_ref(),
            entry.stock_rms,
            &entry.antihalation,
            entry.is_approximate,
        );
        match best_per_film.get(&entry.film_id) {
            Some(&(_, prev_loss)) if prev_loss <= loss => {}
            _ => {
                best_per_film.insert(entry.film_id.clone(), (entry, loss));
            }
        }
    }
    // Fallback if include_approximate=false filtered everything
    if best_per_film.is_empty() {
        for entry in &bank.entries {
            if entry.is_bw != ref_sig.color.is_monochrome {
                continue;
            }
            let loss = score_candidate(
                &entry.color,
                ref_sig,
                target_hue_cov.as_ref(),
                entry.stock_rms,
                &entry.antihalation,
                entry.is_approximate,
            );
            match best_per_film.get(&entry.film_id) {
                Some(&(_, prev_loss)) if prev_loss <= loss => {}
                _ => {
                    best_per_film.insert(entry.film_id.clone(), (entry, loss));
                }
            }
        }
    }
    if best_per_film.is_empty() {
        bail!("no matching film profiles available for reference monochrome mode");
    }

    let mut stage1: Vec<(&ProfileFingerprint, f64)> = best_per_film.into_values().collect();
    stage1.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.film_id.cmp(&b.0.film_id)));
    stage1.truncate(8);

    // Load Film ProfileSummary lookup for Stage-2 optimization
    let overlay_dir = store.spektrafilm_overlay_dir();
    let overlay_opt = overlay_dir.is_dir().then_some(overlay_dir.as_path());
    let summary_map: HashMap<String, ProfileSummary> = engine
        .list_film_profile_summaries(overlay_opt)?
        .into_iter()
        .map(|s| (s.id.clone(), s))
        .collect();

    // Stage 2: Parallel neutral-probe darkroom optimization on Top-12 candidates
    let probe = build_neutral_probe_chart();
    let mut stage2: Vec<(
        &ProfileFingerprint,
        StudioRecipe,
        ColorSignature,
        f64,
    )> = stage1
        .par_iter()
        .filter_map(|(fp, _)| {
            let summary = summary_map.get(&fp.film_id)?;
            let (opt_rec, opt_sig, _neutral_loss) =
                optimize_candidate_darkroom(engine, store, &probe, fp, summary, ref_sig)?;
            let rank_loss = score_candidate(
                &opt_sig,
                ref_sig,
                target_hue_cov.as_ref(),
                fp.stock_rms,
                &fp.antihalation,
                fp.is_approximate,
            );
            Some((*fp, opt_rec, opt_sig, rank_loss))
        })
        .collect();

    stage2.sort_by(|a, b| a.3.total_cmp(&b.3).then_with(|| a.0.film_id.cmp(&b.0.film_id)));
    stage2.truncate(max_cands);

    // Re-evaluate only the Top-3 finalists with the exact `hanatos2025` spectral pipeline (+ default
    // enlarger/scanner LUTs) so `fit_reference_grade` cancels the true user-render / LUT color delta
    // with zero mallett2019-vs-hanatos2025 basis bias.
    let candidates: Vec<ReferenceMatchCandidate> = stage2
        .into_par_iter()
        .enumerate()
        .map(|(idx, (fp, darkroom_recipe, opt_sig, rank_loss))| {
            let score_pct = (100.0 * (-rank_loss * 1.15).exp()).clamp(25.0, 99.0) as f32;
            let mut hanatos_probe_rec = darkroom_recipe.clone();
            strip_spatial_keep_spectral(&mut hanatos_probe_rec);
            let final_sig = engine
                .render_image(
                    &probe,
                    &hanatos_probe_rec,
                    store,
                    None,
                    Some(ExportBackend::CpuF64),
                )
                .map(|r| analyze_color_signature(&r.linear_rec2020))
                .unwrap_or(opt_sig);
            let reference_grade = fit_reference_grade(&final_sig, ref_sig);
            ReferenceMatchCandidate {
                rank: idx + 1,
                film_id: fp.film_id.clone(),
                film_name: fp.film_name.clone(),
                print_profile: fp.print_profile.clone(),
                print_name: fp.print_name.clone(),
                scan_film: fp.scan_film,
                score_pct,
                is_bw: fp.is_bw,
                is_positive: fp.is_positive,
                darkroom_recipe,
                softness_delta,
                bloom_strength: ref_sig.sharpness.bloom_strength,
                estimated_grain_rms: ref_sig.grain.grain_rms_luma,
                estimated_grain_chroma: ref_sig.grain.grain_chroma_ratio,
                estimated_grain_clump: ref_sig.grain.grain_clump_scale,
                estimated_halation_strength: ref_sig.halation.halation_strength,
                reference_grade,
            }
        })
        .collect();

    Ok(ReferenceMatchReport {
        signature: ref_sig.clone(),
        target_sharpness_score,
        candidates,
        elapsed_ms: start.elapsed().as_millis() as u64,
    })
}

/// Non-destructively compose a full `StudioRecipe` from a selected `ReferenceMatchCandidate`
/// and live `ReferenceTransferControls` in <1 ms without re-running image analysis.
pub fn compose_matched_recipe(
    candidate: &ReferenceMatchCandidate,
    controls: &ReferenceTransferControls,
    current_recipe: &StudioRecipe,
) -> StudioRecipe {
    let mut rec = candidate.darkroom_recipe.clone();
    rec.name = format!("Match: {}", candidate.film_name);
    rec.film_active = true;
    rec.scan_film = candidate.scan_film;
    rec.print_profile = candidate.print_profile.clone();
    rec.force_print_positive = false;

    // Workflow mode: stay in SpektrafilmPlusLut if user already has an active LUT,
    // otherwise switch cleanly to Spektrafilm (including from Mode 3 LutPlusAnalogOptics).
    rec.lut = current_recipe.lut.clone();
    rec.mode = match current_recipe.mode {
        WorkflowMode::SpektrafilmPlusLut => WorkflowMode::SpektrafilmPlusLut,
        WorkflowMode::LutPlusAnalogOptics if current_recipe.lut.lut_id.is_some() => {
            WorkflowMode::SpektrafilmPlusLut
        }
        _ => WorkflowMode::Spektrafilm,
    };

    // Preserve user's export preferences, input color-space override, geometry, and unrelated spatial FX
    rec.export = current_recipe.export.clone();
    rec.input_color_space_override = current_recipe.input_color_space_override;
    rec.rotation = current_recipe.rotation;
    rec.crop = current_recipe.crop;
    rec.vintage_bokeh = current_recipe.vintage_bokeh.clone();
    rec.chromatic_aberration = current_recipe.chromatic_aberration.clone();
    rec.analog_defects = current_recipe.analog_defects.clone();
    rec.analog_video = current_recipe.analog_video.clone();
    rec.double_exposure = current_recipe.double_exposure.clone();
    rec.paper_frame = current_recipe.paper_frame.clone();
    rec.scanner_fx = current_recipe.scanner_fx.clone();

    // 1. Optical softness, MTF roll-off & highlight diffusion glow
    let soft_amt = if controls.softness_amount.is_finite() {
        controls.softness_amount.clamp(0.0, 1.5)
    } else {
        1.0
    };
    if controls.apply_softness && soft_amt > 0.01 {
        let d = (candidate.softness_delta * soft_amt).clamp(0.0, 1.0);
        rec.preconditioning.softening_sigma = (d * 0.90).clamp(0.0, 1.10);
        rec.runtime.camera.lens_blur_um = (d * 18.0).clamp(0.0, 24.0);
        rec.runtime.scanner.lens_blur = (d * 0.75).clamp(0.0, 1.20);
        let usm_scale = (1.0 - d * 0.78).clamp(0.18, 1.0);
        rec.runtime.scanner.unsharp_mask = [0.75 * usm_scale, 0.70 * usm_scale];
        let bloom = (candidate.bloom_strength * soft_amt).clamp(0.0, 1.0);
        if bloom > 0.18 {
            rec.runtime.camera.diffusion_filter.active = true;
            rec.runtime.camera.diffusion_filter.filter_family = "black_pro_mist".to_string();
            rec.runtime.camera.diffusion_filter.strength = (bloom * 0.70).clamp(0.0, 0.65);
        } else {
            rec.runtime.camera.diffusion_filter.active = false;
        }
    } else {
        rec.preconditioning.softening_sigma = 0.0;
        rec.runtime.camera.lens_blur_um = 0.0;
        rec.runtime.scanner.lens_blur = 0.0;
        rec.runtime.scanner.unsharp_mask = [0.7, 0.7];
        rec.runtime.camera.diffusion_filter.active = false;
    }

    // 2. Film grain & halation
    let gh_amt = if controls.grain_halation_amount.is_finite() {
        controls.grain_halation_amount.clamp(0.0, 1.5)
    } else {
        1.0
    };
    if controls.apply_grain_halation && gh_amt > 0.01 {
        rec.runtime.film_render.grain.active = true;
        let base_rms = scalar_stock_rms(&candidate.film_id);
        let measured_rms = (candidate.estimated_grain_rms * 240.0).clamp(3.0, 28.0);
        // Blend measured grain gently with stock baseline so compressed web JPEGs don't collapse grain
        let blended_rms = 0.55 * measured_rms + 0.45 * base_rms;
        let area_um2 = ((blended_rms / 10.0).powi(2) * 0.14 * gh_amt as f32).clamp(0.06, 1.40);
        rec.runtime.film_render.grain.agx_particle_area_um2 = area_um2 as f64;
        rec.runtime.film_render.grain.blur_dye_clouds_um =
            (0.9 + candidate.estimated_grain_clump * 2.1).clamp(0.9, 3.2);
        rec.grain_style.color_saturation = if candidate.is_bw {
            0.0
        } else {
            (candidate.estimated_grain_chroma / 1.1).clamp(0.15, 1.0)
        };

        // Keep 35mm by default; only suggest Half-Frame (18mm) when both grain clumpiness and softness strongly indicate sub-35mm
        if candidate.estimated_grain_clump > 0.78
            && candidate.softness_delta > 0.55
            && candidate.estimated_grain_rms > 0.035
        {
            rec.runtime.camera.film_format_mm = 18.0;
        } else {
            rec.runtime.camera.film_format_mm = 35.0;
        }

        if candidate.estimated_halation_strength > 0.12 {
            rec.runtime.film_render.halation.active = true;
            rec.runtime.film_render.halation.halation_amount =
                (1.0 + candidate.estimated_halation_strength * 1.2 * gh_amt).clamp(0.5, 2.5) as f64;
            rec.runtime.film_render.halation.boost_ev =
                (0.4 + candidate.estimated_halation_strength * 1.5 * gh_amt).clamp(0.0, 2.2);
            rec.runtime.film_render.halation.protect_ev = 1.75;
        } else {
            // Reference showed no halation glow: keep only subtle natural emulsion scatter even on remjet-free stocks
            rec.runtime.film_render.halation.halation_amount =
                (rec.runtime.film_render.halation.halation_amount.min(0.85) * gh_amt as f64)
                    .clamp(0.0, 1.2);
            rec.runtime.film_render.halation.boost_ev =
                rec.runtime.film_render.halation.boost_ev.min(0.4);
        }
    } else {
        rec.runtime.film_render.grain.active = false;
        rec.runtime.film_render.halation.active = false;
    }

    // 3. Portable pointwise residual OKLab color grade
    let fidelity = if controls.color_fidelity.is_finite() {
        controls.color_fidelity.clamp(0.0, 1.0)
    } else {
        0.45
    };
    let mut grade = candidate.reference_grade.sanitized();
    grade.strength = fidelity;
    grade.active = fidelity > 1e-4;
    rec.reference_grade = grade;

    rec
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use spektrafilm_lut::{Lut3D, LutColorSpace};
    use spektrafilm_math::precision::{from_f64, to_f64};

    use super::*;
    use crate::catalog::apply_stock_physical_defaults;
    use crate::lut_bake::bake_lumix_lut;
    use crate::recipe::{ExportBackend, WorkflowMode};
    use crate::reference_match::analyze::{analyze_color_signature, analyze_reference_image};
    use crate::reference_match::oklab::linear_rec2020_to_oklab;

    fn repo_data_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("data")
    }

    fn make_colorful_scene(w: u32, h: u32) -> ImageBuf {
        let mut img = ImageBuf::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let u = x as f64 / (w.saturating_sub(1).max(1)) as f64;
                let v = y as f64 / (h.saturating_sub(1).max(1)) as f64;
                let patch_x = (x * 4 / w.max(1)) % 4;
                let patch_y = (y * 4 / h.max(1)) % 4;
                let (r, g, b) = match (patch_x, patch_y) {
                    (0, 0) => (0.10, 0.32, 0.08),
                    (1, 0) => (0.14, 0.28, 0.56),
                    (2, 0) => (0.48, 0.30, 0.20),
                    (3, 0) => (0.58, 0.14, 0.12),
                    (0, 1) => (0.55, 0.45, 0.12),
                    (1, 1) => (0.16, 0.16, 0.16),
                    (2, 1) => (0.04, 0.04, 0.04),
                    (3, 1) => (0.72, 0.70, 0.68),
                    _ => (
                        (0.06 + 0.55 * u).powf(1.5),
                        (0.06 + 0.52 * v).powf(1.5),
                        (0.06 + 0.48 * (1.0 - 0.5 * (u + v))).powf(1.5),
                    ),
                };
                img.set(x, y, [from_f64(r), from_f64(g), from_f64(b)]);
            }
        }
        img
    }

    fn color_sig_distance(
        a: &crate::reference_match::analyze::ColorSignature,
        b: &crate::reference_match::analyze::ColorSignature,
    ) -> f64 {
        let mut d = 0.0_f64;
        for i in 0..9 {
            d += (a.luma_quantiles[i] - b.luma_quantiles[i]).abs() as f64;
        }
        d /= 9.0;
        for z in [
            (a.shadow_tint, b.shadow_tint),
            (a.midtone_tint, b.midtone_tint),
            (a.highlight_tint, b.highlight_tint),
        ] {
            d += 2.0 * ((z.0[0] - z.1[0]).hypot(z.0[1] - z.1[1]) as f64);
        }
        for i in 0..3 {
            d += (a.chroma_zones[i] - b.chroma_zones[i]).abs() as f64;
        }
        d
    }

    #[test]
    fn test_negative_positive_physics_and_darkroom_knobs() {
        let engine = StudioEngine::new_cpu_only(repo_data_dir()).expect("engine");
        let tmp = std::env::temp_dir().join(format!("lm_matcher_phys_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let store = UserStore::new(&tmp);

        let color_img = make_colorful_scene(96, 96);
        let mut bw_img = ImageBuf::new(96, 96);
        for y in 0..96 {
            for x in 0..96 {
                let t = ((x + y) as f64 / 190.0).powf(1.8);
                bw_img.set(x, y, [from_f64(t), from_f64(t), from_f64(t)]);
            }
        }

        let opts = ReferenceMatchOptions {
            use_disk_cache: false,
            ..Default::default()
        };
        let color_rep = match_reference_look(
            &engine,
            &store,
            &analyze_reference_image(&color_img, "color.jpg"),
            None,
            &opts,
        )
        .expect("color match");
        let bw_rep = match_reference_look(
            &engine,
            &store,
            &analyze_reference_image(&bw_img, "bw.jpg"),
            None,
            &opts,
        )
        .expect("bw match");

        assert_eq!(color_rep.candidates.len(), 3);
        assert_eq!(bw_rep.candidates.len(), 3);

        for c in color_rep.candidates.iter().chain(bw_rep.candidates.iter()) {
            if c.is_positive {
                assert!(
                    c.scan_film,
                    "positive stock {} must use scan_film=true",
                    c.film_id
                );
            } else {
                assert!(
                    !c.scan_film,
                    "negative stock {} must NOT use scan_film=true",
                    c.film_id
                );
                assert!(
                    c.print_profile.is_some(),
                    "negative stock {} must pair with a print paper",
                    c.film_id
                );
                assert!(
                    c.darkroom_recipe.runtime.enlarger.print_exposure_compensation,
                    "negative stock {} must preserve print_exposure_compensation=true",
                    c.film_id
                );
                assert!(
                    c.darkroom_recipe.runtime.camera.exposure_compensation_ev.abs() < 1e-6,
                    "negative stock {} must keep camera EV=0 and optimize print_exposure instead",
                    c.film_id
                );
            }
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_self_recognition_reala_100_and_ilford_hp5() {
        let engine = StudioEngine::new_cpu_only(repo_data_dir()).expect("engine");
        let tmp = std::env::temp_dir().join(format!("lm_matcher_self_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let store = UserStore::new(&tmp);
        let films = engine.list_film_profile_summaries(None).expect("catalog");
        let scene = make_colorful_scene(128, 128);

        let mut reala_rec = StudioRecipe::default();
        let reala_info = films
            .iter()
            .find(|f| f.id == "fujifilm_reala_100")
            .expect("reala 100");
        apply_stock_physical_defaults(&mut reala_rec, reala_info);
        reala_rec.runtime.camera.lens_blur_um = 8.0;
        let reala_ref = engine
            .render_image(&scene, &reala_rec, &store, None, Some(ExportBackend::CpuF64))
            .expect("render reala")
            .linear_rec2020;

        let reala_sig = analyze_reference_image(&reala_ref, "reala_100_ref.jpg");
        let opts = ReferenceMatchOptions {
            use_disk_cache: false,
            ..Default::default()
        };
        let rep = match_reference_look(&engine, &store, &reala_sig, Some(&scene), &opts)
            .expect("match reala");
        assert_eq!(rep.candidates.len(), 3);
        assert!(rep.candidates.iter().all(|c| !c.is_bw));

        let raw_dist = color_sig_distance(&analyze_color_signature(&scene), &reala_sig.color);
        let matched_rec = compose_matched_recipe(
            &rep.candidates[0],
            &ReferenceTransferControls::default(),
            &StudioRecipe::neutral_original(),
        );
        let matched_out = engine
            .render_image(&scene, &matched_rec, &store, None, Some(ExportBackend::CpuF64))
            .expect("render matched")
            .linear_rec2020;
        let matched_dist =
            color_sig_distance(&analyze_color_signature(&matched_out), &reala_sig.color);
        assert!(
            matched_dist < raw_dist * 0.60,
            "matched Reala 100 look did not reduce OKLab color distance by >40%: matched={matched_dist:.4}, raw={raw_dist:.4}"
        );

        let mut hp5_rec = StudioRecipe::default();
        let hp5_info = films
            .iter()
            .find(|f| f.id == "ilford_hp5_plus")
            .expect("hp5");
        apply_stock_physical_defaults(&mut hp5_rec, hp5_info);
        let hp5_ref = engine
            .render_image(&scene, &hp5_rec, &store, None, Some(ExportBackend::CpuF64))
            .expect("render hp5")
            .linear_rec2020;
        let hp5_sig = analyze_reference_image(&hp5_ref, "hp5_ref.jpg");
        assert!(hp5_sig.color.is_monochrome);
        let bw_rep = match_reference_look(&engine, &store, &hp5_sig, Some(&scene), &opts)
            .expect("match hp5");
        assert_eq!(bw_rep.candidates.len(), 3);
        assert!(bw_rep.candidates.iter().all(|c| c.is_bw));

        let bw_rec = compose_matched_recipe(
            &bw_rep.candidates[0],
            &ReferenceTransferControls::default(),
            &StudioRecipe::neutral_original(),
        );
        let bw_out = engine
            .render_image(&scene, &bw_rec, &store, None, Some(ExportBackend::CpuF64))
            .expect("render bw matched")
            .linear_rec2020;
        let bw_out_sig = analyze_color_signature(&bw_out);
        assert!(
            bw_out_sig.is_monochrome,
            "B&W matched output must remain monochrome: chroma_zones={:?}",
            bw_out_sig.chroma_zones
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_cross_motif_green_foliage_stays_green() {
        let engine = StudioEngine::new_cpu_only(repo_data_dir()).expect("engine");
        let tmp = std::env::temp_dir().join(format!("lm_matcher_xmotif_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let store = UserStore::new(&tmp);

        let mut warm_ref = ImageBuf::new(96, 96);
        for y in 0..96 {
            for x in 0..96 {
                let t = (0.10 + 0.75 * ((x + y) as f64 / 190.0)).powf(1.5);
                warm_ref.set(
                    x,
                    y,
                    [
                        from_f64((t * 1.10).min(0.95)),
                        from_f64((t * 0.62).min(0.85)),
                        from_f64((t * 0.30).min(0.75)),
                    ],
                );
            }
        }

        let mut green_target = ImageBuf::new(96, 96);
        for y in 0..96 {
            for x in 0..96 {
                let mod_v = 0.75 + 0.50 * ((x * 7 + y * 5) % 16) as f64 / 16.0;
                green_target.set(
                    x,
                    y,
                    [
                        from_f64((0.11 * mod_v).min(0.9)),
                        from_f64((0.44 * mod_v).min(0.9)),
                        from_f64((0.09 * mod_v).min(0.9)),
                    ],
                );
            }
        }

        let sig = analyze_reference_image(&warm_ref, "warm_portrait.jpg");
        let opts = ReferenceMatchOptions {
            use_disk_cache: false,
            ..Default::default()
        };
        let rep = match_reference_look(&engine, &store, &sig, Some(&green_target), &opts)
            .expect("cross-motif match");
        let rec = compose_matched_recipe(
            &rep.candidates[0],
            &ReferenceTransferControls::default(),
            &StudioRecipe::neutral_original(),
        );
        let out = engine
            .render_image(&green_target, &rec, &store, None, Some(ExportBackend::CpuF64))
            .expect("render green target")
            .linear_rec2020;

        let mut sum_a = 0.0_f64;
        let mut sum_b = 0.0_f64;
        let mut cnt = 0_usize;
        for px in out.pixels() {
            let rgb = [to_f64(px[0]), to_f64(px[1]), to_f64(px[2])];
            assert!(rgb.iter().all(|c| c.is_finite() && *c >= 0.0));
            let lab = linear_rec2020_to_oklab(rgb);
            sum_a += lab[1];
            sum_b += lab[2];
            cnt += 1;
        }
        let mean_a = sum_a / cnt as f64;
        let mean_b = sum_b / cnt as f64;
        assert!(
            mean_a < -0.025 && mean_b > 0.02,
            "cross-motif transfer wrecked green foliage! mean OKLab (a={mean_a:.4}, b={mean_b:.4})"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_matched_lut_is_invariant_to_open_target_photo() {
        let engine = StudioEngine::new_cpu_only(repo_data_dir()).expect("engine");
        let tmp = std::env::temp_dir().join(format!("lm_matcher_lutinv_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let store = UserStore::new(&tmp);

        let ref_img = make_colorful_scene(96, 96);
        let sig = analyze_reference_image(&ref_img, "ref.jpg");

        let mut dark_blue_target = ImageBuf::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                dark_blue_target.set(x, y, [from_f64(0.03), from_f64(0.05), from_f64(0.20)]);
            }
        }

        let opts = ReferenceMatchOptions {
            use_disk_cache: false,
            ..Default::default()
        };
        let rep_none = match_reference_look(&engine, &store, &sig, None, &opts).expect("match none");
        let rep_blue =
            match_reference_look(&engine, &store, &sig, Some(&dark_blue_target), &opts)
                .expect("match blue");

        let cand_none = &rep_none.candidates[0];
        let cand_blue = rep_blue
            .candidates
            .iter()
            .find(|c| c.film_id == cand_none.film_id && c.print_profile == cand_none.print_profile)
            .unwrap_or(&rep_blue.candidates[0]);

        let controls = ReferenceTransferControls {
            color_fidelity: 0.60,
            ..Default::default()
        };
        let rec_a = compose_matched_recipe(cand_none, &controls, &StudioRecipe::neutral_original());
        let rec_b = compose_matched_recipe(cand_blue, &controls, &StudioRecipe::neutral_original());

        let lut_a_path = tmp.join("a.cube");
        let lut_b_path = tmp.join("b.cube");
        bake_lumix_lut(&engine, &rec_a, &store, LutColorSpace::Srgb, 17, &lut_a_path)
            .expect("bake a");
        bake_lumix_lut(&engine, &rec_b, &store, LutColorSpace::Srgb, 17, &lut_b_path)
            .expect("bake b");

        let lut_a = Lut3D::from_file(&lut_a_path).expect("load a");
        let lut_b = Lut3D::from_file(&lut_b_path).expect("load b");
        let mut max_diff = 0.0_f32;
        for (pa, pb) in lut_a.table.iter().zip(lut_b.table.iter()) {
            for c in 0..3 {
                max_diff = max_diff.max((pa[c] - pb[c]).abs());
            }
        }
        assert!(
            max_diff < 1e-5,
            "baked LUT changed when a different target photo was open! max_diff={max_diff}"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_compose_matched_recipe_controls_and_mode3_switch() {
        let mut darkroom = StudioRecipe::default();
        darkroom.film_profile = "fujifilm_reala_100".to_string();
        darkroom.print_profile = Some("fujifilm_crystal_archive_typeii".to_string());
        darkroom.scan_film = false;

        let mut grade = ReferenceGradeParams::default();
        grade.active = true;
        grade.strength = 0.45;
        grade.reference_name = "reala.jpg".to_string();

        let cand = ReferenceMatchCandidate {
            rank: 1,
            film_id: "fujifilm_reala_100".to_string(),
            film_name: "Fujicolor Reala 100".to_string(),
            print_profile: Some("fujifilm_crystal_archive_typeii".to_string()),
            print_name: Some("Fujifilm Crystal Archive Type II".to_string()),
            scan_film: false,
            score_pct: 91.5,
            is_bw: false,
            is_positive: false,
            darkroom_recipe: darkroom,
            softness_delta: 0.45,
            bloom_strength: 0.35,
            estimated_grain_rms: 0.025,
            estimated_grain_chroma: 0.65,
            estimated_grain_clump: 0.58,
            estimated_halation_strength: 0.0,
            reference_grade: grade,
        };

        let mut current = StudioRecipe::neutral_original();
        current.mode = WorkflowMode::LutPlusAnalogOptics;
        current.paper_frame.active = true;
        current.vintage_bokeh.active = true;
        current.export.jpeg_quality = 91;

        let r1 = compose_matched_recipe(&cand, &ReferenceTransferControls::default(), &current);
        assert_eq!(r1.mode, WorkflowMode::Spektrafilm);
        assert!(r1.film_active);
        assert!(r1.reference_grade.active);
        assert!(r1.paper_frame.active);
        assert!(r1.vintage_bokeh.active);
        assert_eq!(r1.export.jpeg_quality, 91);
        assert!(r1.runtime.camera.lens_blur_um > 0.5);

        current.lut.lut_id = Some("my_lumix_lut".to_string());
        let r2 = compose_matched_recipe(&cand, &ReferenceTransferControls::default(), &current);
        assert_eq!(r2.mode, WorkflowMode::SpektrafilmPlusLut);

        let off_controls = ReferenceTransferControls {
            color_fidelity: 0.0,
            apply_softness: false,
            softness_amount: 1.0,
            apply_grain_halation: false,
            grain_halation_amount: 1.0,
        };
        let r3 = compose_matched_recipe(&cand, &off_controls, &current);
        assert!(!r3.reference_grade.active);
        assert_eq!(r3.preconditioning.softening_sigma, 0.0);
        assert_eq!(r3.runtime.camera.lens_blur_um, 0.0);
        assert!(!r3.runtime.camera.diffusion_filter.active);
        assert!(!r3.runtime.film_render.grain.active);
        assert!(!r3.runtime.film_render.halation.active);
    }

    #[test]
    fn test_finalist_reference_grade_fits_hanatos2025_pipeline() {
        let engine = StudioEngine::new_cpu_only(repo_data_dir()).expect("engine init");
        let tmp = std::env::temp_dir().join(format!("lm_match_hanatos_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let store = UserStore::new(&tmp);

        let probe = build_neutral_probe_chart();
        let mut reala_rec = StudioRecipe::default();
        reala_rec.film_profile = "fujifilm_reala_100".to_string();
        reala_rec.print_profile = Some("fujifilm_crystal_archive_typeii".to_string());
        reala_rec.scan_film = false;
        reala_rec.runtime.enlarger.print_exposure_compensation = true;
        reala_rec.runtime.camera.exposure_compensation_ev = 0.0;
        reala_rec.runtime.camera.auto_exposure = false;
        reala_rec.runtime.camera.lens_blur_um = 0.0;
        reala_rec.runtime.camera.diffusion_filter.active = false;
        reala_rec.runtime.film_render.grain.active = false;
        reala_rec.runtime.film_render.halation.active = false;
        reala_rec.runtime.enlarger.lens_blur = 0.0;
        reala_rec.runtime.enlarger.diffusion_filter.active = false;
        reala_rec.runtime.scanner.lens_blur = 0.0;
        reala_rec.runtime.scanner.unsharp_mask = [0.0, 0.0];
        reala_rec.preconditioning.softening_sigma = 0.0;
        reala_rec.preconditioning.highlight_headroom = 0.0;
        reala_rec.scanner_fx.light_noise_amount = 0.0;
        reala_rec.scanner_fx.shadow_noise_amount = 0.0;
        // Real user pipeline uses hanatos2025 + default enlarger/scanner LUTs
        assert_eq!(reala_rec.runtime.settings.rgb_to_raw_method, "hanatos2025");

        let rendered_hanatos = engine
            .render_image(&probe, &reala_rec, &store, None, Some(ExportBackend::CpuF64))
            .expect("hanatos render")
            .linear_rec2020;
        let hanatos_sig = analyze_color_signature(&rendered_hanatos);

        // Compare hanatos probe vs mallett probe on identical darkroom recipe
        let mut mallett_rec = reala_rec.clone();
        strip_spatial_for_probe(&mut mallett_rec);
        let rendered_mallett = engine
            .render_image(&probe, &mallett_rec, &store, None, Some(ExportBackend::CpuF64))
            .expect("mallett render")
            .linear_rec2020;
        let mallett_sig = analyze_color_signature(&rendered_mallett);

        let ref_sig = analyze_reference_image(&rendered_hanatos, "reala_hanatos_probe.png");
        let report = match_reference_look(
            &engine,
            &store,
            &ref_sig,
            None,
            &ReferenceMatchOptions::default(),
        )
        .expect("match");
        let cand = report
            .candidates
            .first()
            .expect("expected at least 1 finalist candidate");
        assert_eq!(
            cand.darkroom_recipe.runtime.settings.rgb_to_raw_method,
            "hanatos2025"
        );
        // Render the finalist under both the real `hanatos2025` pipeline and the fast `mallett2019`
        // screening surrogate, and verify `cand.reference_grade` matches the exact `hanatos2025` fit
        // (and reduces real-pipeline residual tint error vs. the old `mallett2019` fit).
        let mut cand_hanatos_rec = cand.darkroom_recipe.clone();
        strip_spatial_keep_spectral(&mut cand_hanatos_rec);
        let cand_hanatos_raw = engine
            .render_image(&probe, &cand_hanatos_rec, &store, None, Some(ExportBackend::CpuF64))
            .expect("cand hanatos raw")
            .linear_rec2020;
        let cand_hanatos_sig = analyze_color_signature(&cand_hanatos_raw);
        let expected_hanatos_grade = fit_reference_grade(&cand_hanatos_sig, &ref_sig);

        let mut cand_mallett_rec = cand.darkroom_recipe.clone();
        strip_spatial_for_probe(&mut cand_mallett_rec);
        let cand_mallett_raw = engine
            .render_image(&probe, &cand_mallett_rec, &store, None, Some(ExportBackend::CpuF64))
            .expect("cand mallett raw")
            .linear_rec2020;
        let cand_mallett_sig = analyze_color_signature(&cand_mallett_raw);
        let legacy_mallett_grade = fit_reference_grade(&cand_mallett_sig, &ref_sig);

        let fit_match_diff = (cand.reference_grade.midtone_tint[0]
            - expected_hanatos_grade.midtone_tint[0])
            .abs()
            .max(
                (cand.reference_grade.midtone_tint[1] - expected_hanatos_grade.midtone_tint[1])
                    .abs(),
            );
        assert!(
            fit_match_diff < 1e-6,
            "finalist reference_grade was not fitted against hanatos2025! diff={fit_match_diff}"
        );

        let graded_hanatos = crate::reference_match::apply_reference_grade(
            &cand_hanatos_raw,
            &ReferenceGradeParams {
                active: true,
                strength: 1.0,
                ..cand.reference_grade.clone()
            },
        );
        let graded_legacy = crate::reference_match::apply_reference_grade(
            &cand_hanatos_raw,
            &ReferenceGradeParams {
                active: true,
                strength: 1.0,
                ..legacy_mallett_grade
            },
        );
        // Compare full 256-patch probe pixelwise OKLab ΔE against the real `hanatos2025` target
        let mean_oklab_de = |a: &ImageBuf, b: &ImageBuf| -> f64 {
            let mut sum = 0.0_f64;
            let n = (a.width * a.height) as usize;
            for (pa, pb) in a.pixels().zip(b.pixels()) {
                let la = crate::reference_match::oklab::linear_rec2020_to_oklab([
                    spektrafilm_math::precision::to_f64(pa[0]).max(0.0),
                    spektrafilm_math::precision::to_f64(pa[1]).max(0.0),
                    spektrafilm_math::precision::to_f64(pa[2]).max(0.0),
                ]);
                let lb = crate::reference_match::oklab::linear_rec2020_to_oklab([
                    spektrafilm_math::precision::to_f64(pb[0]).max(0.0),
                    spektrafilm_math::precision::to_f64(pb[1]).max(0.0),
                    spektrafilm_math::precision::to_f64(pb[2]).max(0.0),
                ]);
                sum += ((la[0] - lb[0]).powi(2) + (la[1] - lb[1]).powi(2) + (la[2] - lb[2]).powi(2))
                    .sqrt();
            }
            sum / (n.max(1) as f64)
        };
        let de_new = mean_oklab_de(&graded_hanatos, &rendered_hanatos);
        let de_old = mean_oklab_de(&graded_legacy, &rendered_hanatos);
        let de_raw = mean_oklab_de(&cand_hanatos_raw, &rendered_hanatos);
        let _ = (&mallett_sig, &hanatos_sig);
        assert!(
            de_new <= de_old + 5e-4 && de_new < 0.035 && de_new <= de_raw + 0.005,
            "hanatos2025 finalist fit regressed full-probe OKLab ΔE: de_new={de_new:.5}, de_old={de_old:.5}, de_raw={de_raw:.5}"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_high_key_snow_scene_never_matches_experimental_metropolis_or_overexposes() {
        let engine = StudioEngine::new_cpu_only(repo_data_dir()).expect("engine init");
        let tmp = std::env::temp_dir().join(format!("lm_match_snow_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let store = UserStore::new(&tmp);

        // Realistic high-key daylight snow + pastel blue sky + warm brown twigs + dark car shadow
        let mut snow = ImageBuf::new(256, 256);
        for y in 0..256_u32 {
            for x in 0..256_u32 {
                if y < 105 {
                    let is_twig = ((x as i32 * 3 + y as i32) % 21).abs() < 3;
                    if is_twig {
                        snow.set(x, y, [from_f64(0.18), from_f64(0.09), from_f64(0.045)]);
                    } else {
                        // Crisp pastel sky blue
                        snow.set(x, y, [from_f64(0.46), from_f64(0.64), from_f64(0.88)]);
                    }
                } else if y < 126 && (80..180).contains(&x) {
                    // Warm cream car body + subtle rust trim
                    if y > 120 {
                        snow.set(x, y, [from_f64(0.32), from_f64(0.18), from_f64(0.06)]);
                    } else {
                        snow.set(x, y, [from_f64(0.76), from_f64(0.73), from_f64(0.64)]);
                    }
                } else if (126..136).contains(&y) && (80..180).contains(&x) {
                    // Deep neutral shadow under the car (~1.5% of image)
                    snow.set(x, y, [from_f64(0.012), from_f64(0.012), from_f64(0.014)]);
                } else {
                    // Bright cool-white snow (~55% of image)
                    snow.set(x, y, [from_f64(0.74), from_f64(0.78), from_f64(0.86)]);
                }
            }
        }

        let sig = analyze_reference_image(&snow, "buick_in_snow.jpg");
        assert!(
            !sig.halation.halation_detected,
            "snow daylight scene falsely triggered halation: {:?}",
            sig.halation
        );

        let opts = ReferenceMatchOptions {
            use_disk_cache: false,
            ..Default::default()
        };
        let rep = match_reference_look(&engine, &store, &sig, None, &opts).expect("match snow");
        assert_eq!(rep.candidates.len(), 3);

        let forbidden = [
            "lomography_lomochrome_metropolis",
            "fotufilm_infrared_color",
            "kodak_aerochrome_1443",
            "lomography_lomochrome_turquoise",
        ];
        for c in &rep.candidates {
            assert!(
                !forbidden.contains(&c.film_id.as_str()),
                "normal daylight snow photo matched experimental/false-color stock: {} (rank #{})",
                c.film_id,
                c.rank
            );
        }

        let top = &rep.candidates[0];
        // Must NOT overexpose the target photo just because snow has bright q50!
        if !top.scan_film {
            assert!(
                (0.92..=1.08).contains(&top.darkroom_recipe.runtime.enlarger.print_exposure),
                "high-key snow scene hijacked print_exposure to {} (should stay near 1.0)",
                top.darkroom_recipe.runtime.enlarger.print_exposure
            );
        } else {
            assert!(
                top.darkroom_recipe.runtime.camera.exposure_compensation_ev.abs() <= 0.2,
                "high-key snow scene hijacked camera EV to {}",
                top.darkroom_recipe.runtime.camera.exposure_compensation_ev
            );
        }
        assert!(
            (top.reference_grade.luma_knots[4] - 0.50).abs() < 0.06,
            "high-key snow scene warped midtone luma_knot[4] to {} (causes overexposure)",
            top.reference_grade.luma_knots[4]
        );

        // Applying Top-1 onto a warm yellow banana swatch must keep rich yellow color (NOT zombie gray!)
        let mut banana = ImageBuf::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                banana.set(x, y, [from_f64(0.66), from_f64(0.50), from_f64(0.14)]);
            }
        }
        let rec = compose_matched_recipe(
            top,
            &ReferenceTransferControls::default(),
            &StudioRecipe::neutral_original(),
        );
        let out = engine
            .render_image(&banana, &rec, &store, None, Some(ExportBackend::CpuF64))
            .expect("render banana")
            .linear_rec2020;
        let px = out.get(16, 16);
        let out_lab = crate::reference_match::oklab::linear_rec2020_to_oklab([
            spektrafilm_math::precision::to_f64(px[0]).max(0.0),
            spektrafilm_math::precision::to_f64(px[1]).max(0.0),
            spektrafilm_math::precision::to_f64(px[2]).max(0.0),
        ]);
        assert!(
            out_lab[2] > 0.08,
            "snow match bleached warm yellow target into gray! film={} OKLab={out_lab:?}",
            top.film_id
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
