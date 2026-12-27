//! Blind single-image analog reference photograph analyzer:
//! - OKLab tonal curve, 3-zone split-toning, chroma covariance, 6-sector hue profile, sepia-aware B&W detection
//! - Flat-patch bilinear-detrended grain RMS, chroma ratio, spatial clumpiness & flat-patch noise PSD
//! - Noise-floor-compensated FFT MTF ratio, perpendicular 10%->90% ESF edge spread width & highlight bloom
//! - Highlight-adjacent red-orange halation excess detection

use std::collections::VecDeque;
use std::f64::consts::{FRAC_PI_3, FRAC_PI_6, PI, TAU};

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use spektrafilm_math::colorspace::{
    REC2020_TO_XYZ_F64, XYZ_TO_SRGB_F64, convert_rgb_linear, srgb_encode_f64,
};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::to_f64;

use crate::engine::resize_max_dim;

use super::oklab::linear_rec2020_to_oklab;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorSignature {
    pub is_monochrome: bool,
    /// OKLab L quantiles at `[p1, p5, p15, p30, p50, p70, p85, p95, p99]`.
    pub luma_quantiles: [f32; 9],
    /// True dark shadow black floor (`p0.1%` OKLab L — immune to bright high-key snow scenes).
    pub black_floor: f32,
    /// Highlight ceiling (`p99.5%` OKLab L).
    pub white_ceiling: f32,
    /// Exposure-invariant normalized tonal contrast `(p85 - p15) / (p99.5 - p0.1)`.
    pub contrast_spread: f32,
    /// Median OKLab `(a, b)` of near-neutral pixels in shadows (`L in [0.04, 0.30]`), scaled by confidence.
    pub shadow_tint: [f32; 2],
    /// Median OKLab `(a, b)` of near-neutral pixels in midtones (`L in [0.30, 0.70]`), scaled by confidence.
    pub midtone_tint: [f32; 2],
    /// Median OKLab `(a, b)` of near-neutral pixels in highlights (`L in [0.70, 0.96]`), scaled by confidence.
    pub highlight_tint: [f32; 2],
    /// Confidence `[0, 1]` of genuine near-neutral pixel support in `[shadows, midtones, highlights]`.
    pub neutral_zone_conf: [f32; 3],
    /// Representative chromatic OKLab chroma in `[shadows, midtones, highlights]` (immune to neutral snow/wall area).
    pub chroma_zones: [f32; 3],
    /// 75th percentile OKLab chroma over chromatic pixels (`C > 0.03`).
    pub chromatic_c75: f32,
    /// 90th percentile OKLab chroma over chromatic pixels (`C > 0.03`).
    pub chromatic_c90: f32,
    /// 2x2 OKLab `(a, b)` covariance matrix over chromatic midtones (`L in [0.15, 0.85]`).
    pub chroma_cov: [[f32; 2]; 2],
    /// Fraction of chromatic pixels (`C > 0.03`) in each 60-degree OKLab hue sector.
    pub hue_coverage: [f32; 6],
    /// Circular mean hue offset (radians) from sector center in each 60-degree sector.
    pub hue_mean_offset_rad: [f32; 6],
    /// Median OKLab chroma in each 60-degree hue sector.
    pub hue_median_chroma: [f32; 6],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharpnessSignature {
    /// Median 10%->90% edge rise width as a fraction of the image's long edge.
    pub median_edge_width_norm: f32,
    /// Noise-compensated high-frequency (`0.22..0.42 cyc/px`) to mid-frequency (`0.05..0.14`) FFT energy ratio.
    pub hf_mf_ratio: f32,
    /// Unified sharpness score in `[0.0, 1.0]` (`1.0` = razor-sharp digital, `0.55` = classic 35mm, `0.20` = soft vintage).
    pub sharpness_score: f32,
    /// Neutral highlight diffusion bloom strength (`0.0..=1.0`).
    pub bloom_strength: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrainSignature {
    /// Median MAD-based OKLab luminance residual standard deviation in flat midtone blocks.
    pub grain_rms_luma: f32,
    /// Ratio of chromatic `(a, b)` residual RMS to luminance residual RMS.
    pub grain_chroma_ratio: f32,
    /// Ratio of 2x-downsampled residual energy to native-scale residual energy (higher = clumpier grain).
    pub grain_clump_scale: f32,
    /// Number of flat midtone blocks used for estimation.
    pub flat_block_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HalationSignature {
    /// Red-orange excess `(R - 0.5*(G+B))` in dark fringes bordering bright highlights vs. dark baseline.
    pub red_orange_excess: f32,
    pub halation_detected: bool,
    /// Normalized halation intensity (`0.0..=1.0`).
    pub halation_strength: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceSignature {
    pub reference_name: String,
    pub source_width: u32,
    pub source_height: u32,
    pub color: ColorSignature,
    pub sharpness: SharpnessSignature,
    pub grain: GrainSignature,
    pub halation: HalationSignature,
}

#[inline]
fn quantile_sorted(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (q.clamp(0.0, 1.0) * (sorted.len() - 1) as f64).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

#[inline]
fn median_in_place(vals: &mut [f64]) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let mid = vals.len() / 2;
    if vals.len() % 2 == 1 {
        vals[mid]
    } else {
        0.5 * (vals[mid - 1] + vals[mid])
    }
}

#[inline]
fn mad_std(vals: &[f64]) -> f64 {
    if vals.len() < 4 {
        return 0.0;
    }
    let mut copy = vals.to_vec();
    let med = median_in_place(&mut copy);
    for v in &mut copy {
        *v = (*v - med).abs();
    }
    1.4826 * median_in_place(&mut copy)
}

#[inline]
fn wrap_pi(mut a: f64) -> f64 {
    while a > PI {
        a -= TAU;
    }
    while a < -PI {
        a += TAU;
    }
    a
}

/// Compute true neutral-axis split-toning tint from genuinely near-neutral pixels (`C < neutral_thresh`)
/// together with neutral support confidence `[0, 1]` and chromatic-pixel representative chroma
/// (immune to huge neutral white-snow or gray-wall areas diluting the zone chroma!).
fn neutral_zone_stats(zone: &[(f64, f64, f64)], is_monochrome: bool) -> ([f32; 2], f32, f32) {
    if zone.is_empty() {
        return ([0.0, 0.0], 0.0, 0.0);
    }
    let neutral_thresh = if is_monochrome { 0.085 } else { 0.042 };
    let mut na = Vec::new();
    let mut nb = Vec::new();
    let mut chrom_cs = Vec::new();
    let mut all_cs = Vec::with_capacity(zone.len());
    for &(a, b, c) in zone {
        all_cs.push(c);
        if c < neutral_thresh {
            na.push(a);
            nb.push(b);
        }
        if c > 0.025 {
            chrom_cs.push(c);
        }
    }
    let n = zone.len() as f64;
    let conf = if is_monochrome {
        (na.len() as f64 / (n * 0.15).max(3.0)).min(1.0)
    } else {
        (na.len() as f64 / (n * 0.08).max(4.0)).min(1.0)
    };
    let tint = if na.len() >= 2 {
        let ma = median_in_place(&mut na) * conf;
        let mb = median_in_place(&mut nb) * conf;
        [ma as f32, mb as f32]
    } else {
        [0.0, 0.0]
    };

    let zone_chroma = if is_monochrome {
        median_in_place(&mut all_cs)
    } else if chrom_cs.len() >= 4 {
        median_in_place(&mut chrom_cs)
    } else {
        all_cs.sort_by(|x, y| x.total_cmp(y));
        quantile_sorted(&all_cs, 0.75)
    };
    (tint, conf as f32, zone_chroma as f32)
}

/// Analyze OKLab color, tonal quantiles, split-toning, chroma covariance, and 6-sector hue stats.
pub fn analyze_color_signature(img_linear_rec2020: &ImageBuf) -> ColorSignature {
    let small = if img_linear_rec2020.width.max(img_linear_rec2020.height) > 512 {
        std::borrow::Cow::Owned(resize_max_dim(img_linear_rec2020, 512))
    } else {
        std::borrow::Cow::Borrowed(img_linear_rec2020)
    };

    let n = small.pixel_count().max(1);
    let mut ls = Vec::with_capacity(n);
    let mut chromas = Vec::with_capacity(n);
    let mut ab_mid_all: Vec<(f64, f64)> = Vec::with_capacity(n);

    let mut sh_zone: Vec<(f64, f64, f64)> = Vec::new();
    let mut mid_zone: Vec<(f64, f64, f64)> = Vec::new();
    let mut hi_zone: Vec<(f64, f64, f64)> = Vec::new();

    let mut sector_sin = [0.0_f64; 6];
    let mut sector_cos = [0.0_f64; 6];
    let mut sector_chromas: [Vec<f64>; 6] = Default::default();
    let mut total_chromatic = 0_usize;

    let mut sum_c = 0.0_f64;
    for px in small.pixels() {
        let rgb = [
            to_f64(px[0]).clamp(0.0, 1.0),
            to_f64(px[1]).clamp(0.0, 1.0),
            to_f64(px[2]).clamp(0.0, 1.0),
        ];
        let lab = linear_rec2020_to_oklab(rgb);
        let l = lab[0].clamp(0.0, 1.0);
        let a = lab[1];
        let b = lab[2];
        let c = a.hypot(b);

        ls.push(l);
        chromas.push(c);
        sum_c += c;

        if (0.15..=0.85).contains(&l) {
            ab_mid_all.push((a, b));
        }
        if (0.04..0.30).contains(&l) {
            sh_zone.push((a, b, c));
        } else if (0.30..0.70).contains(&l) {
            mid_zone.push((a, b, c));
        } else if (0.70..=0.96).contains(&l) {
            hi_zone.push((a, b, c));
        }

        if c > 0.03 {
            total_chromatic += 1;
            let mut angle = b.atan2(a);
            if angle < 0.0 {
                angle += TAU;
            }
            let shifted = (angle + FRAC_PI_6) % TAU;
            let sector = ((shifted / FRAC_PI_3).floor() as usize) % 6;
            let center = (sector as f64) * FRAC_PI_3;
            let diff = wrap_pi(angle - center);
            sector_sin[sector] += diff.sin();
            sector_cos[sector] += diff.cos();
            sector_chromas[sector].push(c);
        }
    }

    ls.sort_by(|a, b| a.total_cmp(b));
    let qs = [0.01, 0.05, 0.15, 0.30, 0.50, 0.70, 0.85, 0.95, 0.99];
    let mut luma_quantiles = [0.0_f32; 9];
    for i in 0..9 {
        luma_quantiles[i] = quantile_sorted(&ls, qs[i]) as f32;
    }
    let black_floor = quantile_sorted(&ls, 0.001) as f32;
    let white_ceiling = quantile_sorted(&ls, 0.995) as f32;
    let contrast_spread = ((luma_quantiles[6] - luma_quantiles[2])
        / (white_ceiling - black_floor).max(0.25))
    .clamp(0.15, 1.0);

    // Monochrome + sepia-toned B&W detection via both absolute chroma and centered chroma spread
    let mut chromas_sorted = chromas;
    chromas_sorted.sort_by(|a, b| a.total_cmp(b));
    let c95 = quantile_sorted(&chromas_sorted, 0.95);
    let mean_c = sum_c / (n as f64);

    let mut chromatic_cs: Vec<f64> = chromas_sorted.iter().copied().filter(|&c| c > 0.03).collect();
    let (chromatic_c75, chromatic_c90) = if chromatic_cs.len() >= 4 {
        (
            quantile_sorted(&chromatic_cs, 0.75) as f32,
            quantile_sorted(&chromatic_cs, 0.90) as f32,
        )
    } else {
        chromatic_cs.clear();
        (
            quantile_sorted(&chromas_sorted, 0.75) as f32,
            quantile_sorted(&chromas_sorted, 0.90) as f32,
        )
    };

    let (a_med, b_med) = if !ab_mid_all.is_empty() {
        let mut a_vals: Vec<f64> = ab_mid_all.iter().map(|p| p.0).collect();
        let mut b_vals: Vec<f64> = ab_mid_all.iter().map(|p| p.1).collect();
        (median_in_place(&mut a_vals), median_in_place(&mut b_vals))
    } else {
        (0.0, 0.0)
    };
    let mut spread: Vec<f64> = ab_mid_all
        .iter()
        .map(|&(a, b)| (a - a_med).hypot(b - b_med))
        .collect();
    spread.sort_by(|a, b| a.total_cmp(b));
    let c_spread_95 = if spread.is_empty() {
        c95
    } else {
        quantile_sorted(&spread, 0.95)
    };
    let is_monochrome = c95 < 0.025 || (c_spread_95 < 0.018 && mean_c < 0.060);

    let (shadow_tint, conf_sh, c_sh) = neutral_zone_stats(&sh_zone, is_monochrome);
    let (midtone_tint, conf_mid, c_mid) = neutral_zone_stats(&mid_zone, is_monochrome);
    let (highlight_tint, conf_hi, c_hi) = neutral_zone_stats(&hi_zone, is_monochrome);

    // 2x2 OKLab (a, b) covariance over chromatic midtone pixels (so white snow / gray walls don't
    // collapse the chromatic covariance and desaturate the target photo!)
    let ab_cov_src: Vec<(f64, f64)> = if !is_monochrome {
        let chrom_ab: Vec<(f64, f64)> = ab_mid_all
            .iter()
            .copied()
            .filter(|&(a, b)| a.hypot(b) > 0.025)
            .collect();
        if chrom_ab.len() >= 12 {
            chrom_ab
        } else {
            ab_mid_all
        }
    } else {
        ab_mid_all
    };
    let chroma_cov = if ab_cov_src.len() >= 4 {
        let inv = 1.0 / (ab_cov_src.len() as f64);
        let ma = ab_cov_src.iter().map(|p| p.0).sum::<f64>() * inv;
        let mb = ab_cov_src.iter().map(|p| p.1).sum::<f64>() * inv;
        let mut c00 = 0.0_f64;
        let mut c01 = 0.0_f64;
        let mut c11 = 0.0_f64;
        for &(a, b) in &ab_cov_src {
            let da = a - ma;
            let db = b - mb;
            c00 += da * da;
            c01 += da * db;
            c11 += db * db;
        }
        [
            [(c00 * inv) as f32, (c01 * inv) as f32],
            [(c01 * inv) as f32, (c11 * inv) as f32],
        ]
    } else {
        [[0.0, 0.0], [0.0, 0.0]]
    };

    let mut hue_coverage = [0.0_f32; 6];
    let mut hue_mean_offset_rad = [0.0_f32; 6];
    let mut hue_median_chroma = [0.0_f32; 6];
    if total_chromatic > 0 {
        let inv_tot = 1.0 / (total_chromatic as f64);
        for k in 0..6 {
            let cnt = sector_chromas[k].len();
            hue_coverage[k] = (cnt as f64 * inv_tot) as f32;
            if cnt > 0 {
                hue_mean_offset_rad[k] = sector_sin[k].atan2(sector_cos[k]) as f32;
                hue_median_chroma[k] = median_in_place(&mut sector_chromas[k]) as f32;
            }
        }
    }

    ColorSignature {
        is_monochrome,
        luma_quantiles,
        black_floor,
        white_ceiling,
        contrast_spread,
        shadow_tint,
        midtone_tint,
        highlight_tint,
        neutral_zone_conf: [conf_sh, conf_mid, conf_hi],
        chroma_zones: [c_sh, c_mid, c_hi],
        chromatic_c75,
        chromatic_c90,
        chroma_cov,
        hue_coverage,
        hue_mean_offset_rad,
        hue_median_chroma,
    }
}

struct OklabPlanes {
    w: usize,
    h: usize,
    l: Vec<f64>,
    a: Vec<f64>,
    b: Vec<f64>,
}

fn to_oklab_planes(img: &ImageBuf) -> OklabPlanes {
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    let mut l = Vec::with_capacity(n);
    let mut a = Vec::with_capacity(n);
    let mut b = Vec::with_capacity(n);
    for px in img.pixels() {
        let lab = linear_rec2020_to_oklab([
            to_f64(px[0]).clamp(0.0, 1.0),
            to_f64(px[1]).clamp(0.0, 1.0),
            to_f64(px[2]).clamp(0.0, 1.0),
        ]);
        l.push(lab[0].clamp(0.0, 1.0));
        a.push(lab[1]);
        b.push(lab[2]);
    }
    OklabPlanes { w, h, l, a, b }
}

/// Fast separable 3x3 box-smoothed luminance for noise-resistant structure/gradient scoring.
fn smooth_luma_3x3(l: &[f64], w: usize, h: usize) -> Vec<f64> {
    let mut tmp = vec![0.0_f64; w * h];
    let mut out = vec![0.0_f64; w * h];
    if w == 0 || h == 0 {
        return out;
    }
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            tmp[row + x] = (l[row + xm] + l[row + x] + l[row + xp]) / 3.0;
        }
    }
    for y in 0..h {
        let ym = y.saturating_sub(1) * w;
        let y0 = y * w;
        let yp = (y + 1).min(h - 1) * w;
        for x in 0..w {
            out[y0 + x] = (tmp[ym + x] + tmp[y0 + x] + tmp[yp + x]) / 3.0;
        }
    }
    out
}

/// Fit linear plane `c0 + c1*u + c2*v` over a 16x16 block and return detrended residuals.
fn detrend_block_16(plane: &[f64], w: usize, bx: usize, by: usize) -> [f64; 256] {
    // Centered coordinates u, v in {-7.5, -6.5, ..., +7.5}; sum(u^2) = 16 * 340 = 5440
    const SUM_U2: f64 = 5440.0;
    let mut mean = 0.0_f64;
    let mut su = 0.0_f64;
    let mut sv = 0.0_f64;
    for dy in 0..16 {
        let v = dy as f64 - 7.5;
        let row = (by + dy) * w + bx;
        for dx in 0..16 {
            let u = dx as f64 - 7.5;
            let val = plane[row + dx];
            mean += val;
            su += u * val;
            sv += v * val;
        }
    }
    let c0 = mean / 256.0;
    let c1 = su / SUM_U2;
    let c2 = sv / SUM_U2;

    let mut res = [0.0_f64; 256];
    for dy in 0..16 {
        let v = dy as f64 - 7.5;
        let row = (by + dy) * w + bx;
        for dx in 0..16 {
            let u = dx as f64 - 7.5;
            res[dy * 16 + dx] = plane[row + dx] - (c0 + c1 * u + c2 * v);
        }
    }
    res
}

/// Compute Hann-windowed 2D FFT radial power spectrum (17 bins: r = 0..=16) for a 32x32 patch.
fn patch_32_radial_psd(
    l: &[f64],
    w: usize,
    px: usize,
    py: usize,
    fft: &dyn rustfft::Fft<f64>,
    hann: &[f64; 32],
) -> [f64; 17] {
    let mut mean = 0.0_f64;
    for dy in 0..32 {
        let row = (py + dy) * w + px;
        for dx in 0..32 {
            mean += l[row + dx];
        }
    }
    mean /= 1024.0;

    let mut buf = [Complex::new(0.0_f64, 0.0_f64); 1024];
    for dy in 0..32 {
        let wy = hann[dy];
        let row = (py + dy) * w + px;
        for dx in 0..32 {
            buf[dy * 32 + dx] = Complex::new((l[row + dx] - mean) * wy * hann[dx], 0.0);
        }
    }
    // Row FFTs
    for dy in 0..32 {
        fft.process(&mut buf[dy * 32..(dy + 1) * 32]);
    }
    // Column FFTs
    let mut col = [Complex::new(0.0_f64, 0.0_f64); 32];
    for dx in 0..32 {
        for dy in 0..32 {
            col[dy] = buf[dy * 32 + dx];
        }
        fft.process(&mut col);
        for dy in 0..32 {
            buf[dy * 32 + dx] = col[dy];
        }
    }

    let mut radial_sum = [0.0_f64; 17];
    let mut radial_cnt = [0_u32; 17];
    for fy_i in 0..32_usize {
        let fy = if fy_i <= 16 {
            fy_i as f64
        } else {
            fy_i as f64 - 32.0
        };
        for fx_i in 0..32_usize {
            let fx = if fx_i <= 16 {
                fx_i as f64
            } else {
                fx_i as f64 - 32.0
            };
            let r = (fx * fx + fy * fy).sqrt().round() as usize;
            if r <= 16 {
                let c = buf[fy_i * 32 + fx_i];
                radial_sum[r] += c.re * c.re + c.im * c.im;
                radial_cnt[r] += 1;
            }
        }
    }
    let mut psd = [0.0_f64; 17];
    for r in 0..17 {
        if radial_cnt[r] > 0 {
            // Total annulus energy (do not divide by perimeter 2*pi*r, which would add an artificial 1/r decay to 1D edges)
            psd[r] = radial_sum[r] / 1024.0;
        }
    }
    psd
}

fn hann_window_32() -> [f64; 32] {
    let mut w = [0.0_f64; 32];
    for i in 0..32 {
        w[i] = 0.5 * (1.0 - (TAU * i as f64 / 31.0).cos());
    }
    w
}

/// Estimate grain statistics on flat 16x16 blocks AND empirical flat-patch 32x32 noise PSD.
fn estimate_grain_and_noise_psd(
    planes: &OklabPlanes,
    l_smooth: &[f64],
    is_monochrome: bool,
) -> (GrainSignature, [f64; 17]) {
    let w = planes.w;
    let h = planes.h;
    if w < 16 || h < 16 {
        return (
            GrainSignature {
                grain_rms_luma: 0.0,
                grain_chroma_ratio: 0.0,
                grain_clump_scale: 0.5,
                flat_block_count: 0,
            },
            [0.0; 17],
        );
    }

    // Score every 16x16 midtone block by 3x3-smoothed gradient energy (immune to high-freq grain!)
    struct BlockCand {
        bx: usize,
        by: usize,
        struct_energy: f64,
    }
    let mut cands = Vec::new();
    let nx = w / 16;
    let ny = h / 16;
    for by_i in 0..ny {
        let by = by_i * 16;
        for bx_i in 0..nx {
            let bx = bx_i * 16;
            let mut sum_l = 0.0_f64;
            let mut clipped = 0_usize;
            let mut grad_sum = 0.0_f64;
            for dy in 0..16 {
                let y = by + dy;
                let ym = y.saturating_sub(1);
                let yp = (y + 1).min(h - 1);
                for dx in 0..16 {
                    let x = bx + dx;
                    let lv = planes.l[y * w + x];
                    sum_l += lv;
                    if lv < 0.02 || lv > 0.98 {
                        clipped += 1;
                    }
                    let xm = x.saturating_sub(1);
                    let xp = (x + 1).min(w - 1);
                    let gx = l_smooth[y * w + xp] - l_smooth[y * w + xm];
                    let gy = l_smooth[yp * w + x] - l_smooth[ym * w + x];
                    grad_sum += gx * gx + gy * gy;
                }
            }
            let mean_l = sum_l / 256.0;
            // Exclude near-white clipped snow/clouds (>0.80) where film grain is compressed/absent
            if (0.14..=0.80).contains(&mean_l) && clipped <= 8 {
                cands.push(BlockCand {
                    bx,
                    by,
                    struct_energy: grad_sum / 256.0,
                });
            }
        }
    }

    if cands.is_empty() {
        return (
            GrainSignature {
                grain_rms_luma: 0.0,
                grain_chroma_ratio: 0.0,
                grain_clump_scale: 0.5,
                flat_block_count: 0,
            },
            [0.0; 17],
        );
    }

    cands.sort_by(|a, b| a.struct_energy.total_cmp(&b.struct_energy));
    let take_n = ((cands.len() as f64 * 0.18).ceil() as usize)
        .max(4)
        .min(64)
        .min(cands.len());
    let flat_blocks = &cands[..take_n];

    let mut rms_l_vals = Vec::with_capacity(take_n);
    let mut chroma_ratio_vals = Vec::with_capacity(take_n);
    let mut clump_vals = Vec::with_capacity(take_n);

    for blk in flat_blocks {
        let rl = detrend_block_16(&planes.l, w, blk.bx, blk.by);
        let rms_l = mad_std(&rl);
        rms_l_vals.push(rms_l);

        if !is_monochrome {
            let ra = detrend_block_16(&planes.a, w, blk.bx, blk.by);
            let rb = detrend_block_16(&planes.b, w, blk.bx, blk.by);
            let rms_ab = mad_std(&ra).hypot(mad_std(&rb));
            chroma_ratio_vals.push((rms_ab / rms_l.max(1e-4)).clamp(0.0, 2.5));
        }

        // Spatial clumpiness: ratio of 2x2-downsampled std to native-scale std
        let var_1x = rl.iter().map(|v| v * v).sum::<f64>() / 256.0;
        let mut var_2x = 0.0_f64;
        for dy in 0..8 {
            for dx in 0..8 {
                let avg = 0.25
                    * (rl[(dy * 2) * 16 + dx * 2]
                        + rl[(dy * 2) * 16 + dx * 2 + 1]
                        + rl[(dy * 2 + 1) * 16 + dx * 2]
                        + rl[(dy * 2 + 1) * 16 + dx * 2 + 1]);
                var_2x += avg * avg;
            }
        }
        var_2x /= 64.0;
        if var_1x > 1e-10 {
            clump_vals.push((var_2x / var_1x).sqrt().clamp(0.0, 1.0));
        }
    }

    let grain_rms_luma = median_in_place(&mut rms_l_vals) as f32;
    let grain_chroma_ratio = if is_monochrome || chroma_ratio_vals.is_empty() {
        0.0
    } else {
        median_in_place(&mut chroma_ratio_vals) as f32
    };
    let grain_clump_scale = if clump_vals.is_empty() {
        0.5
    } else {
        median_in_place(&mut clump_vals) as f32
    };

    // Empirical 32x32 flat-patch radial noise PSD for noise-compensated MTF
    let mut noise_psd = [0.0_f64; 17];
    if w >= 32 && h >= 32 {
        let mut planner = FftPlanner::<f64>::new();
        let fft = planner.plan_fft_forward(32);
        let hann = hann_window_32();

        let mut cands32: Vec<(usize, usize, f64)> = Vec::new();
        let step = 16;
        let mut py = 0;
        while py + 32 <= h {
            let mut px = 0;
            while px + 32 <= w {
                let mut sum_l = 0.0_f64;
                let mut grad_sum = 0.0_f64;
                for dy in 1..31 {
                    let y = py + dy;
                    for dx in 1..31 {
                        let x = px + dx;
                        sum_l += planes.l[y * w + x];
                        let gx = l_smooth[y * w + (x + 1)] - l_smooth[y * w + (x - 1)];
                        let gy = l_smooth[(y + 1) * w + x] - l_smooth[(y - 1) * w + x];
                        grad_sum += gx * gx + gy * gy;
                    }
                }
                let mean_l = sum_l / (30.0 * 30.0);
                if (0.10..=0.90).contains(&mean_l) {
                    cands32.push((px, py, grad_sum / 900.0));
                }
                px += step;
            }
            py += step;
        }
        cands32.sort_by(|a, b| a.2.total_cmp(&b.2));
        let take32 = ((cands32.len() as f64 * 0.15).ceil() as usize)
            .max(2)
            .min(16)
            .min(cands32.len());
        if take32 > 0 {
            for &(px, py, _) in &cands32[..take32] {
                let p = patch_32_radial_psd(&planes.l, w, px, py, fft.as_ref(), &hann);
                for r in 0..17 {
                    noise_psd[r] += p[r];
                }
            }
            for v in &mut noise_psd {
                *v /= take32 as f64;
            }
        }
    }

    (
        GrainSignature {
            grain_rms_luma,
            grain_chroma_ratio,
            grain_clump_scale,
            flat_block_count: take_n,
        },
        noise_psd,
    )
}

#[inline]
fn sample_bilinear(plane: &[f64], w: usize, h: usize, x: f64, y: f64) -> f64 {
    let xc = x.clamp(0.0, (w - 1) as f64);
    let yc = y.clamp(0.0, (h - 1) as f64);
    let x0 = xc.floor() as usize;
    let y0 = yc.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = xc - x0 as f64;
    let fy = yc - y0 as f64;
    let v00 = plane[y0 * w + x0];
    let v10 = plane[y0 * w + x1];
    let v01 = plane[y1 * w + x0];
    let v11 = plane[y1 * w + x1];
    (v00 * (1.0 - fx) + v10 * fx) * (1.0 - fy) + (v01 * (1.0 - fx) + v11 * fx) * fy
}

fn estimate_sharpness(
    planes: &OklabPlanes,
    l_smooth: &[f64],
    noise_psd: &[f64; 17],
    bloom_strength: f32,
) -> SharpnessSignature {
    let w = planes.w;
    let h = planes.h;
    let long_edge = w.max(h).max(1) as f64;
    if w < 20 || h < 20 {
        return SharpnessSignature {
            median_edge_width_norm: 0.003,
            hf_mf_ratio: 0.15,
            sharpness_score: 0.55,
            bloom_strength,
        };
    }

    // Double-smoothed luminance strictly for noise-robust edge localization & normal direction
    let l_dir = smooth_luma_3x3(l_smooth, w, h);

    // 1. Edge Spread Function (ESF) 10% -> 90% rise width perpendicular to strong edges
    let mut edges: Vec<(usize, usize, f64, f64, f64)> = Vec::new();
    let step_xy = if long_edge > 600.0 { 3 } else { 2 };
    let mut y = 8;
    while y + 8 < h {
        let mut x = 8;
        while x + 8 < w {
            let lv = planes.l[y * w + x];
            if (0.05..=0.95).contains(&lv) {
                // Scharr gradient on smoothed luminance
                let gx = (3.0 * l_dir[(y - 1) * w + (x + 1)]
                    + 10.0 * l_dir[y * w + (x + 1)]
                    + 3.0 * l_dir[(y + 1) * w + (x + 1)]
                    - 3.0 * l_dir[(y - 1) * w + (x - 1)]
                    - 10.0 * l_dir[y * w + (x - 1)]
                    - 3.0 * l_dir[(y + 1) * w + (x - 1)])
                    / 32.0;
                let gy = (3.0 * l_dir[(y + 1) * w + (x - 1)]
                    + 10.0 * l_dir[(y + 1) * w + x]
                    + 3.0 * l_dir[(y + 1) * w + (x + 1)]
                    - 3.0 * l_dir[(y - 1) * w + (x - 1)]
                    - 10.0 * l_dir[(y - 1) * w + x]
                    - 3.0 * l_dir[(y - 1) * w + (x + 1)])
                    / 32.0;
                let mag = gx.hypot(gy);
                if mag > 0.045 {
                    edges.push((x, y, mag, gx / mag, gy / mag));
                }
            }
            x += step_xy;
        }
        y += step_xy;
    }

    let mut rise_widths_px = Vec::new();
    if !edges.is_empty() {
        edges.sort_by(|a, b| b.2.total_cmp(&a.2));
        // Keep top 25 % strongest edges (up to 400 well-spaced candidates)
        let cap = ((edges.len() as f64 * 0.25).ceil() as usize)
            .max(32)
            .min(400)
            .min(edges.len());

        for &(ex, ey, _, nx, ny) in &edges[..cap] {
            let tx = -ny;
            let ty = nx;
            // Sample 25 points at 0.5-px steps (-6..+6 px) with 7-tap averaging strictly along the
            // edge tangent so film grain noise cancels without blurring across the edge normal!
            let mut raw_prof = [0.0_f64; 25];
            for k in 0..25 {
                let d = (k as f64 - 12.0) * 0.5;
                let cx = ex as f64 + nx * d;
                let cy = ey as f64 + ny * d;
                let mut acc = 0.0_f64;
                for t in -3..=3 {
                    let tf = t as f64;
                    acc += sample_bilinear(&planes.l, w, h, cx + tx * tf, cy + ty * tf);
                }
                raw_prof[k] = acc / 7.0;
            }
            // 3-tap median filter kills impulse grain spikes while preserving razor-sharp step edges!
            let mut prof = raw_prof;
            for k in 1..24 {
                let mut tri = [raw_prof[k - 1], raw_prof[k], raw_prof[k + 1]];
                tri.sort_by(|a, b| a.total_cmp(b));
                prof[k] = tri[1];
            }
            // Robust median asymptotes on negative and positive plateaus (immune to grain outliers)
            let mut left_tail = [prof[0], prof[1], prof[2], prof[3], prof[4], prof[5]];
            let mut right_tail = [prof[19], prof[20], prof[21], prof[22], prof[23], prof[24]];
            let lo = median_in_place(&mut left_tail);
            let hi = median_in_place(&mut right_tail);
            let span = hi - lo;
            if span < 0.14 {
                continue;
            }
            let t10 = lo + 0.10 * span;
            let t50 = lo + 0.50 * span;
            let t90 = lo + 0.90 * span;

            // Anchor at the 50% midpoint crossing closest to index 12, then walk outward to 10% and 90%
            let mut mid_idx = 12_usize;
            let mut best_dist = usize::MAX;
            for i in 4..20 {
                if prof[i] <= t50 && prof[i + 1] >= t50 {
                    let dist = i.abs_diff(12);
                    if dist < best_dist {
                        best_dist = dist;
                        mid_idx = i;
                    }
                }
            }
            let mut pos10 = None;
            for i in (0..=mid_idx).rev() {
                if prof[i] <= t10 && prof[i + 1] > t10 {
                    let frac = (t10 - prof[i]) / (prof[i + 1] - prof[i]).max(1e-9);
                    pos10 = Some(i as f64 + frac);
                    break;
                }
            }
            let mut pos90 = None;
            for i in mid_idx..24 {
                if prof[i] < t90 && prof[i + 1] >= t90 {
                    let frac = (t90 - prof[i]) / (prof[i + 1] - prof[i]).max(1e-9);
                    pos90 = Some(i as f64 + frac);
                    break;
                }
            }
            if let (Some(p10), Some(p90)) = (pos10, pos90) {
                let width_px = (p90 - p10) * 0.5;
                if (0.4..=12.0).contains(&width_px) {
                    rise_widths_px.push(width_px);
                }
            }
        }
    }

    let median_rise_px = if rise_widths_px.is_empty() {
        3.2
    } else {
        median_in_place(&mut rise_widths_px)
    };
    let median_edge_width_norm = (median_rise_px / long_edge) as f32;

    // 2. Noise-compensated 2D FFT MTF ratio on top-25% highest-structure 32x32 patches
    let mut hf_mf_ratio = 0.15_f64;
    if w >= 32 && h >= 32 {
        let mut planner = FftPlanner::<f64>::new();
        let fft = planner.plan_fft_forward(32);
        let hann = hann_window_32();

        let mut patches: Vec<(usize, usize, f64)> = Vec::new();
        let step = if long_edge > 640.0 { 32 } else { 16 };
        let mut py = 0;
        while py + 32 <= h {
            let mut px = 0;
            while px + 32 <= w {
                let mut grad_sum = 0.0_f64;
                for dy in 1..31 {
                    let y = py + dy;
                    for dx in 1..31 {
                        let x = px + dx;
                        let gx = l_dir[y * w + (x + 1)] - l_dir[y * w + (x - 1)];
                        let gy = l_dir[(y + 1) * w + x] - l_dir[(y - 1) * w + x];
                        grad_sum += gx * gx + gy * gy;
                    }
                }
                patches.push((px, py, grad_sum));
                px += step;
            }
            py += step;
        }
        patches.sort_by(|a, b| b.2.total_cmp(&a.2));
        let take_p = ((patches.len() as f64 * 0.25).ceil() as usize)
            .max(2)
            .min(32)
            .min(patches.len());
        if take_p > 0 && patches[0].2 > 1e-4 {
            let mut tex_psd = [0.0_f64; 17];
            for &(px, py, _) in &patches[..take_p] {
                let p = patch_32_radial_psd(&planes.l, w, px, py, fft.as_ref(), &hann);
                for r in 0..17 {
                    tex_psd[r] += p[r];
                }
            }
            for v in &mut tex_psd {
                *v /= take_p as f64;
            }

            // Also guard against heteroscedastic shadow grain by estimating each textured patch's
            // own Nyquist corner floor (r=15..=16) scaled by annulus area when grain is present.
            let nyquist_floor_per_bin = 0.5 * (tex_psd[15] / 94.0 + tex_psd[16] / 100.0);
            let mut mf_energy = 0.0_f64;
            let mut hf_energy = 0.0_f64;
            for r in 2..=5 {
                let floor = noise_psd[r] * 1.15;
                mf_energy += (tex_psd[r] - floor).max(0.0);
            }
            for r in 7..=13 {
                let annulus_bins = (TAU * r as f64).max(1.0);
                let floor = (noise_psd[r] * 1.4).max(nyquist_floor_per_bin * annulus_bins * 0.9);
                hf_energy += (tex_psd[r] - floor).max(0.0);
            }
            if mf_energy > 1e-9 {
                hf_mf_ratio = (hf_energy / mf_energy).clamp(0.0, 2.0);
            }
        }
    }

    // Combine frame-normalized ESF rise width and noise-compensated FFT MTF into unified [0, 1] sharpness score.
    // Scaling excess blur above the discrete 1.1-px pixel-sampling floor to the 1200 px reference frame ensures
    // 500..1080 px vintage web scans score consistently soft with 1200+ px scans while crisp 1-px edges stay sharp.
    let frame_scale = (1200.0 / long_edge.max(1.0)).clamp(1.0, 2.5);
    let norm_excess_rise = (median_rise_px - 1.1).max(0.0) * frame_scale;
    let s_esf = 1.0 / (1.0 + (norm_excess_rise / 3.0).powf(1.35));
    let s_mtf = (hf_mf_ratio / 0.20).clamp(0.0, 1.0).powf(0.60);
    let sharpness_score = (0.65 * s_esf + 0.35 * s_mtf).clamp(0.0, 1.0) as f32;

    SharpnessSignature {
        median_edge_width_norm,
        hf_mf_ratio: hf_mf_ratio as f32,
        sharpness_score,
        bloom_strength,
    }
}

/// Measure both red-orange highlight halation fringes and neutral highlight diffusion bloom
/// on the `<= 512 px` display-referred color buffer.
fn estimate_halation_and_bloom(img_linear_rec2020: &ImageBuf) -> (HalationSignature, f32) {
    let small = if img_linear_rec2020.width.max(img_linear_rec2020.height) > 512 {
        std::borrow::Cow::Owned(resize_max_dim(img_linear_rec2020, 512))
    } else {
        std::borrow::Cow::Borrowed(img_linear_rec2020)
    };
    let w = small.width as usize;
    let h = small.height as usize;
    if w < 16 || h < 16 {
        return (
            HalationSignature {
                red_orange_excess: 0.0,
                halation_detected: false,
                halation_strength: 0.0,
            },
            0.0,
        );
    }

    let n = w * h;
    let mut srgb_r = Vec::with_capacity(n);
    let mut srgb_g = Vec::with_capacity(n);
    let mut srgb_b = Vec::with_capacity(n);
    let mut luma = Vec::with_capacity(n);
    let mut dist = vec![u8::MAX; n];
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();

    let mut bright_cnt = 0_usize;
    for y in 0..h {
        for x in 0..w {
            let px = small.get(x as u32, y as u32);
            let lin2020 = [
                to_f64(px[0]).clamp(0.0, 1.0),
                to_f64(px[1]).clamp(0.0, 1.0),
                to_f64(px[2]).clamp(0.0, 1.0),
            ];
            let lin_srgb = convert_rgb_linear(lin2020, &REC2020_TO_XYZ_F64, &XYZ_TO_SRGB_F64);
            let r = srgb_encode_f64(lin_srgb[0].clamp(0.0, 1.0));
            let g = srgb_encode_f64(lin_srgb[1].clamp(0.0, 1.0));
            let b = srgb_encode_f64(lin_srgb[2].clamp(0.0, 1.0));
            let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let idx = y * w + x;
            srgb_r.push(r);
            srgb_g.push(g);
            srgb_b.push(b);
            luma.push(l);
            if l > 0.92 {
                dist[idx] = 0;
                bright_cnt += 1;
                queue.push_back((x, y));
            }
        }
    }

    // Bounded BFS distance up to 16 px from bright highlights
    const MAX_DIST: u8 = 16;
    while let Some((x, y)) = queue.pop_front() {
        let d = dist[y * w + x];
        if d >= MAX_DIST {
            continue;
        }
        let nd = d + 1;
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < w && ny < h {
                let nidx = ny * w + nx;
                if dist[nidx] > nd {
                    dist[nidx] = nd;
                    queue.push_back((nx, ny));
                }
            }
        }
    }

    let mut inner_red_sum = 0.0_f64;
    let mut inner_cnt = 0_usize;
    let mut outer_red_sum = 0.0_f64;
    let mut outer_cnt = 0_usize;
    let mut far_red_sum = 0.0_f64;
    let mut far_cnt = 0_usize;

    let mut bloom_near_l_sum = 0.0_f64;
    let mut bloom_near_cnt = 0_usize;
    let mut bloom_far_l_sum = 0.0_f64;
    let mut bloom_far_cnt = 0_usize;

    for idx in 0..n {
        let l = luma[idx];
        let d = dist[idx];
        let red_excess = srgb_r[idx] - 0.5 * (srgb_g[idx] + srgb_b[idx]);
        if l < 0.58 {
            if (1..=4).contains(&d) {
                inner_red_sum += red_excess;
                inner_cnt += 1;
            } else if (8..=14).contains(&d) {
                outer_red_sum += red_excess;
                outer_cnt += 1;
            } else if d == u8::MAX {
                far_red_sum += red_excess;
                far_cnt += 1;
            }
        }
        if l < 0.65 {
            if (3..=10).contains(&d) {
                bloom_near_l_sum += l;
                bloom_near_cnt += 1;
            } else if d == u8::MAX {
                bloom_far_l_sum += l;
                bloom_far_cnt += 1;
            }
        }
    }

    // Real halation occurs around localized bright sources (<28% of frame, NOT bright snowscapes!)
    // AND shows a genuine radial outward decay gradient (inner ring d=1..4 strictly redder than
    // outer ring d=8..14 — rejecting uniform warm/brown twigs silhouetted against winter sky).
    let bright_frac = bright_cnt as f64 / (n.max(1) as f64);
    let inner_mean = if inner_cnt >= 12 {
        inner_red_sum / inner_cnt as f64
    } else {
        0.0
    };
    let outer_mean = if outer_cnt >= 12 {
        outer_red_sum / outer_cnt as f64
    } else {
        inner_mean
    };
    let far_mean = if far_cnt >= 32 {
        far_red_sum / far_cnt as f64
    } else {
        outer_mean
    };
    let radial_decay = (inner_mean - outer_mean).max(0.0);
    let far_excess = (inner_mean - far_mean).max(0.0);
    let excess = if bright_frac < 0.28 && inner_cnt >= 12 && radial_decay > 0.020 {
        far_excess.min(radial_decay * 2.2)
    } else {
        0.0
    };
    let halation_detected = bright_frac < 0.28
        && inner_cnt >= 12
        && outer_cnt >= 12
        && radial_decay > 0.022
        && far_excess > 0.040;
    let halation_strength = if halation_detected {
        ((excess - 0.025) / 0.16).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    // Conservative neutral diffusion bloom detection (ignore red-dominated halation fringe)
    let bloom_strength = if bloom_near_cnt >= 24 && bloom_far_cnt >= 64 {
        let l_lift = (bloom_near_l_sum / bloom_near_cnt as f64
            - bloom_far_l_sum / bloom_far_cnt as f64
            - excess * 0.5)
            .max(0.0);
        ((l_lift - 0.08) / 0.22).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    (
        HalationSignature {
            red_orange_excess: excess as f32,
            halation_detected,
            halation_strength,
        },
        bloom_strength,
    )
}

/// Fast sharpness-only measurement for comparing a loaded digital target photo's sharpness
/// against the analog reference photo (`softness_delta`).
pub fn measure_sharpness_score(img_linear_rec2020: &ImageBuf) -> f32 {
    let working = if img_linear_rec2020.width.max(img_linear_rec2020.height) > 1400 {
        std::borrow::Cow::Owned(resize_max_dim(img_linear_rec2020, 1200))
    } else {
        std::borrow::Cow::Borrowed(img_linear_rec2020)
    };
    let planes = to_oklab_planes(&working);
    let l_smooth = smooth_luma_3x3(&planes.l, planes.w, planes.h);
    let (_grain, noise_psd) = estimate_grain_and_noise_psd(&planes, &l_smooth, true);
    estimate_sharpness(&planes, &l_smooth, &noise_psd, 0.0).sharpness_score
}

/// Perform full blind single-image analog analysis on `ref_linear_rec2020`.
pub fn analyze_reference_image(
    ref_linear_rec2020: &ImageBuf,
    ref_name: &str,
) -> ReferenceSignature {
    let color = analyze_color_signature(ref_linear_rec2020);
    let (halation, bloom_strength) = estimate_halation_and_bloom(ref_linear_rec2020);

    // Preserve native pixels when <= 1400 px so grain & edge profiles are not blurred by resizing;
    // downscale huge scans to 1200 px long edge for fast, consistent analysis.
    let working = if ref_linear_rec2020.width.max(ref_linear_rec2020.height) > 1400 {
        std::borrow::Cow::Owned(resize_max_dim(ref_linear_rec2020, 1200))
    } else {
        std::borrow::Cow::Borrowed(ref_linear_rec2020)
    };
    let planes = to_oklab_planes(&working);
    let l_smooth = smooth_luma_3x3(&planes.l, planes.w, planes.h);
    let (grain, noise_psd) =
        estimate_grain_and_noise_psd(&planes, &l_smooth, color.is_monochrome);
    let sharpness = estimate_sharpness(&planes, &l_smooth, &noise_psd, bloom_strength);

    ReferenceSignature {
        reference_name: ref_name.to_string(),
        source_width: ref_linear_rec2020.width,
        source_height: ref_linear_rec2020.height,
        color,
        sharpness,
        grain,
        halation,
    }
}

#[cfg(test)]
mod tests {
    use spektrafilm_math::gaussian;
    use spektrafilm_math::precision::from_f64;

    use super::*;

    fn make_checker_edges(w: u32, h: u32) -> ImageBuf {
        let mut img = ImageBuf::new(w, h);
        for y in 0..h {
            for x in 0..w {
                // Combine sharp step-edge blocks with large flat midtone strips so both
                // ESF/MTF edge analysis and flat-patch grain floor have clean regions.
                let v = if y < h / 3 {
                    // Clean flat midtone sky band
                    0.22
                } else {
                    let bx = (x / 24) % 2;
                    let by = (y / 24) % 2;
                    if (bx ^ by) == 0 { 0.06 } else { 0.58 }
                };
                img.set(x, y, [from_f64(v), from_f64(v), from_f64(v)]);
            }
        }
        img
    }

    fn blur_img(img: &ImageBuf, sigma: f32) -> ImageBuf {
        let mut out = ImageBuf::new(img.width, img.height);
        for c in 0..3 {
            let ch = img.extract_channel(c);
            let blurred = gaussian::gaussian_blur_channel(&ch, img.width, img.height, sigma);
            for (i, &v) in blurred.iter().enumerate() {
                out.data[i * 3 + c] = v;
            }
        }
        out
    }

    fn splitmix_noise(mut seed: u64) -> f64 {
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        seed = (seed ^ (seed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        seed = (seed ^ (seed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let u1 = (((seed ^ (seed >> 31)) >> 11) as f64 / ((1_u64 << 53) as f64))
            .clamp(1e-9, 1.0 - 1e-9);
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        seed = (seed ^ (seed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        seed = (seed ^ (seed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let u2 = ((seed ^ (seed >> 31)) >> 11) as f64 / ((1_u64 << 53) as f64);
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }

    fn add_grain(img: &ImageBuf, sigma: f64, chroma: bool) -> ImageBuf {
        let mut out = img.clone();
        for y in 0..img.height {
            for x in 0..img.width {
                let px = img.get(x, y);
                let idx = (y as u64) * 4099 + (x as u64) * 131 + 17;
                let (nr, ng, nb) = if chroma {
                    (
                        splitmix_noise(idx) * sigma,
                        splitmix_noise(idx ^ 0x55AA_55AA) * sigma,
                        splitmix_noise(idx ^ 0xAA55_AA55) * sigma,
                    )
                } else {
                    let n = splitmix_noise(idx) * sigma;
                    (n, n, n)
                };
                out.set(
                    x,
                    y,
                    [
                        from_f64((px[0] as f64 + nr).clamp(0.0, 1.0)),
                        from_f64((px[1] as f64 + ng).clamp(0.0, 1.0)),
                        from_f64((px[2] as f64 + nb).clamp(0.0, 1.0)),
                    ],
                );
            }
        }
        out
    }

    #[test]
    fn test_sharp_vs_blurred_edge_spread_and_mtf() {
        let sharp_img = make_checker_edges(256, 256);
        let blurred_img = blur_img(&sharp_img, 2.5);

        let sharp = analyze_reference_image(&sharp_img, "sharp.png");
        let blurred = analyze_reference_image(&blurred_img, "blurred.png");

        assert!(
            blurred.sharpness.median_edge_width_norm > sharp.sharpness.median_edge_width_norm * 1.4,
            "expected blurred edge width > 1.4x sharp: blurred={}, sharp={}",
            blurred.sharpness.median_edge_width_norm,
            sharp.sharpness.median_edge_width_norm
        );
        assert!(
            blurred.sharpness.sharpness_score < sharp.sharpness.sharpness_score - 0.15,
            "expected blurred sharpness_score < sharp - 0.15: blurred={}, sharp={}",
            blurred.sharpness.sharpness_score,
            sharp.sharpness.sharpness_score
        );
    }

    #[test]
    fn test_grainy_blurred_reference_still_scores_softer_than_clean_sharp() {
        let sharp_img = make_checker_edges(256, 256);
        let blurred_img = blur_img(&sharp_img, 2.5);
        let grainy_blurred_img = add_grain(&blurred_img, 0.045, false);

        let sharp = analyze_reference_image(&sharp_img, "clean_sharp.png");
        let gb = analyze_reference_image(&grainy_blurred_img, "grainy_blurred.png");

        assert!(
            gb.grain.grain_rms_luma > 0.025,
            "expected measurable grain RMS > 0.025, got {}",
            gb.grain.grain_rms_luma
        );
        assert!(
            gb.sharpness.sharpness_score < sharp.sharpness.sharpness_score - 0.10,
            "grain fooled sharpness estimator! grainy_blurred={}, clean_sharp={}",
            gb.sharpness.sharpness_score,
            sharp.sharpness.sharpness_score
        );
    }

    #[test]
    fn test_web_res_600px_soft_scan_matches_1200px_relative_softness() {
        let sharp_600 = make_checker_edges(600, 600);
        let soft_600 = blur_img(&sharp_600, 1.3); // 0.217% of frame width
        let sharp_1200 = make_checker_edges(1200, 1200);
        let soft_1200 = blur_img(&sharp_1200, 2.6); // identical 0.217% of frame width

        let s_sharp_600 = analyze_reference_image(&sharp_600, "sharp_600.jpg");
        let s_soft_600 = analyze_reference_image(&soft_600, "soft_600.jpg");
        let s_soft_1200 = analyze_reference_image(&soft_1200, "soft_1200.jpg");

        assert!(
            s_soft_600.sharpness.sharpness_score < s_sharp_600.sharpness.sharpness_score - 0.15,
            "600px soft web scan should score markedly softer than crisp 600px: soft={}, sharp={}",
            s_soft_600.sharpness.sharpness_score,
            s_sharp_600.sharpness.sharpness_score
        );
        let gap = (s_soft_600.sharpness.sharpness_score - s_soft_1200.sharpness.sharpness_score).abs();
        assert!(
            gap < 0.10,
            "600px and 1200px scans with identical relative blur diverged too far: soft_600={}, soft_1200={} (gap={gap})",
            s_soft_600.sharpness.sharpness_score,
            s_soft_1200.sharpness.sharpness_score
        );
    }

    #[test]
    fn test_grain_chroma_vs_monochrome_and_clump_scale() {
        let mut flat = ImageBuf::new(192, 192);
        for y in 0..192 {
            for x in 0..192 {
                flat.set(x, y, [from_f64(0.22), from_f64(0.22), from_f64(0.22)]);
            }
        }
        let mono_grain = add_grain(&flat, 0.04, false);
        let color_grain = add_grain(&flat, 0.04, true);
        let coarse_grain = blur_img(&mono_grain, 1.2);

        let s_mono = analyze_reference_image(&mono_grain, "mono.png");
        let s_color = analyze_reference_image(&color_grain, "color.png");
        let s_coarse = analyze_reference_image(&coarse_grain, "coarse.png");

        assert!(
            s_color.grain.grain_chroma_ratio > s_mono.grain.grain_chroma_ratio * 1.5,
            "expected color grain chroma ratio > 1.5x mono: color={}, mono={}",
            s_color.grain.grain_chroma_ratio,
            s_mono.grain.grain_chroma_ratio
        );
        assert!(
            s_coarse.grain.grain_clump_scale > s_mono.grain.grain_clump_scale,
            "expected coarse grain clump scale > fine grain: coarse={}, fine={}",
            s_coarse.grain.grain_clump_scale,
            s_mono.grain.grain_clump_scale
        );
    }

    #[test]
    fn test_monochrome_sepia_and_color_detection() {
        let mut bw = ImageBuf::new(64, 64);
        let mut sepia = ImageBuf::new(64, 64);
        let mut color = ImageBuf::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let t = (x + y) as f64 / 126.0;
                let g = (0.04 + 0.85 * t).powf(2.0);
                bw.set(x, y, [from_f64(g), from_f64(g), from_f64(g)]);
                sepia.set(x, y, [from_f64(g * 1.08), from_f64(g * 0.98), from_f64(g * 0.82)]);
                let u = x as f64 / 63.0;
                let v = y as f64 / 63.0;
                color.set(
                    x,
                    y,
                    [
                        from_f64((0.05 + 0.85 * u).powf(1.8)),
                        from_f64((0.05 + 0.85 * v).powf(1.8)),
                        from_f64((0.05 + 0.85 * (1.0 - u)).powf(1.8)),
                    ],
                );
            }
        }
        assert!(analyze_reference_image(&bw, "bw.png").color.is_monochrome);
        assert!(
            analyze_reference_image(&sepia, "sepia.png")
                .color
                .is_monochrome,
            "sepia-toned B&W print should classify as monochrome"
        );
        assert!(
            !analyze_reference_image(&color, "color.png")
                .color
                .is_monochrome
        );
    }

    #[test]
    fn test_halation_red_orange_fringe_detection() {
        let mut clean = ImageBuf::new(160, 160);
        let mut halated = ImageBuf::new(160, 160);
        for y in 0..160_i32 {
            for x in 0..160_i32 {
                let in_box = (60..100).contains(&x) && (60..100).contains(&y);
                let base = if in_box { 0.98 } else { 0.03 };
                clean.set(
                    x as u32,
                    y as u32,
                    [from_f64(base), from_f64(base), from_f64(base)],
                );

                if in_box {
                    halated.set(
                        x as u32,
                        y as u32,
                        [from_f64(0.98), from_f64(0.98), from_f64(0.98)],
                    );
                } else {
                    let dx = (60 - x).max(0).max(x - 99) as f64;
                    let dy = (60 - y).max(0).max(y - 99) as f64;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let halo = (-dist / 5.0).exp();
                    let r = (0.03 + 0.34 * halo).min(1.0);
                    let g = (0.03 + 0.08 * halo).min(1.0);
                    let b = 0.03;
                    halated.set(x as u32, y as u32, [from_f64(r), from_f64(g), from_f64(b)]);
                }
            }
        }

        let s_clean = analyze_reference_image(&clean, "clean.png");
        let s_halo = analyze_reference_image(&halated, "halated.png");
        assert!(
            !s_clean.halation.halation_detected,
            "clean neutral highlight should not trigger halation: {:?}",
            s_clean.halation
        );
        assert!(
            s_halo.halation.halation_detected && s_halo.halation.halation_strength > 0.25,
            "expected red-orange halation detection: {:?}",
            s_halo.halation
        );
    }

    #[test]
    fn test_daylight_twigs_against_bright_sky_do_not_trigger_false_halation() {
        // Reproduces a bright daylight winter snow/sky photo with warm brown tree branches next to sky
        // and dark neutral shadows far from bright sky (e.g. car underbody). Must NOT trigger halation!
        let mut winter = ImageBuf::new(256, 256);
        for y in 0..256_u32 {
            for x in 0..256_u32 {
                if y < 110 {
                    // Bright daylight blue-white sky with warm brown vertical/diagonal twigs
                    let is_twig = ((x as i32 * 3 + y as i32) % 23).abs() < 3
                        || ((x as i32 * 5 - y as i32 * 2) % 31).abs() < 2;
                    if is_twig {
                        winter.set(x, y, [from_f64(0.16), from_f64(0.08), from_f64(0.04)]);
                    } else {
                        winter.set(x, y, [from_f64(0.76), from_f64(0.84), from_f64(0.95)]);
                    }
                } else if y < 175 && (70..190).contains(&x) {
                    // Dark neutral car underbody / shadow far from sky
                    winter.set(x, y, [from_f64(0.02), from_f64(0.02), from_f64(0.022)]);
                } else {
                    // Bright cool-white daylight snow (~55% of image)
                    winter.set(x, y, [from_f64(0.82), from_f64(0.85), from_f64(0.92)]);
                }
            }
        }
        let sig = analyze_reference_image(&winter, "winter_snow_twigs.jpg");
        assert!(
            !sig.halation.halation_detected,
            "daylight brown twigs against snow/sky falsely triggered halation: {:?}",
            sig.halation
        );
    }

    #[test]
    fn test_analyze_degenerate_inputs_never_panic_and_stay_finite() {
        for (name, w, h, val) in [
            ("one_px", 1, 1, 0.2),
            ("black", 8, 8, 0.0),
            ("white", 16, 16, 1.0),
            ("gray", 32, 32, 0.25),
        ] {
            let mut img = ImageBuf::new(w, h);
            for y in 0..h {
                for x in 0..w {
                    img.set(x, y, [from_f64(val), from_f64(val), from_f64(val)]);
                }
            }
            let sig = analyze_reference_image(&img, name);
            assert!(sig.color.luma_quantiles.iter().all(|v| v.is_finite()));
            assert!(sig.color.shadow_tint.iter().all(|v| v.is_finite()));
            assert!(sig.color.midtone_tint.iter().all(|v| v.is_finite()));
            assert!(sig.color.highlight_tint.iter().all(|v| v.is_finite()));
            assert!(sig.color.chroma_zones.iter().all(|v| v.is_finite()));
            assert!(sig.sharpness.median_edge_width_norm.is_finite());
            assert!(sig.sharpness.hf_mf_ratio.is_finite());
            assert!(sig.sharpness.sharpness_score.is_finite());
            assert!(sig.sharpness.bloom_strength.is_finite());
            assert!(sig.grain.grain_rms_luma.is_finite());
            assert!(sig.grain.grain_chroma_ratio.is_finite());
            assert!(sig.grain.grain_clump_scale.is_finite());
            assert!(sig.halation.red_orange_excess.is_finite());
            assert!(sig.halation.halation_strength.is_finite());
        }
    }
}
