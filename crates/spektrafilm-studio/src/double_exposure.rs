//! Physically & chemically accurate analog double-exposure simulation.
//!
//! Supports three distinct physical mechanisms in linear `ITU-R BT.2020`:
//! - **In-Camera Emulsion (`InCameraEmulsion`):** Accumulates linear photon irradiance
//!   (`H_total = H1 + H2`) before log10, H&D characteristic curve, DIR couplers & halation,
//!   including optional Schwarzschild reciprocity failure, sub-latent intermittency regression
//!   (non-commutative!), Clayden internal-trap desensitization, uniform pre-flash toe fog,
//!   optical absorption color gels with filter-factor compensation, redscale film-base inversion,
//!   and mechanical Splitzer aperture masking.
//! - **Negative Sandwich (`NegativeSandwich`):** Beer-Lambert optical density stacking
//!   (`D_total = w1 * D1 + w2 * D2`) of two separately developed negatives printed through
//!   wavelength-accurate extra film-base orange-mask attenuation.
//! - **Paper Split-Print (`PaperSplitPrint`):** Sequential enlarger exposure summing linear
//!   paper irradiances (`H_paper = H_p1 + H_p2`) before the photographic paper's H&D curve
//!   (with automatic linear positive projection fallback for slide/reversal films).

use rayon::prelude::*;
use spektrafilm_math::gaussian;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

use crate::engine::FullFrameCoord;
use crate::recipe::{
    DoubleExposureFitMode, DoubleExposureParams, OpticalColorFilter, SplitzerMode,
};

/// Optional second-exposure buffer and full-frame auto-balance metering offsets.
pub struct DoubleExposureContext<'a> {
    pub second_exposure: &'a ImageBuf,
    pub precomputed_exp1_ae_ev: Option<f32>,
    pub precomputed_exp2_ae_ev: Option<f32>,
}

impl<'a> DoubleExposureContext<'a> {
    pub fn new(second_exposure: &'a ImageBuf) -> Self {
        Self {
            second_exposure,
            precomputed_exp1_ae_ev: None,
            precomputed_exp2_ae_ev: None,
        }
    }
}

#[inline]
fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let span = (edge1 - edge0).max(1e-6);
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn rec2020_luma(r: f64, g: f64, b: f64) -> f64 {
    (0.2627 * r + 0.6780 * g + 0.0593 * b).max(0.0)
}

/// Realistic linear BT.2020 spectral transmittance triplets for photographic absorption gels.
pub fn optical_filter_gain_rec2020(
    filter: OpticalColorFilter,
    strength: f32,
    compensate_factor: bool,
) -> [f64; 3] {
    if filter == OpticalColorFilter::None {
        return [1.0, 1.0, 1.0];
    }
    let s = if strength.is_finite() {
        strength.clamp(0.0, 1.0) as f64
    } else {
        0.0
    };
    if s <= 1e-4 {
        return [1.0, 1.0, 1.0];
    }
    let base: [f64; 3] = match filter {
        OpticalColorFilter::None => [1.0, 1.0, 1.0],
        OpticalColorFilter::Red25 => [1.0, 0.14, 0.06],
        OpticalColorFilter::Orange21 => [1.0, 0.42, 0.08],
        OpticalColorFilter::Yellow8 => [1.0, 0.88, 0.14],
        OpticalColorFilter::Green11 => [0.22, 1.0, 0.28],
        OpticalColorFilter::Cyan => [0.10, 0.92, 1.0],
        OpticalColorFilter::Blue80A => [0.18, 0.48, 1.0],
        OpticalColorFilter::Magenta => [0.95, 0.16, 0.92],
        OpticalColorFilter::Warm85B => [1.0, 0.74, 0.44],
        OpticalColorFilter::Cool82C => [0.58, 0.82, 1.0],
    };
    let mut gain = [
        1.0 * (1.0 - s) + base[0] * s,
        1.0 * (1.0 - s) + base[1] * s,
        1.0 * (1.0 - s) + base[2] * s,
    ];
    if compensate_factor {
        let luma = rec2020_luma(gain[0], gain[1], gain[2]).max(0.18);
        let factor = (1.0 / luma).min(2.6);
        gain[0] *= factor;
        gain[1] *= factor;
        gain[2] *= factor;
    }
    gain
}

/// Evaluate smooth mechanical Splitzer aperture mask `(mask_exp1, mask_exp2)` at full-frame `(u, v)`.
#[inline]
pub fn eval_splitzer_masks(u: f64, v: f64, params: &DoubleExposureParams) -> (f64, f64) {
    if params.splitzer_mode == SplitzerMode::Off {
        return (1.0, 1.0);
    }
    let pos = params.splitzer_position.clamp(0.1, 0.9) as f64;
    let feather = (params.splitzer_feather.clamp(0.0, 0.45) as f64).max(0.002);
    let half = feather * 0.5;

    let t = match params.splitzer_mode {
        SplitzerMode::Off => return (1.0, 1.0),
        SplitzerMode::LeftRight => smoothstep(pos - half, pos + half, u),
        SplitzerMode::TopBottom => smoothstep(pos - half, pos + half, v),
        SplitzerMode::Diagonal => {
            let d = (u + v) * 0.5;
            smoothstep(pos - half, pos + half, d)
        }
        SplitzerMode::RadialCenter => {
            let dist = ((u - 0.5).hypot(v - 0.5) * 1.414213562).clamp(0.0, 1.5);
            let r = (pos * 0.95).clamp(0.08, 0.95);
            smoothstep(r - half, r + half, dist)
        }
    };

    let (m1, m2) = (1.0 - t, t);
    if params.splitzer_swap {
        (m2, m1)
    } else {
        (m1, m2)
    }
}

/// Compute required spatial overlap padding (in pixels) for tiled full-res double exposures.
pub fn max_double_exposure_padding_px(params: &DoubleExposureParams, full_long: f32) -> u32 {
    if !params.active {
        return 0;
    }
    let p = params.sanitized();
    let scale = (full_long / 1600.0).max(0.25);
    let soft_sigma = if p.exp2_softness_sigma > 0.05 {
        p.exp2_softness_sigma * scale
    } else {
        0.0
    };
    let redscale_sigma = if p.redscale_exp2 > 0.001 {
        p.redscale_exp2 * 1.1 * scale
    } else {
        0.0
    };
    let total_sigma = soft_sigma + redscale_sigma;
    if total_sigma <= 0.05 {
        0
    } else {
        (total_sigma * 3.0).ceil() as u32 + 4
    }
}

/// Bilinearly sample `exp2_full` into the current tile frame using full-frame geometry & slip transforms.
/// Pixels mapping outside the second frame return `[0, 0, 0]` (unexposed black film edge).
pub fn sample_aligned_exposure2(
    exp2_full: &ImageBuf,
    coord: FullFrameCoord,
    tile_w: u32,
    tile_h: u32,
    params: &DoubleExposureParams,
) -> ImageBuf {
    let p = params.sanitized();
    let full_w = coord.full_width.max(1) as f64;
    let full_h = coord.full_height.max(1) as f64;
    let full_aspect = full_w / full_h;

    let src_w = exp2_full.width.max(1) as f64;
    let src_h = exp2_full.height.max(1) as f64;
    let src_aspect = src_w / src_h;

    let (sx_fit, sy_fit) = match p.fit_mode {
        DoubleExposureFitMode::Stretch => (1.0, 1.0),
        DoubleExposureFitMode::Cover => {
            if src_aspect > full_aspect {
                (full_aspect / src_aspect, 1.0)
            } else {
                (1.0, src_aspect / full_aspect)
            }
        }
        DoubleExposureFitMode::Contain => {
            if src_aspect > full_aspect {
                (1.0, src_aspect / full_aspect)
            } else {
                (full_aspect / src_aspect, 1.0)
            }
        }
    };

    let rad = -(p.rotation_deg as f64).to_radians();
    let (sin_r, cos_r) = rad.sin_cos();
    let inv_scale = 1.0 / (p.scale as f64).max(0.1);
    let ox = p.offset_x as f64;
    let oy = p.offset_y as f64;
    let flip_x = p.flip_horizontal;
    let flip_y = p.flip_vertical;

    let mut out = ImageBuf::new(tile_w, tile_h);
    let max_x = (exp2_full.width.saturating_sub(1)) as i32;
    let max_y = (exp2_full.height.saturating_sub(1)) as i32;

    out.par_rows_mut().enumerate().for_each(|(ty, row)| {
        let v = (coord.origin_y as f64 + ty as f64 + 0.5) / full_h;
        let dy0 = v - 0.5 - oy;
        for tx in 0..tile_w {
            let u = (coord.origin_x as f64 + tx as f64 + 0.5) / full_w;
            let dx0 = (u - 0.5 - ox) * full_aspect;

            // Inverse rotation & uniform scale in square isotropic frame space
            let rx = (dx0 * cos_r - dy0 * sin_r) * inv_scale;
            let ry = (dx0 * sin_r + dy0 * cos_r) * inv_scale;

            let mut su = rx / full_aspect;
            let mut sv = ry;

            if flip_x {
                su = -su;
            }
            if flip_y {
                sv = -sv;
            }

            let fu = su * sx_fit + 0.5;
            let fv = sv * sy_fit + 0.5;

            let dst = (tx as usize) * 3;
            if fu < 0.0 || fu > 1.0 || fv < 0.0 || fv > 1.0 {
                row[dst] = from_f64(0.0);
                row[dst + 1] = from_f64(0.0);
                row[dst + 2] = from_f64(0.0);
                continue;
            }

            let px_x = (fu * src_w - 0.5).clamp(0.0, max_x.max(0) as f64);
            let px_y = (fv * src_h - 0.5).clamp(0.0, max_y.max(0) as f64);
            let x0 = px_x.floor() as i32;
            let y0 = px_y.floor() as i32;
            let x1 = (x0 + 1).min(max_x);
            let y1 = (y0 + 1).min(max_y);
            let fx = px_x - x0 as f64;
            let fy = px_y - y0 as f64;

            let p00 = exp2_full.get(x0 as u32, y0 as u32);
            let p10 = exp2_full.get(x1 as u32, y0 as u32);
            let p01 = exp2_full.get(x0 as u32, y1 as u32);
            let p11 = exp2_full.get(x1 as u32, y1 as u32);

            for c in 0..3 {
                let top = to_f64(p00[c]) * (1.0 - fx) + to_f64(p10[c]) * fx;
                let bot = to_f64(p01[c]) * (1.0 - fx) + to_f64(p11[c]) * fx;
                row[dst + c] = from_f64((top * (1.0 - fy) + bot * fy).max(0.0));
            }
        }
    });

    if p.exp2_softness_sigma > 0.05 {
        let sigma_px = p.exp2_softness_sigma * (coord.full_long() / 1600.0).max(0.25);
        out = gaussian::gaussian_blur(&out, sigma_px);
    }

    out
}

/// Smooth C¹ inverse-shoulder expansion for 8-bit SDR JPG inputs so highlights > 0.72 regain
/// realistic linear irradiance (~2.2) for H&D shoulder compression and halation.
#[inline]
pub fn expand_sdr_highlight(x: f64, strength: f64) -> f64 {
    let v = if x.is_finite() { x.max(0.0) } else { 0.0 };
    if strength <= 1e-4 || v <= 0.72 {
        return v;
    }
    let t = ((v - 0.72) / 0.28).clamp(0.0, 1.5);
    v + strength * 1.15 * t * t
}

/// Apply physical optical preprocessing to a single exposure buffer before emulsion exposure:
/// auto-balance gain, EV shift, SDR highlight reconstruction, spectral optical color gel, and
/// optional redscale film-base inversion.
pub fn prepare_single_exposure(
    img: &ImageBuf,
    ae_ev: f32,
    ev_shift: f32,
    sdr_highlight_expand: f32,
    filter: OpticalColorFilter,
    filter_strength: f32,
    filter_factor_comp: bool,
    redscale_amount: f32,
    full_long: f32,
) -> ImageBuf {
    let sdr = if sdr_highlight_expand.is_finite() {
        sdr_highlight_expand.clamp(0.0, 1.0) as f64
    } else {
        0.0
    };
    let rs = if redscale_amount.is_finite() {
        redscale_amount.clamp(0.0, 1.0) as f64
    } else {
        0.0
    };
    let total_ev = (if ae_ev.is_finite() { ae_ev } else { 0.0 }
        + if ev_shift.is_finite() { ev_shift } else { 0.0 }) as f64;
    let ev_scale = 2.0_f64.powf(total_ev.clamp(-8.0, 8.0));
    let gel = optical_filter_gain_rec2020(filter, filter_strength, filter_factor_comp);

    let mut out = img.clone();
    if rs > 0.001 {
        // Light travels through the orange-amber film base first, scattering slightly across the base thickness
        let base_blur_sigma = (rs as f32) * 1.1 * (full_long / 1600.0).max(0.25);
        if base_blur_sigma > 0.05 {
            out = gaussian::gaussian_blur(&out, base_blur_sigma);
        }
    }

    out.par_pixels_mut().for_each(|px| {
        let mut r = expand_sdr_highlight(to_f64(px[0]), sdr) * ev_scale * gel[0];
        let mut g = expand_sdr_highlight(to_f64(px[1]), sdr) * ev_scale * gel[1];
        let mut b = expand_sdr_highlight(to_f64(px[2]), sdr) * ev_scale * gel[2];

        if rs > 0.001 {
            // Redscale inverted emulsion stack: red-sensitive layer hit first; orange mask heavily absorbs G/B
            let g_att = 1.0 * (1.0 - rs) + 0.34 * rs;
            let b_att = 1.0 * (1.0 - rs) + 0.06 * rs;
            let r_boost = 1.0 + 0.32 * rs;
            // Mild cross-layer red penetration tinting mid-green into warm amber
            let red_bleed = r * 0.14 * rs;
            r = r * r_boost;
            g = g * g_att + red_bleed;
            b = b * b_att;
        }

        px[0] = from_f64(r.max(0.0));
        px[1] = from_f64(g.max(0.0));
        px[2] = from_f64(b.max(0.0));
    });

    out
}

/// Apply Schwarzschild low-intensity reciprocity failure (`p < 1.0`) smoothly to a single exposure.
/// Low-luminance pixels fall off slightly faster than highlights, with realistic channel shift.
#[inline]
fn apply_schwarzschild_pixel(r: f64, g: f64, b: f64, reciprocity_p: f64) -> [f64; 3] {
    if reciprocity_p >= 0.999 {
        return [r, g, b];
    }
    let luma = rec2020_luma(r, g, b);
    if luma >= 0.22 || luma <= 1e-6 {
        return [r, g, b];
    }
    let inv_exp = (1.0 / reciprocity_p.clamp(0.75, 1.0)) - 1.0;
    let base_ratio = (luma / 0.22).clamp(1e-4, 1.0);
    let scale_g = base_ratio.powf(inv_exp);
    // Subtle differential LIRF color shift (blue layer drops slightly faster than red on classic films)
    let scale_r = base_ratio.powf(inv_exp * 0.85);
    let scale_b = base_ratio.powf(inv_exp * 1.18);
    [r * scale_r, g * scale_g, b * scale_b]
}

/// Combine two preprocessed linear `ITU-R BT.2020` exposures in-camera (Modus A) before the
/// Spektrafilm filming/H&D/DIR/halation pipeline.
///
/// Order matters physically (non-commutative when `intermittency_decay > 0` or `clayden_desensitize > 0`):
/// Exposure 1 hits fresh emulsion first; sub-latent specks partially regress in dark shadows before
/// Exposure 2 arrives; intense highlights in Exposure 1 create internal electron traps (Clayden effect)
/// that desensitize the surface response to Exposure 2.
pub fn combine_in_camera_exposures(
    exp1_prep: &ImageBuf,
    exp2_prep: &ImageBuf,
    coord: FullFrameCoord,
    params: &DoubleExposureParams,
    apply_neutral_shoulder: bool,
) -> ImageBuf {
    let p = params.sanitized();
    let w = exp1_prep.width;
    let h = exp1_prep.height;
    let full_w = coord.full_width.max(1) as f64;
    let full_h = coord.full_height.max(1) as f64;
    let recip_p = p.reciprocity_p as f64;
    let decay = p.intermittency_decay as f64;
    let clayden = p.clayden_desensitize as f64;
    let fog = p.pre_flash_fog as f64;

    let mut out = ImageBuf::new(w, h);
    out.par_rows_mut().enumerate().for_each(|(ty, row)| {
        let v = (coord.origin_y as f64 + ty as f64 + 0.5) / full_h;
        let row_off = ty * (w as usize) * 3;
        for tx in 0..(w as usize) {
            let u = (coord.origin_x as f64 + tx as f64 + 0.5) / full_w;
            let idx = row_off + tx * 3;

            let [mut r1, mut g1, mut b1] = apply_schwarzschild_pixel(
                to_f64(exp1_prep.data[idx]),
                to_f64(exp1_prep.data[idx + 1]),
                to_f64(exp1_prep.data[idx + 2]),
                recip_p,
            );
            let [mut r2, mut g2, mut b2] = apply_schwarzschild_pixel(
                to_f64(exp2_prep.data[idx]),
                to_f64(exp2_prep.data[idx + 1]),
                to_f64(exp2_prep.data[idx + 2]),
                recip_p,
            );

            // Sub-latent image thermal regression on Exposure 1 shadows (non-commutative)
            let l1 = rec2020_luma(r1, g1, b1);
            if decay > 1e-4 {
                let stab = 1.0 - decay * (-l1 / 0.08).exp();
                r1 *= stab;
                g1 *= stab;
                b1 *= stab;
            }

            // Clayden internal-trap desensitization on Exposure 2 where Exposure 1 flashed intensely
            if clayden > 1e-4 {
                let trap = smoothstep(0.50, 1.45, l1);
                let sens = (1.0 - clayden * trap).clamp(0.05, 1.0);
                r2 *= sens;
                g2 *= sens;
                b2 *= sens;
            }

            let (m1, m2) = eval_splitzer_masks(u, v, &p);

            let mut out_rgb = [
                (r1 * m1 + r2 * m2 + fog).max(0.0),
                (g1 * m1 + g2 * m2 + fog).max(0.0),
                (b1 * m1 + b2 * m2 + fog).max(0.0),
            ];

            // Gentle neutral shoulder when no film emulation is active so linear sums > 1.0 don't clip abruptly
            if apply_neutral_shoulder {
                for ch in &mut out_rgb {
                    if *ch > 1.0 {
                        let ex = *ch - 1.0;
                        *ch = 1.0 + ex / (1.0 + 0.45 * ex);
                    }
                }
            }

            let dst = tx * 3;
            row[dst] = from_f64(out_rgb[0]);
            row[dst + 1] = from_f64(out_rgb[1]);
            row[dst + 2] = from_f64(out_rgb[2]);
        }
    });

    out
}

/// Beer-Lambert optical density stacking for Modus B (`NegativeSandwich`):
/// `D_total = w1 * m1 * D1 + w2 * m2 * D2`, where `w1 + w2 = 2.0` (`balance = 1.0 -> w1 = w2 = 1.0`).
pub fn combine_sandwich_densities(
    d1: &ImageBuf,
    d2: &ImageBuf,
    coord: FullFrameCoord,
    params: &DoubleExposureParams,
) -> ImageBuf {
    let p = params.sanitized();
    let w = d1.width;
    let h = d1.height;
    let full_w = coord.full_width.max(1) as f64;
    let full_h = coord.full_height.max(1) as f64;
    let bal = p.sandwich_density_balance as f64;
    let w1 = 2.0 / (1.0 + bal);
    let w2 = 2.0 * bal / (1.0 + bal);

    let mut out = ImageBuf::new(w, h);
    out.par_rows_mut().enumerate().for_each(|(ty, row)| {
        let v = (coord.origin_y as f64 + ty as f64 + 0.5) / full_h;
        let row_off = ty * (w as usize) * 3;
        for tx in 0..(w as usize) {
            let u = (coord.origin_x as f64 + tx as f64 + 0.5) / full_w;
            let (m1, m2) = eval_splitzer_masks(u, v, &p);
            let idx = row_off + tx * 3;
            let dst = tx * 3;
            for c in 0..3 {
                let v1 = to_f64(d1.data[idx + c]).max(0.0);
                let v2 = to_f64(d2.data[idx + c]).max(0.0);
                row[dst + c] = from_f64((w1 * m1 * v1 + w2 * m2 * v2).max(0.0));
            }
        }
    });
    out
}

/// Linear additive enlarger paper exposure for Modus C (`PaperSplitPrint`):
/// `H_paper = 2^enlarger_ev * (2*(1-r)*m1*H_p1 + 2*r*m2*H_p2) + pre_flash_fog`.
pub fn combine_paper_exposures(
    raw_p1: &ImageBuf,
    raw_p2: &ImageBuf,
    coord: FullFrameCoord,
    params: &DoubleExposureParams,
) -> ImageBuf {
    let p = params.sanitized();
    let w = raw_p1.width;
    let h = raw_p1.height;
    let full_w = coord.full_width.max(1) as f64;
    let full_h = coord.full_height.max(1) as f64;
    let ratio = p.paper_split_ratio as f64;
    let w1 = 2.0 * (1.0 - ratio);
    let w2 = 2.0 * ratio;
    let comp = 2.0_f64.powf(p.darkroom_enlarger_comp_ev as f64);
    let fog = p.pre_flash_fog as f64;

    let mut out = ImageBuf::new(w, h);
    out.par_rows_mut().enumerate().for_each(|(ty, row)| {
        let v = (coord.origin_y as f64 + ty as f64 + 0.5) / full_h;
        let row_off = ty * (w as usize) * 3;
        for tx in 0..(w as usize) {
            let u = (coord.origin_x as f64 + tx as f64 + 0.5) / full_w;
            let (m1, m2) = eval_splitzer_masks(u, v, &p);
            let idx = row_off + tx * 3;
            let dst = tx * 3;
            for c in 0..3 {
                let v1 = to_f64(raw_p1.data[idx + c]).max(0.0);
                let v2 = to_f64(raw_p2.data[idx + c]).max(0.0);
                row[dst + c] = from_f64((comp * (w1 * m1 * v1 + w2 * m2 * v2) + fog).max(0.0));
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_buf(w: u32, h: u32, rgb: [f64; 3]) -> ImageBuf {
        let mut img = ImageBuf::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.set(x, y, [from_f64(rgb[0]), from_f64(rgb[1]), from_f64(rgb[2])]);
            }
        }
        img
    }

    #[test]
    fn in_camera_linear_addition_beats_fade_and_respects_ev() {
        let mut params = DoubleExposureParams::default();
        params.active = true;
        params.exp1_ev = -1.0;
        params.exp2_ev = -1.0;
        params.sdr_highlight_expand = 0.0;
        params.intermittency_decay = 0.0;
        params.reciprocity_p = 1.0;
        params.clayden_desensitize = 0.0;
        params.pre_flash_fog = 0.0;

        let e1 = prepare_single_exposure(
            &solid_buf(4, 4, [0.01, 0.01, 0.01]),
            0.0,
            params.exp1_ev,
            0.0,
            OpticalColorFilter::None,
            0.0,
            true,
            0.0,
            1600.0,
        );
        let e2 = prepare_single_exposure(
            &solid_buf(4, 4, [0.50, 0.50, 0.50]),
            0.0,
            params.exp2_ev,
            0.0,
            OpticalColorFilter::None,
            0.0,
            true,
            0.0,
            1600.0,
        );
        let combined = combine_in_camera_exposures(&e1, &e2, FullFrameCoord::full(4, 4), &params, false);
        let px = combined.get(2, 2);
        // 0.5 * 0.01 + 0.5 * 0.50 = 0.255 linear irradiance
        assert!((to_f64(px[0]) - 0.255).abs() < 1e-4, "got {}", to_f64(px[0]));
    }

    #[test]
    fn intermittency_and_clayden_make_double_exposure_non_commutative() {
        let coord = FullFrameCoord::full(4, 4);
        let dark = solid_buf(4, 4, [0.03, 0.03, 0.03]);
        let mid = solid_buf(4, 4, [0.40, 0.40, 0.40]);
        let bright = solid_buf(4, 4, [1.30, 1.30, 1.30]);

        // 1. Sub-latent intermittency regression alone weakens Exposure 1 shadows (non-commutative)
        let mut p_int = DoubleExposureParams::default();
        p_int.active = true;
        p_int.intermittency_decay = 0.40;
        p_int.clayden_desensitize = 0.0;
        p_int.pre_flash_fog = 0.0;
        let i_ab = to_f64(combine_in_camera_exposures(&dark, &mid, coord, &p_int, false).get(2, 2)[0]);
        let i_ba = to_f64(combine_in_camera_exposures(&mid, &dark, coord, &p_int, false).get(2, 2)[0]);
        assert!(
            i_ab < i_ba - 0.005,
            "expected intermittency regression AB < BA: AB={i_ab}, BA={i_ba}"
        );

        // 2. Clayden internal-trap desensitization alone: bright first flash suppresses Exposure 2
        let mut p_cl = DoubleExposureParams::default();
        p_cl.active = true;
        p_cl.intermittency_decay = 0.0;
        p_cl.clayden_desensitize = 0.50;
        p_cl.pre_flash_fog = 0.0;
        let c_ab = to_f64(combine_in_camera_exposures(&bright, &mid, coord, &p_cl, false).get(2, 2)[0]);
        let c_ba = to_f64(combine_in_camera_exposures(&mid, &bright, coord, &p_cl, false).get(2, 2)[0]);
        assert!(
            c_ab < c_ba - 0.10,
            "expected Clayden desensitization AB < BA: AB={c_ab}, BA={c_ba}"
        );
    }

    #[test]
    fn sandwich_adds_beer_lambert_densities() {
        let mut params = DoubleExposureParams::default();
        params.active = true;
        params.sandwich_density_balance = 1.0;

        let d1 = solid_buf(4, 4, [0.6, 0.8, 1.0]);
        let d2 = solid_buf(4, 4, [0.4, 0.5, 0.3]);
        let stacked = combine_sandwich_densities(&d1, &d2, FullFrameCoord::full(4, 4), &params);
        let px = stacked.get(1, 1);
        assert!((to_f64(px[0]) - 1.0).abs() < 1e-4);
        assert!((to_f64(px[1]) - 1.3).abs() < 1e-4);
        assert!((to_f64(px[2]) - 1.3).abs() < 1e-4);
    }

    #[test]
    fn splitzer_partitions_frame_cleanly() {
        let mut params = DoubleExposureParams::default();
        params.splitzer_mode = SplitzerMode::LeftRight;
        params.splitzer_position = 0.5;
        params.splitzer_feather = 0.04;

        let (l1, l2) = eval_splitzer_masks(0.1, 0.5, &params);
        let (r1, r2) = eval_splitzer_masks(0.9, 0.5, &params);
        assert!((l1 - 1.0).abs() < 1e-6 && l2.abs() < 1e-6);
        assert!(r1.abs() < 1e-6 && (r2 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn sanitized_guards_nan_and_infinite() {
        let mut p = DoubleExposureParams::default();
        p.exp1_ev = f32::NAN;
        p.reciprocity_p = f32::INFINITY;
        p.scale = -5.0;
        let s = p.sanitized();
        assert!(s.exp1_ev.is_finite());
        assert!(s.reciprocity_p.is_finite() && s.reciprocity_p == 1.0);
        assert!(s.scale >= 0.5);
    }

    fn make_contrast_pair(w: u32, h: u32) -> (ImageBuf, ImageBuf) {
        let mut a = ImageBuf::new(w, h);
        let mut b = ImageBuf::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let u = x as f64 / (w.saturating_sub(1).max(1)) as f64;
                let v = y as f64 / (h.saturating_sub(1).max(1)) as f64;
                // Left bright warm, right deep shadow
                let la = if u < 0.5 { 0.85 } else { 0.04 };
                a.set(
                    x,
                    y,
                    [from_f64(la), from_f64(la * 0.72), from_f64(la * 0.45)],
                );
                // Top bright cool, bottom shadow
                let lb = if v < 0.5 { 0.80 } else { 0.05 };
                b.set(
                    x,
                    y,
                    [from_f64(lb * 0.5), from_f64(lb * 0.8), from_f64(lb)],
                );
            }
        }
        (a, b)
    }

    #[test]
    fn modes_a_b_c_distinct_and_tile_seamless() {
        let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let data_dir = repo_root.join("data");
        let tmp = std::env::temp_dir().join(format!("sf_de_e2e_{}", std::process::id()));
        let store = crate::store::UserStore::new(&tmp);
        let engine = crate::engine::StudioEngine::new_cpu_only(&data_dir).expect("cpu engine");

        let (img1, img2) = make_contrast_pair(96, 96);
        let mut mode_outputs: Vec<ImageBuf> = Vec::new();

        for mode in [
            crate::recipe::DoubleExposureMode::InCameraEmulsion,
            crate::recipe::DoubleExposureMode::NegativeSandwich,
            crate::recipe::DoubleExposureMode::PaperSplitPrint,
        ] {
            let mut rec = crate::recipe::StudioRecipe::default();
            rec.film_profile = "kodak_portra_400".to_string();
            rec.runtime.film_render.grain.active = false;
            rec.runtime.film_render.halation.active = false;
            rec.double_exposure.active = true;
            rec.double_exposure.mode = mode;
            rec.double_exposure.auto_balance_ev = false;
            rec.double_exposure.exp1_ev = -0.7;
            rec.double_exposure.exp2_ev = -0.7;
            rec.double_exposure.offset_x = 0.05;
            rec.double_exposure.rotation_deg = 8.0;
            rec.double_exposure.splitzer_mode = SplitzerMode::Diagonal;
            rec.double_exposure.splitzer_feather = 0.15;

            let de_ctx = DoubleExposureContext::new(&img2);
            let full = engine
                .render_image_with_double_exposure(
                    &img1,
                    &rec,
                    &store,
                    None,
                    Some(crate::recipe::ExportBackend::CpuF64),
                    None,
                    None,
                    Some(&de_ctx),
                )
                .expect("full render");

            let tiled = crate::tiled::render_image_tiled_with_context(
                &engine,
                &img1,
                &rec,
                &store,
                64,
                16,
                Some(crate::recipe::ExportBackend::CpuF64),
                None,
                Some(&img2),
                None,
                None,
            )
            .expect("tiled render");

            let max_diff = full
                .linear_rec2020
                .data
                .iter()
                .zip(tiled.linear_rec2020.data.iter())
                .map(|(&a, &b)| (to_f64(a) - to_f64(b)).abs())
                .fold(0.0_f64, f64::max);
            assert!(
                max_diff < 0.015,
                "mode {mode:?} tiled mismatch: max_diff={max_diff}"
            );
            mode_outputs.push(full.linear_rec2020);
        }

        // Verify all 3 physical modes produce genuinely distinct results
        let mean_abs = |x: &ImageBuf, y: &ImageBuf| -> f64 {
            let sum: f64 = x
                .data
                .iter()
                .zip(y.data.iter())
                .map(|(&a, &b)| (to_f64(a) - to_f64(b)).abs())
                .sum();
            sum / x.data.len().max(1) as f64
        };
        let d_ab = mean_abs(&mode_outputs[0], &mode_outputs[1]);
        let d_ac = mean_abs(&mode_outputs[0], &mode_outputs[2]);
        let d_bc = mean_abs(&mode_outputs[1], &mode_outputs[2]);
        assert!(d_ab > 0.01, "expected Modus A != B, got mean_abs={d_ab}");
        assert!(d_ac > 0.01, "expected Modus A != C, got mean_abs={d_ac}");
        assert!(d_bc > 0.01, "expected Modus B != C, got mean_abs={d_bc}");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
