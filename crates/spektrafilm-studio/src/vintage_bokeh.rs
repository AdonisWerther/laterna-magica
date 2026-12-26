//! Mipmap-filtered physical Swirly & Vintage Bokeh engine with pluggable `DepthField`.
//!
//! Models optical lens imperfections in linear `ITU-R BT.2020` light:
//! - Mechanical two-circle pupil intersection (cat's-eye optical vignetting -> Helios 44-2 / Petzval swirl)
//! - Tangential astigmatism & Petzval field curvature
//! - Over-corrected spherical aberration (Trioplan soap-bubble rings) & under-corrected creamy falloff
//! - Vintage 2x Anamorphic vertical oval aperture squeeze
//! - Pluggable `DepthSource`: Variant A (`RadialZone` + `ExternalMap`), extensible via `DepthEstimator`
//!   trait for a future Variant B ONNX depth-estimation backend without changing the bokeh PSF or schema.

use std::path::Path;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

use crate::engine::FullFrameCoord;
use crate::recipe::{BokehStyle, DepthSource, VintageBokehParams};

/// Single-channel normalized grayscale depth map in `[0.0, 1.0]` (`0.0` = near, `1.0` = far by default).
#[derive(Debug, Clone)]
pub struct DepthMapBuf {
    pub width: u32,
    pub height: u32,
    pub data: Vec<f32>,
}

impl DepthMapBuf {
    pub fn new(width: u32, height: u32, data: Vec<f32>) -> Result<Self> {
        if width == 0 || height == 0 {
            bail!("depth map dimensions must be non-zero ({width}x{height})");
        }
        let expected = (width as usize).saturating_mul(height as usize);
        if data.len() != expected {
            bail!(
                "depth map buffer length {} does not match {width}x{height} ({expected})",
                data.len()
            );
        }
        Ok(Self {
            width,
            height,
            data,
        })
    }

    /// Load a grayscale or RGB image file (PNG/JPG/TIFF) into a normalized `[0.0, 1.0]` depth buffer.
    pub fn from_image_file(path: &Path) -> Result<Self> {
        let dyn_img = image::open(path)
            .with_context(|| format!("failed to load depth map '{}'", path.display()))?;
        let rgb = dyn_img.to_rgb32f();
        let w = rgb.width();
        let h = rgb.height();
        let mut data = Vec::with_capacity((w as usize) * (h as usize));
        for px in rgb.pixels() {
            let y = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
            data.push(if y.is_finite() { y.clamp(0.0, 1.0) } else { 0.0 });
        }
        Self::new(w, h, data)
    }

    /// Bilinear sample at global normalized coordinates `(u, v) in [0.0, 1.0]²`.
    #[inline]
    pub fn sample_bilinear(&self, u: f32, v: f32) -> f32 {
        let max_x = (self.width - 1) as f32;
        let max_y = (self.height - 1) as f32;
        let sx = (u.clamp(0.0, 1.0) * self.width as f32 - 0.5).clamp(0.0, max_x);
        let sy = (v.clamp(0.0, 1.0) * self.height as f32 - 0.5).clamp(0.0, max_y);
        let x0 = sx.floor() as u32;
        let y0 = sy.floor() as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = sx - x0 as f32;
        let fy = sy - y0 as f32;

        let w = self.width as usize;
        let sanitize = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let d00 = sanitize(self.data[y0 as usize * w + x0 as usize]);
        let d10 = sanitize(self.data[y0 as usize * w + x1 as usize]);
        let d01 = sanitize(self.data[y1 as usize * w + x0 as usize]);
        let d11 = sanitize(self.data[y1 as usize * w + x1 as usize]);
        let top = d00 * (1.0 - fx) + d10 * fx;
        let bot = d01 * (1.0 - fx) + d11 * fx;
        let out = top * (1.0 - fy) + bot * fy;
        if out.is_finite() { out.clamp(0.0, 1.0) } else { 0.0 }
    }
}

/// Extensible depth-estimation trait for future Variant B (e.g., ONNX Depth-Anything) integration.
pub trait DepthEstimator: Send + Sync {
    fn estimate_depth(&self, linear_rec2020: &ImageBuf) -> Result<DepthMapBuf>;
}

/// Maximum spatial blur radius in pixels required by `params` for a given full-frame long edge.
pub fn max_bokeh_radius_px(params: &VintageBokehParams, full_long: f32) -> u32 {
    if !params.active || params.blur_strength <= 1e-5 {
        return 0;
    }
    let squeeze = params.anamorphic_squeeze.clamp(1.0, 2.2);
    let swirl_pad = 1.0 + 0.36 * params.swirl_amount.clamp(0.0, 1.0);
    let r = params.blur_strength.clamp(0.0, 0.04) * full_long.max(1.0) * squeeze * swirl_pad;
    r.ceil() as u32
}

/// Evaluate normalized Circle-of-Confusion (`0.0` = sharp, `1.0` = max defocus) at global normalized
/// coordinates `(nx, ny) in [0, 1]²`. Shared with `chromatic_aberration.rs` for LoCA defocus modulation.
#[inline]
pub fn evaluate_coc(
    nx: f32,
    ny: f32,
    aspect: f32,
    params: &VintageBokehParams,
    depth_map: Option<&DepthMapBuf>,
) -> f32 {
    let focus_r = params.focus_radius.clamp(0.0, 0.85);
    let falloff = params.falloff.clamp(0.05, 0.90);

    match params.depth_source {
        DepthSource::ExternalMap => {
            if let Some(dm) = depth_map {
                let raw_z = dm.sample_bilinear(nx, ny);
                let z = if params.invert_depth { 1.0 - raw_z } else { raw_z };
                let dist = (z - params.focus_depth.clamp(0.0, 1.0)).abs();
                let band = focus_r * 0.45;
                let trans = falloff * 0.55;
                return smoothstep(band, band + trans.max(0.02), dist);
            }
            // Fall through gracefully to RadialZone if no depth map is loaded
            evaluate_radial_coc(nx, ny, aspect, params)
        }
        DepthSource::RadialZone | DepthSource::AutoAi => {
            // AutoAi gracefully falls back to RadialZone until an ONNX DepthEstimator is plugged in
            evaluate_radial_coc(nx, ny, aspect, params)
        }
    }
}

#[inline]
fn evaluate_radial_coc(nx: f32, ny: f32, aspect: f32, params: &VintageBokehParams) -> f32 {
    let fx = params.focus_x.clamp(0.0, 1.0);
    let fy = params.focus_y.clamp(0.0, 1.0);
    let dx = (nx - fx) * aspect;
    let dy = ny - fy;

    let angle = params.zone_angle_deg.clamp(-90.0, 90.0).to_radians();
    let (sa, ca) = angle.sin_cos();
    let rx = dx * ca + dy * sa;
    let ry = -dx * sa + dy * ca;

    let za_sqrt = params.zone_aspect.clamp(0.3, 3.0).sqrt();
    let ex = rx / za_sqrt;
    let ey = ry * za_sqrt;
    // Normalize relative to half-diagonal so focus_radius=0.5 covers half the frame nicely
    let norm = (0.5 * aspect).hypot(0.5).max(1e-4);
    let d = ex.hypot(ey) / norm;

    let focus_r = params.focus_radius.clamp(0.0, 0.85);
    let falloff = params.falloff.clamp(0.05, 0.90);
    let coc = smoothstep(focus_r, focus_r + falloff, d);
    if params.style == BokehStyle::Petzval {
        // Petzval field curvature ramps out of focus more abruptly outside the sweet spot
        coc.powf(0.82)
    } else {
        coc
    }
}

/// Precomputed constants for branch-free, cache-free in-register CoC evaluation inside the Vogel loop.
#[derive(Clone, Copy)]
struct FastCocEval<'a> {
    use_depth: bool,
    depth_map: Option<&'a DepthMapBuf>,
    invert_depth: bool,
    focus_depth: f32,
    depth_band: f32,
    depth_inv_trans: f32,
    fx: f32,
    fy: f32,
    aspect: f32,
    sa: f32,
    ca: f32,
    inv_za_sqrt: f32,
    za_sqrt: f32,
    inv_norm: f32,
    focus_r: f32,
    inv_falloff: f32,
    is_petzval: bool,
}

impl<'a> FastCocEval<'a> {
    fn new(aspect: f32, params: &VintageBokehParams, depth_map: Option<&'a DepthMapBuf>) -> Self {
        let focus_r = params.focus_radius.clamp(0.0, 0.85);
        let falloff = params.falloff.clamp(0.05, 0.90);
        let angle = params.zone_angle_deg.clamp(-90.0, 90.0).to_radians();
        let (sa, ca) = angle.sin_cos();
        let za_sqrt = params.zone_aspect.clamp(0.3, 3.0).sqrt();
        let norm = (0.5 * aspect).hypot(0.5).max(1e-4);
        Self {
            use_depth: params.depth_source == DepthSource::ExternalMap && depth_map.is_some(),
            depth_map,
            invert_depth: params.invert_depth,
            focus_depth: params.focus_depth.clamp(0.0, 1.0),
            depth_band: focus_r * 0.45,
            depth_inv_trans: 1.0 / (falloff * 0.55).max(0.02),
            fx: params.focus_x.clamp(0.0, 1.0),
            fy: params.focus_y.clamp(0.0, 1.0),
            aspect,
            sa,
            ca,
            inv_za_sqrt: za_sqrt.recip(),
            za_sqrt,
            inv_norm: norm.recip(),
            focus_r,
            inv_falloff: falloff.recip(),
            is_petzval: params.style == BokehStyle::Petzval,
        }
    }

    #[inline(always)]
    fn eval(&self, nx: f32, ny: f32) -> f32 {
        if self.use_depth {
            if let Some(dm) = self.depth_map {
                let raw_z = dm.sample_bilinear(nx, ny);
                let z = if self.invert_depth { 1.0 - raw_z } else { raw_z };
                let dist = (z - self.focus_depth).abs();
                let t = ((dist - self.depth_band) * self.depth_inv_trans).clamp(0.0, 1.0);
                return t * t * (3.0 - 2.0 * t);
            }
        }
        let dx = (nx - self.fx) * self.aspect;
        let dy = ny - self.fy;
        let rx = dx * self.ca + dy * self.sa;
        let ry = -dx * self.sa + dy * self.ca;
        let ex = rx * self.inv_za_sqrt;
        let ey = ry * self.za_sqrt;
        let d = (ex * ex + ey * ey).sqrt() * self.inv_norm;
        let t = ((d - self.focus_r) * self.inv_falloff).clamp(0.0, 1.0);
        let coc = t * t * (3.0 - 2.0 * t);
        if self.is_petzval {
            coc.powf(0.82)
        } else {
            coc
        }
    }
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Precomputed unit-disk Vogel spiral tap `(ux, uy, rho)`.
#[derive(Clone, Copy)]
struct DiskTap {
    ux: f32,
    uy: f32,
    rho: f32,
}

fn build_vogel_disk(n: usize) -> Vec<DiskTap> {
    // Golden angle in radians (~2.3999632)
    const GOLDEN_ANGLE: f32 = 2.399_963_2;
    let nf = n as f32;
    (0..n)
        .map(|i| {
            let rho = ((i as f32 + 0.5) / nf).sqrt();
            let theta = i as f32 * GOLDEN_ANGLE;
            let (s, c) = theta.sin_cos();
            DiskTap {
                ux: rho * c,
                uy: rho * s,
                rho,
            }
        })
        .collect()
}

static VOGEL_32: LazyLock<Vec<DiskTap>> = LazyLock::new(|| build_vogel_disk(32));
static VOGEL_48: LazyLock<Vec<DiskTap>> = LazyLock::new(|| build_vogel_disk(48));
static VOGEL_72: LazyLock<Vec<DiskTap>> = LazyLock::new(|| build_vogel_disk(72));
static VOGEL_96: LazyLock<Vec<DiskTap>> = LazyLock::new(|| build_vogel_disk(96));

/// Linear-BT.2020 mipmap pyramid for energy-conserving anti-aliased large-radius bokeh gathering.
struct MipLevel {
    w: u32,
    h: u32,
    rgb: Vec<[f32; 3]>,
}

struct MipPyramid {
    levels: Vec<MipLevel>,
}

#[inline]
fn sanitize_linear_f64(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1e6)
    } else {
        0.0
    }
}

impl MipPyramid {
    fn build(img: &ImageBuf) -> Self {
        let w0 = img.width.max(1);
        let h0 = img.height.max(1);
        let mut rgb0 = Vec::with_capacity((w0 as usize) * (h0 as usize));
        for px in img.pixels() {
            rgb0.push([
                sanitize_linear_f64(to_f64(px[0])) as f32,
                sanitize_linear_f64(to_f64(px[1])) as f32,
                sanitize_linear_f64(to_f64(px[2])) as f32,
            ]);
        }
        let mut levels = vec![MipLevel {
            w: w0,
            h: h0,
            rgb: rgb0,
        }];

        // Build up to 6 downsampled levels (covers radii > 320 px smoothly)
        while levels.len() < 7 {
            let prev = levels.last().unwrap();
            if prev.w <= 2 && prev.h <= 2 {
                break;
            }
            let nw = prev.w.div_ceil(2);
            let nh = prev.h.div_ceil(2);
            let mut next_rgb = vec![[0.0f32; 3]; (nw as usize) * (nh as usize)];
            let pw = prev.w as usize;
            let ph = prev.h as usize;

            next_rgb
                .par_chunks_exact_mut(nw as usize)
                .enumerate()
                .for_each(|(y, row)| {
                    let y0 = (y * 2).min(ph - 1);
                    let y1 = (y0 + 1).min(ph - 1);
                    for (x, dst) in row.iter_mut().enumerate() {
                        let x0 = (x * 2).min(pw - 1);
                        let x1 = (x0 + 1).min(pw - 1);
                        let p00 = prev.rgb[y0 * pw + x0];
                        let p10 = prev.rgb[y0 * pw + x1];
                        let p01 = prev.rgb[y1 * pw + x0];
                        let p11 = prev.rgb[y1 * pw + x1];
                        *dst = [
                            0.25 * (p00[0] + p10[0] + p01[0] + p11[0]),
                            0.25 * (p00[1] + p10[1] + p01[1] + p11[1]),
                            0.25 * (p00[2] + p10[2] + p01[2] + p11[2]),
                        ];
                    }
                });
            levels.push(MipLevel {
                w: nw,
                h: nh,
                rgb: next_rgb,
            });
        }

        Self { levels }
    }

    #[inline]
    fn sample_level_bilinear(&self, lvl_idx: usize, x0_px: f32, y0_px: f32) -> [f32; 3] {
        let lvl = &self.levels[lvl_idx];
        let scale = 1.0 / ((1u32 << lvl_idx) as f32);
        let sx = ((x0_px + 0.5) * scale - 0.5).clamp(0.0, (lvl.w - 1) as f32);
        let sy = ((y0_px + 0.5) * scale - 0.5).clamp(0.0, (lvl.h - 1) as f32);
        let x0 = sx.floor() as u32;
        let y0 = sy.floor() as u32;
        let x1 = (x0 + 1).min(lvl.w - 1);
        let y1 = (y0 + 1).min(lvl.h - 1);
        let fx = sx - x0 as f32;
        let fy = sy - y0 as f32;

        let w = lvl.w as usize;
        let p00 = lvl.rgb[y0 as usize * w + x0 as usize];
        let p10 = lvl.rgb[y0 as usize * w + x1 as usize];
        let p01 = lvl.rgb[y1 as usize * w + x0 as usize];
        let p11 = lvl.rgb[y1 as usize * w + x1 as usize];
        let w00 = (1.0 - fx) * (1.0 - fy);
        let w10 = fx * (1.0 - fy);
        let w01 = (1.0 - fx) * fy;
        let w11 = fx * fy;
        [
            p00[0] * w00 + p10[0] * w10 + p01[0] * w01 + p11[0] * w11,
            p00[1] * w00 + p10[1] * w10 + p01[1] * w01 + p11[1] * w11,
            p00[2] * w00 + p10[2] * w10 + p01[2] * w01 + p11[2] * w11,
        ]
    }

    #[inline]
    fn sample_trilinear(&self, x0_px: f32, y0_px: f32, lod: f32) -> [f32; 3] {
        let max_lod = (self.levels.len() - 1) as f32;
        let clamped = lod.clamp(0.0, max_lod);
        let l0 = clamped.floor() as usize;
        let frac = clamped - l0 as f32;
        let c0 = self.sample_level_bilinear(l0, x0_px, y0_px);
        if frac < 1e-3 || l0 + 1 >= self.levels.len() {
            return c0;
        }
        let c1 = self.sample_level_bilinear(l0 + 1, x0_px, y0_px);
        [
            c0[0] * (1.0 - frac) + c1[0] * frac,
            c0[1] * (1.0 - frac) + c1[1] * frac,
            c0[2] * (1.0 - frac) + c1[2] * frac,
        ]
    }
}

/// Apply physically motivated Vintage / Swirly Bokeh in linear `ITU-R BT.2020` space.
pub fn apply_vintage_bokeh(
    img: &ImageBuf,
    params: &VintageBokehParams,
    depth_map: Option<&DepthMapBuf>,
    coord: FullFrameCoord,
) -> ImageBuf {
    apply_vintage_bokeh_cancellable(img, params, depth_map, coord, None)
        .unwrap_or_else(|| img.clone())
}

/// Cancellable Vintage / Swirly Bokeh renderer returning `None` if `cancel` is triggered mid-pass.
/// Precomputes the per-pixel Circle-of-Confusion map once to eliminate 72–96× redundant CoC math per pixel.
pub fn apply_vintage_bokeh_cancellable(
    img: &ImageBuf,
    params: &VintageBokehParams,
    depth_map: Option<&DepthMapBuf>,
    coord: FullFrameCoord,
    cancel: Option<&AtomicBool>,
) -> Option<ImageBuf> {
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return None;
    }
    if !params.active || img.width == 0 || img.height == 0 {
        return Some(img.clone());
    }
    let blur_strength = params.blur_strength.clamp(0.0, 0.04);
    let opt_vig = params.optical_vignette.clamp(0.0, 0.6);
    if blur_strength <= 1e-5 && opt_vig <= 1e-5 {
        return Some(img.clone());
    }

    let w = img.width;
    let h = img.height;
    let full_w = coord.full_width.max(w) as f32;
    let full_h = coord.full_height.max(h) as f32;
    let full_long = full_w.max(full_h);
    let aspect = full_w / full_h.max(1.0);
    let half_diag = (0.5 * aspect).hypot(0.5).max(1e-4);

    let swirl = params.swirl_amount.clamp(0.0, 1.0);
    let ring = params.ring_strength.clamp(-0.5, 1.0);
    let hl_boost = params.highlight_boost.clamp(0.0, 2.0);
    let squeeze = params.anamorphic_squeeze.clamp(1.0, 2.2);
    let inv_sqrt_squeeze = squeeze.sqrt().recip();

    // Build mip pyramid only if blur is non-trivial
    let mip = if blur_strength > 1e-5 && (w > 1 || h > 1) {
        Some(MipPyramid::build(img))
    } else {
        None
    };
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return None;
    }

    let inv_full_w = 1.0 / full_w;
    let inv_full_h = 1.0 / full_h;
    let coc_eval = FastCocEval::new(aspect, params, depth_map);

    let mut out = ImageBuf::new(w, h);
    let max_x_f = (w - 1) as f32;
    let max_y_f = (h - 1) as f32;

    out.par_rows_mut().enumerate().for_each(|(y, row)| {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return;
        }
        let gy = (y as u32 + coord.origin_y) as f32;
        let ny = (gy + 0.5) * inv_full_h;

        for x in 0..w {
            let gx = (x as u32 + coord.origin_x) as f32;
            let nx = (gx + 0.5) * inv_full_w;

            // Optical axis vector from frame center (0.5, 0.5)
            let rx = (nx - 0.5) * aspect;
            let ry = ny - 0.5;
            let r_len = (rx * rx + ry * ry).sqrt();
            let r_opt = (r_len / half_diag).clamp(0.0, 1.0);
            let vig_gain = if opt_vig > 1e-5 {
                (1.0 - opt_vig * r_opt.powf(2.2)).clamp(0.25, 1.0) as f64
            } else {
                1.0
            };

            let coc = coc_eval.eval(nx, ny);
            let r_px = coc * blur_strength * full_long;

            if r_px < 0.35 || mip.is_none() {
                let src = img.get(x, y as u32);
                let off = (x as usize) * 3;
                row[off] = from_f64(sanitize_linear_f64(to_f64(src[0])) * vig_gain);
                row[off + 1] = from_f64(sanitize_linear_f64(to_f64(src[1])) * vig_gain);
                row[off + 2] = from_f64(sanitize_linear_f64(to_f64(src[2])) * vig_gain);
                continue;
            }

            let pyramid = mip.as_ref().unwrap();
            let (rhat_x, rhat_y) = if r_len > 1e-5 {
                (rx / r_len, ry / r_len)
            } else {
                (1.0, 0.0)
            };
            let (that_x, that_y) = (-rhat_y, rhat_x);

            let taps: &[DiskTap] = if r_px <= 6.0 {
                &VOGEL_32
            } else if r_px <= 18.0 {
                &VOGEL_48
            } else if r_px <= 42.0 {
                &VOGEL_72
            } else {
                &VOGEL_96
            };

            let n_taps = taps.len() as f32;
            let s_tap = r_px * (std::f32::consts::PI / n_taps).sqrt();
            let lod_bias = if ring > 0.35 { 0.75 } else { 0.25 };
            let lod = (s_tap.max(0.5).log2() - lod_bias).max(0.0);

            // Physical two-circle optical vignetting separation along radial axis
            let pupil_sep = swirl * r_opt * 1.22;
            let half_sep = 0.5 * pupil_sep;
            // Tangential astigmatism elongation + radial compression (Helios / Petzval swirl character)
            let rad_scale = 1.0 - 0.30 * swirl * r_opt;
            let tan_scale = 1.0 + 0.36 * swirl * r_opt;
            let inv_coc = 1.0 / coc.max(1e-4);

            let mut sum = [0.0_f64; 3];
            let mut w_total = 0.0_f64;

            for tap in taps {
                // Symmetric two-circle pupil intersection:
                // (ux + half_sep)^2 + uy^2 <= 1 AND (ux - half_sep)^2 + uy^2 <= 1
                // Keeps bokeh centered while carving the exact tangential cat's-eye almond!
                let d_clip = (tap.ux.abs() + half_sep).hypot(tap.uy);
                if d_clip > 1.06 {
                    continue;
                }
                let cat_eye_w = if d_clip <= 0.96 {
                    1.0
                } else {
                    1.0 - smoothstep(0.96, 1.06, d_clip)
                };
                if cat_eye_w <= 1e-4 {
                    continue;
                }

                // Spherical aberration PSF radial weight
                let psf_w = if ring > 0.0 {
                    // Trioplan soap-bubble outer rim peaking around rho = 0.90
                    let rim = (-((tap.rho - 0.90) / 0.13).powi(2)).exp();
                    (1.0 - ring) + ring * (0.03 + 2.2 * rim)
                } else if ring < 0.0 {
                    // Creamy center-heavy spherical aberration (Fast 50mm f/1.1)
                    (-2.2 * (-ring) * tap.rho * tap.rho).exp()
                } else {
                    1.0
                };

                // Map aperture coordinates (radial ux, tangential uy) -> pixel offset
                let local_r = tap.ux * rad_scale;
                let local_t = tap.uy * tan_scale;
                let mut ox = (local_r * rhat_x + local_t * that_x) * r_px;
                let mut oy = (local_r * rhat_y + local_t * that_y) * r_px;

                if squeeze > 1.01 {
                    ox *= inv_sqrt_squeeze;
                    oy *= squeeze;
                }

                let sx = (x as f32 + ox).clamp(0.0, max_x_f);
                let sy = (y as f32 + oy).clamp(0.0, max_y_f);

                // In-focus bleed protection via hoisted in-register CoC evaluator
                let snx = (sx + coord.origin_x as f32 + 0.5) * inv_full_w;
                let sny = (sy + coord.origin_y as f32 + 0.5) * inv_full_h;
                let coc_n = coc_eval.eval(snx, sny);
                let bleed_w = if coc_n < coc {
                    0.08 + 0.92 * (coc_n * inv_coc)
                } else {
                    1.0
                };

                let sample = pyramid.sample_trilinear(sx, sy, lod);
                let luma = (0.2627 * sample[0] + 0.6780 * sample[1] + 0.0593 * sample[2]).clamp(0.0, 1e3);
                let excess = (luma - 0.30).max(0.0);
                let specular_w = (1.0 + hl_boost * excess * excess * 3.5).min(1e5);

                let w_tap = (cat_eye_w * psf_w * bleed_w * specular_w) as f64;
                if w_tap.is_finite() {
                    sum[0] += sample[0] as f64 * w_tap;
                    sum[1] += sample[1] as f64 * w_tap;
                    sum[2] += sample[2] as f64 * w_tap;
                    w_total += w_tap;
                }
            }

            let off = (x as usize) * 3;
            if w_total > 1e-9 && w_total.is_finite() {
                let inv_w = vig_gain / w_total;
                row[off] = from_f64(sanitize_linear_f64(sum[0] * inv_w));
                row[off + 1] = from_f64(sanitize_linear_f64(sum[1] * inv_w));
                row[off + 2] = from_f64(sanitize_linear_f64(sum[2] * inv_w));
            } else {
                let src = img.get(x, y as u32);
                row[off] = from_f64(sanitize_linear_f64(to_f64(src[0])) * vig_gain);
                row[off + 1] = from_f64(sanitize_linear_f64(to_f64(src[1])) * vig_gain);
                row[off + 2] = from_f64(sanitize_linear_f64(to_f64(src[2])) * vig_gain);
            }
        }
    });

    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        None
    } else {
        Some(out)
    }
}
