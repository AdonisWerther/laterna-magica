//! Realistic optical Chromatic Aberration in linear `ITU-R BT.2020` space:
//! - Pass A: Energy-conserving 7-tap spectral lateral radial dispersion (no stepped 3-channel RGB ghosts).
//! - Pass B: Localized longitudinal (axial) CA purple/magenta & green/cyan fringing on high-contrast
//!   specular edges (coupled to bokeh defocus when Vintage Bokeh is active).

use std::sync::LazyLock;

use rayon::prelude::*;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

use crate::engine::FullFrameCoord;
use crate::recipe::{ChromaticAberrationParams, VintageBokehParams};
use crate::vintage_bokeh::{DepthMapBuf, evaluate_coc};

const SPECTRAL_TAPS: usize = 7;

struct SpectralTap {
    t: f32,
    weight: [f64; 3],
}

static SPECTRAL_KERNEL: LazyLock<[SpectralTap; SPECTRAL_TAPS]> = LazyLock::new(|| {
    let ts: [f32; SPECTRAL_TAPS] = [-1.0, -0.6667, -0.3333, 0.0, 0.3333, 0.6667, 1.0];
    let mut raw = [[0.0_f64; 3]; SPECTRAL_TAPS];
    let mut sums = [0.0_f64; 3];

    for (i, &t) in ts.iter().enumerate() {
        let tf = t as f64;
        // Smooth overlapping RGB spectral response curves across dispersion ray [-1..+1]
        let wr = (-((tf - 0.72) / 0.48).powi(2)).exp();
        let wg = (-(tf / 0.46).powi(2)).exp();
        let wb = (-((tf + 0.72) / 0.48).powi(2)).exp();
        raw[i] = [wr, wg, wb];
        sums[0] += wr;
        sums[1] += wg;
        sums[2] += wb;
    }

    std::array::from_fn(|i| SpectralTap {
        t: ts[i],
        weight: [
            raw[i][0] / sums[0],
            raw[i][1] / sums[1],
            raw[i][2] / sums[2],
        ],
    })
});

/// Maximum spatial padding (pixels) needed around tile boundaries so tiled CA matches full-frame.
pub fn max_ca_padding_px(params: &ChromaticAberrationParams, full_long: f32) -> u32 {
    if !params.active {
        return 0;
    }
    let long = full_long.max(1.0);
    let lat = params.lateral_strength.clamp(0.0, 1.0);
    let max_ch = params.red_cyan.abs().max(params.blue_yellow.abs()).clamp(0.0, 1.0);
    let max_r_pow = 1.5_f32.powf(params.radial_power.clamp(1.0, 3.0));
    let lat_px = lat * 0.0065 * long * max_ch * max_r_pow;

    let ax = params.axial_strength.clamp(0.0, 1.0);
    let ax_px = if ax > 1e-4 {
        let sigma = ((0.0014 + 0.0024 * ax) * long).clamp(0.7, 10.0);
        sigma * 3.0
    } else {
        0.0
    };

    (lat_px + ax_px).ceil() as u32
}

/// Export the exact 7 spectral dispersion taps `[t, weight_r, weight_g, weight_b]` for GPU parity.
pub(crate) fn spectral_kernel_taps() -> [[f32; 4]; SPECTRAL_TAPS] {
    std::array::from_fn(|i| {
        let tap = &SPECTRAL_KERNEL[i];
        [
            tap.t,
            tap.weight[0] as f32,
            tap.weight[1] as f32,
            tap.weight[2] as f32,
        ]
    })
}

/// Apply multi-wavelength lateral CA and localized longitudinal (axial) CA in linear `ITU-R BT.2020`.
pub fn apply_chromatic_aberration(
    img: &ImageBuf,
    params: &ChromaticAberrationParams,
    bokeh: &VintageBokehParams,
    depth_map: Option<&DepthMapBuf>,
    coord: FullFrameCoord,
) -> ImageBuf {
    if !params.active || img.width == 0 || img.height == 0 {
        return img.clone();
    }
    let lat_strength = params.lateral_strength.clamp(0.0, 1.0);
    let ax_strength = params.axial_strength.clamp(0.0, 1.0);
    if lat_strength <= 1e-5 && ax_strength <= 1e-5 {
        return img.clone();
    }

    let after_lateral = if lat_strength > 1e-5 && (img.width > 1 || img.height > 1) {
        apply_spectral_lateral_ca(img, params, coord)
    } else {
        img.clone()
    };

    if ax_strength > 1e-5 && (img.width > 1 || img.height > 1) {
        apply_axial_loca_fringing(&after_lateral, params, bokeh, depth_map, coord)
    } else {
        after_lateral
    }
}

fn apply_spectral_lateral_ca(
    img: &ImageBuf,
    params: &ChromaticAberrationParams,
    coord: FullFrameCoord,
) -> ImageBuf {
    let w = img.width;
    let h = img.height;
    let full_w = coord.full_width.max(w) as f32;
    let full_h = coord.full_height.max(h) as f32;
    let full_long = full_w.max(full_h);
    let cx = params.center_x.clamp(0.3, 0.7) * full_w;
    let cy = params.center_y.clamp(0.3, 0.7) * full_h;
    let half_diag = (0.5 * full_w).hypot(0.5 * full_h).max(1.0);

    let lat = params.lateral_strength.clamp(0.0, 1.0);
    let red_cyan = params.red_cyan.clamp(-1.0, 1.0);
    let blue_yellow = params.blue_yellow.clamp(-1.0, 1.0);
    let rad_pow = params.radial_power.clamp(1.0, 3.0);
    let max_disp = lat * 0.0065 * full_long;

    let max_x = (w - 1) as f32;
    let max_y = (h - 1) as f32;
    let kernel = &*SPECTRAL_KERNEL;

    let mut out = ImageBuf::new(w, h);
    out.par_rows_mut().enumerate().for_each(|(y, row)| {
        let gy = (y as u32 + coord.origin_y) as f32 + 0.5;
        let dy = gy - cy;

        for x in 0..w {
            let gx = (x as u32 + coord.origin_x) as f32 + 0.5;
            let dx = gx - cx;
            let dist = dx.hypot(dy);
            let r_norm = (dist / half_diag).clamp(0.0, 1.5);
            let disp_px = max_disp * r_norm.powf(rad_pow);

            let off = (x as usize) * 3;
            if disp_px < 0.04 || dist < 1e-4 {
                let src = img.get(x, y as u32);
                row[off] = from_f64(sanitize_linear(to_f64(src[0])));
                row[off + 1] = from_f64(sanitize_linear(to_f64(src[1])));
                row[off + 2] = from_f64(sanitize_linear(to_f64(src[2])));
                continue;
            }

            let dir_x = dx / dist;
            let dir_y = dy / dist;
            let mut acc = [0.0_f64; 3];

            for tap in kernel.iter() {
                let shift_factor = if tap.t >= 0.0 {
                    tap.t * red_cyan
                } else {
                    (-tap.t) * blue_yellow
                };
                let sx = (x as f32 + dir_x * disp_px * shift_factor).clamp(0.0, max_x);
                let sy = (y as f32 + dir_y * disp_px * shift_factor).clamp(0.0, max_y);
                let px = sample_bilinear_f64(img, sx, sy);
                acc[0] += px[0] * tap.weight[0];
                acc[1] += px[1] * tap.weight[1];
                acc[2] += px[2] * tap.weight[2];
            }

            row[off] = from_f64(acc[0].max(0.0));
            row[off + 1] = from_f64(acc[1].max(0.0));
            row[off + 2] = from_f64(acc[2].max(0.0));
        }
    });

    out
}

fn apply_axial_loca_fringing(
    img: &ImageBuf,
    params: &ChromaticAberrationParams,
    bokeh: &VintageBokehParams,
    depth_map: Option<&DepthMapBuf>,
    coord: FullFrameCoord,
) -> ImageBuf {
    let w = img.width as usize;
    let h = img.height as usize;
    let full_w = coord.full_width.max(img.width) as f32;
    let full_h = coord.full_height.max(img.height) as f32;
    let full_long = full_w.max(full_h);
    let aspect = full_w / full_h.max(1.0);
    let inv_full_w = 1.0 / full_w;
    let inv_full_h = 1.0 / full_h;
    let half_diag = (0.5 * aspect).hypot(0.5).max(1e-4);

    let ax = params.axial_strength.clamp(0.0, 1.0) as f64;
    let thresh = params.axial_threshold.clamp(0.15, 0.95);
    let balance = params.axial_purple_green.clamp(-1.0, 1.0) as f64;
    let purple_w = ((1.0 - balance) * 0.5).clamp(0.0, 1.0);
    let green_w = ((1.0 + balance) * 0.5).clamp(0.0, 1.0);

    // 1. Extract bright specular highlight excess map
    let mut hl = vec![0.0_f32; w * h];
    hl.par_iter_mut()
        .enumerate()
        .for_each(|(idx, dst)| {
            let off = idx * 3;
            let luma = (0.2627 * sanitize_linear(to_f64(img.data[off]))
                + 0.6780 * sanitize_linear(to_f64(img.data[off + 1]))
                + 0.0593 * sanitize_linear(to_f64(img.data[off + 2]))) as f32;
            *dst = (luma - thresh).max(0.0).min(4.0);
        });

    // 2. Separable Gaussian blur of highlight excess
    let sigma = ((0.0014 + 0.0024 * ax as f32) * full_long).clamp(0.7, 10.0);
    let hl_blur = separable_blur_1ch(&hl, w, h, sigma);

    // 3. Inject localized purple/green axial chromatic dispersion strictly at bright-to-dark borders
    let mut out = img.clone();
    out.par_rows_mut().enumerate().for_each(|(y, row)| {
        let gy = (y as u32 + coord.origin_y) as f32 + 0.5;
        let ny = gy * inv_full_h;

        for x in 0..w {
            let idx = y * w + x;
            let bleed = (hl_blur[idx] - hl[idx]).max(0.0) as f64;
            let inner = (hl[idx] - hl_blur[idx]).max(0.0) as f64;
            if bleed < 1e-5 && inner < 1e-5 {
                continue;
            }

            let gx = (x as u32 + coord.origin_x) as f32 + 0.5;
            let nx = gx * inv_full_w;
            let spatial_mod = if bokeh.active {
                0.35 + 0.65 * evaluate_coc(nx, ny, aspect, bokeh, depth_map) as f64
            } else {
                let r_opt = (((nx - 0.5) * aspect).hypot(ny - 0.5) / half_diag).clamp(0.0, 1.0);
                0.45 + 0.55 * (r_opt as f64)
            };

            let off = x * 3;
            let mut r = sanitize_linear(to_f64(row[off]));
            let mut g = sanitize_linear(to_f64(row[off + 1]));
            let mut b = sanitize_linear(to_f64(row[off + 2]));

            let p_amt = bleed * ax * purple_w * spatial_mod * 0.65;
            let g_amt = (bleed * 0.55 + inner * 0.45) * ax * green_w * spatial_mod * 0.50;

            // Purple/magenta axial fringe: elevated R + strong B, slight G dip on dark side of specular edge
            r += 0.58 * p_amt - 0.10 * g_amt;
            g += -0.14 * p_amt + 0.62 * g_amt;
            b += 0.96 * p_amt + 0.16 * g_amt;

            row[off] = from_f64(r.max(0.0));
            row[off + 1] = from_f64(g.max(0.0));
            row[off + 2] = from_f64(b.max(0.0));
        }
    });

    out
}

#[inline]
fn sanitize_linear(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1e6)
    } else {
        0.0
    }
}

#[inline]
fn sample_bilinear_f64(img: &ImageBuf, sx: f32, sy: f32) -> [f64; 3] {
    let x0 = sx.floor() as u32;
    let y0 = sy.floor() as u32;
    let x1 = (x0 + 1).min(img.width - 1);
    let y1 = (y0 + 1).min(img.height - 1);
    let fx = (sx - x0 as f32) as f64;
    let fy = (sy - y0 as f32) as f64;

    let p00 = img.get(x0, y0);
    let p10 = img.get(x1, y0);
    let p01 = img.get(x0, y1);
    let p11 = img.get(x1, y1);
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    [
        sanitize_linear(to_f64(p00[0])) * w00
            + sanitize_linear(to_f64(p10[0])) * w10
            + sanitize_linear(to_f64(p01[0])) * w01
            + sanitize_linear(to_f64(p11[0])) * w11,
        sanitize_linear(to_f64(p00[1])) * w00
            + sanitize_linear(to_f64(p10[1])) * w10
            + sanitize_linear(to_f64(p01[1])) * w01
            + sanitize_linear(to_f64(p11[1])) * w11,
        sanitize_linear(to_f64(p00[2])) * w00
            + sanitize_linear(to_f64(p10[2])) * w10
            + sanitize_linear(to_f64(p01[2])) * w01
            + sanitize_linear(to_f64(p11[2])) * w11,
    ]
}

fn separable_blur_1ch(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let radius = (sigma * 3.0).ceil().clamp(1.0, 32.0) as isize;
    let mut k = Vec::with_capacity((radius * 2 + 1) as usize);
    let inv_2s2 = 1.0 / (2.0 * sigma * sigma).max(1e-6);
    let mut ksum = 0.0_f32;
    for i in -radius..=radius {
        let v = (-(i * i) as f32 * inv_2s2).exp();
        k.push(v);
        ksum += v;
    }
    for v in &mut k {
        *v /= ksum;
    }

    // Horizontal pass
    let mut tmp = vec![0.0_f32; w * h];
    let w_max = (w - 1) as isize;
    tmp.par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, dst_row)| {
            let src_row = &src[y * w..(y + 1) * w];
            for (x, dst) in dst_row.iter_mut().enumerate() {
                let mut acc = 0.0_f32;
                let xi = x as isize;
                for (ki, &kw) in k.iter().enumerate() {
                    let sx = (xi + ki as isize - radius).clamp(0, w_max) as usize;
                    acc += src_row[sx] * kw;
                }
                *dst = acc;
            }
        });

    // Vertical pass
    let mut out = vec![0.0_f32; w * h];
    let h_max = (h - 1) as isize;
    out.par_chunks_exact_mut(w)
        .enumerate()
        .for_each(|(y, dst_row)| {
            let yi = y as isize;
            for (x, dst) in dst_row.iter_mut().enumerate() {
                let mut acc = 0.0_f32;
                for (ki, &kw) in k.iter().enumerate() {
                    let sy = (yi + ki as isize - radius).clamp(0, h_max) as usize;
                    acc += tmp[sy * w + x] * kw;
                }
                *dst = acc;
            }
        });

    out
}
