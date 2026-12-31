//! Physical Photo Paper Frame / Border Engine in linear `ITU-R BT.2020`.
//!
//! Renders simulated photographic print margins whose base color is derived physically
//! from the active photo paper profile's `base_density` spectrum (or custom/tinted RGB),
//! complete with procedural paper fiber/gloss texture, recessed inner print bevel,
//! standard gallery aspect ratios, and authentic Polaroid 600 / Instax Mini / Square / Wide
//! instant-film geometries — always preserving 100% native photo pixel density.

use rayon::prelude::*;
use spektrafilm_core::illuminants;
use spektrafilm_core::profile::Profile;
use spektrafilm_math::colorspace::{
    SRGB_TO_XYZ_F64, XYZ_TO_REC2020_F64, chromatic_adaptation_matrix_f64, convert_rgb_linear,
    srgb_decode_f64,
};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_math::spectral;

use crate::recipe::{
    FrameAspectRatio, FrameColorMode, FrameFitMode, PaperFrameParams, PaperFrameStyle,
    PaperSurfaceFinish,
};

/// Maximum pixel-area expansion ratio in `Contain` mode to prevent Android OOM on extreme panoramas.
const MAX_CONTAIN_EXPANSION_RATIO: f64 = 2.25;
/// Absolute ceiling in total megapixels for extreme `Contain` padding on giant photos.
/// Android stays conservative (85 MP) to prevent OOM; desktop supports 96–100 MP photos with full frames.
#[cfg(target_os = "android")]
const MAX_CONTAIN_TOTAL_PIXELS: f64 = 85_000_000.0;
#[cfg(not(target_os = "android"))]
const MAX_CONTAIN_TOTAL_PIXELS: f64 = 220_000_000.0;

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[inline]
fn hash_2d(ix: i32, iy: i32, seed: u64) -> f64 {
    let key = ((ix as u32 as u64) << 32)
        ^ (iy as u32 as u64)
        ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let h = splitmix64(key);
    ((h >> 40) as f64) * (1.0 / ((1u32 << 24) as f64))
}

#[inline]
fn smooth_noise(x: f64, y: f64, seed: u64) -> f64 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f64;
    let fy = y - iy as f64;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash_2d(ix, iy, seed);
    let b = hash_2d(ix + 1, iy, seed);
    let c = hash_2d(ix, iy + 1, seed);
    let d = hash_2d(ix + 1, iy + 1, seed);
    (a + (b - a) * ux) + ((c + (d - c) * ux) - (a + (b - a) * ux)) * uy
}

/// Compute the physical unexposed paper-white RGB reflectance in linear `ITU-R BT.2020`
/// directly from a print paper profile's `base_density` spectrum under its viewing illuminant.
pub fn compute_paper_base_rec2020(profile: &Profile) -> [f64; 3] {
    let base_d = &profile.data.base_density;
    if base_d.is_empty() {
        return srgb_u8_to_linear_rec2020([246, 243, 236]);
    }
    let illu_f32 = illuminants::select_illuminant_f32(&profile.info.viewing_illuminant, true);
    let illu = illuminants::select_illuminant_f64(&profile.info.viewing_illuminant, true);
    let n_wl = base_d
        .len()
        .min(illu.len())
        .min(spectral::N_WAVELENGTHS);
    if n_wl == 0 {
        return srgb_u8_to_linear_rec2020([246, 243, 236]);
    }

    let mut norm = 0.0f64;
    let mut xyz = [0.0f64; 3];
    for i in 0..n_wl {
        let d = base_d[i];
        let t = if d.is_finite() {
            10.0f64.powf(-d.clamp(0.0, 2.5))
        } else {
            0.90
        };
        let li = illu[i];
        norm += li * spectral::CMF_Y_F64[i];
        xyz[0] += li * t * spectral::CMF_X_F64[i];
        xyz[1] += li * t * spectral::CMF_Y_F64[i];
        xyz[2] += li * t * spectral::CMF_Z_F64[i];
    }
    if norm <= 1e-12 || !xyz[1].is_finite() || xyz[1] <= 1e-6 {
        return srgb_u8_to_linear_rec2020([246, 243, 236]);
    }
    for c in 0..3 {
        xyz[c] /= norm;
    }

    let viewing_white = spectral::illuminant_xyz_f64(&illu_f32);
    let d65_white = spectral::colorspace_white_xyz_f64("ITU-R BT.2020");
    let cat = chromatic_adaptation_matrix_f64(viewing_white, d65_white);
    let xa = cat[0][0] * xyz[0] + cat[0][1] * xyz[1] + cat[0][2] * xyz[2];
    let ya = cat[1][0] * xyz[0] + cat[1][1] * xyz[1] + cat[1][2] * xyz[2];
    let za = cat[2][0] * xyz[0] + cat[2][1] * xyz[1] + cat[2][2] * xyz[2];

    let mut rgb = [
        XYZ_TO_REC2020_F64[0][0] * xa
            + XYZ_TO_REC2020_F64[0][1] * ya
            + XYZ_TO_REC2020_F64[0][2] * za,
        XYZ_TO_REC2020_F64[1][0] * xa
            + XYZ_TO_REC2020_F64[1][1] * ya
            + XYZ_TO_REC2020_F64[1][2] * za,
        XYZ_TO_REC2020_F64[2][0] * xa
            + XYZ_TO_REC2020_F64[2][1] * ya
            + XYZ_TO_REC2020_F64[2][2] * za,
    ];

    // Lift very dense print bases gently into realistic reflective paper white (0.86..0.95)
    // while strictly preserving the exact spectral chromaticity ratios (warm/cool paper cast).
    let max_ch = rgb[0].max(rgb[1]).max(rgb[2]);
    if max_ch > 1e-6 {
        let target_peak = max_ch.clamp(0.86, 0.96);
        let gain = target_peak / max_ch;
        for c in 0..3 {
            rgb[c] = (rgb[c] * gain).clamp(0.02, 0.99);
        }
    }
    rgb
}

pub fn srgb_u8_to_linear_rec2020(c: [u8; 3]) -> [f64; 3] {
    let lin_srgb = [
        srgb_decode_f64(c[0] as f64 / 255.0),
        srgb_decode_f64(c[1] as f64 / 255.0),
        srgb_decode_f64(c[2] as f64 / 255.0),
    ];
    let out = convert_rgb_linear(lin_srgb, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64);
    [
        out[0].clamp(0.0, 1.0),
        out[1].clamp(0.0, 1.0),
        out[2].clamp(0.0, 1.0),
    ]
}

fn target_window_and_outer_aspect(aspect: FrameAspectRatio) -> (Option<f64>, Option<f64>) {
    match aspect {
        FrameAspectRatio::Original => (None, None),
        FrameAspectRatio::Ratio1x1 => (Some(1.0), Some(1.0)),
        FrameAspectRatio::Ratio4x5 => (Some(4.0 / 5.0), Some(4.0 / 5.0)),
        FrameAspectRatio::Ratio5x4 => (Some(5.0 / 4.0), Some(5.0 / 4.0)),
        FrameAspectRatio::Ratio3x2 => (Some(3.0 / 2.0), Some(3.0 / 2.0)),
        FrameAspectRatio::Ratio2x3 => (Some(2.0 / 3.0), Some(2.0 / 3.0)),
        FrameAspectRatio::Ratio4x3 => (Some(4.0 / 3.0), Some(4.0 / 3.0)),
        FrameAspectRatio::Ratio3x4 => (Some(3.0 / 4.0), Some(3.0 / 4.0)),
        FrameAspectRatio::Ratio16x9 => (Some(16.0 / 9.0), Some(16.0 / 9.0)),
        FrameAspectRatio::Ratio9x16 => (Some(9.0 / 16.0), Some(9.0 / 16.0)),
        // Medium format 6x7 (Mamiya 7 / Pentax 67)
        FrameAspectRatio::Ratio7x6 => (Some(7.0 / 6.0), Some(7.0 / 6.0)),
        FrameAspectRatio::Ratio6x7 => (Some(6.0 / 7.0), Some(6.0 / 7.0)),
        // Hasselblad XPan / Fujifilm TX-1 panoramic 24x65 mm
        FrameAspectRatio::XPan => (Some(65.0 / 24.0), Some(65.0 / 24.0)),
        // Medium format 6x12 panorama / Univisium 2:1
        FrameAspectRatio::Ratio6x12 => (Some(2.0), Some(2.0)),
        // Medium format 6x17 panorama (Linhof Technorama / Fuji G617)
        FrameAspectRatio::Ratio6x17 => (Some(17.0 / 6.0), Some(17.0 / 6.0)),
        // ISO 216 / DIN A paper ratios
        FrameAspectRatio::DinA => (Some(std::f64::consts::SQRT_2), Some(std::f64::consts::SQRT_2)),
        FrameAspectRatio::DinAPortrait => (
            Some(1.0 / std::f64::consts::SQRT_2),
            Some(1.0 / std::f64::consts::SQRT_2),
        ),
        // Motion-picture Academy, Flat, and Anamorphic Scope ratios
        FrameAspectRatio::CinemaAcademy => (Some(1.37), Some(1.37)),
        FrameAspectRatio::CinemaFlat => (Some(1.85), Some(1.85)),
        FrameAspectRatio::CinemaScope => (Some(2.39), Some(2.39)),
        // Physical Polaroid 600 / SX-70: 79x79mm window inside 88.9x106.7mm card
        FrameAspectRatio::Polaroid600 => (Some(1.0), Some(88.9 / 106.7)),
        // Physical Instax Mini: 46x62mm window inside 54x86mm card
        FrameAspectRatio::InstaxMini => (Some(46.0 / 62.0), Some(54.0 / 86.0)),
        // Physical Instax Square: 62x62mm window inside 72x86mm card
        FrameAspectRatio::InstaxSquare => (Some(1.0), Some(72.0 / 86.0)),
        // Physical Instax Wide: 99x62mm window inside 108x86mm card
        FrameAspectRatio::InstaxWide => (Some(99.0 / 62.0), Some(108.0 / 86.0)),
    }
}

fn resolve_frame_base_color(
    params: &PaperFrameParams,
    paper_base_rec2020: Option<[f64; 3]>,
) -> [f64; 3] {
    let paper = paper_base_rec2020.unwrap_or_else(|| srgb_u8_to_linear_rec2020([246, 243, 236]));
    let custom = srgb_u8_to_linear_rec2020(params.custom_color_srgb);
    match params.color_mode {
        FrameColorMode::SelectedPaper => paper,
        FrameColorMode::CustomColor => custom,
        FrameColorMode::PaperTinted => [
            (paper[0] * 0.60 + custom[0] * 0.40).clamp(0.0, 1.0),
            (paper[1] * 0.60 + custom[1] * 0.40).clamp(0.0, 1.0),
            (paper[2] * 0.60 + custom[2] * 0.40).clamp(0.0, 1.0),
        ],
    }
}

/// Computed pixel geometry for a framed photograph (shared by dimension queries and rendering).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaperFrameLayout {
    pub crop_x: u32,
    pub crop_y: u32,
    pub win_w: u32,
    pub win_h: u32,
    pub left_m: u32,
    pub right_m: u32,
    pub top_m: u32,
    pub bottom_m: u32,
    pub out_w: u32,
    pub out_h: u32,
}

/// Compute the exact crop window, paper margins, and final output dimensions for `params`.
/// When `even_output_dims` is true (e.g. `yuv420p` video encoding), adds 1 px to the right/bottom
/// paper margin as needed so both output dimensions are even without touching photo pixels.
pub fn compute_paper_frame_layout(
    src_w: u32,
    src_h: u32,
    params: &PaperFrameParams,
    even_output_dims: bool,
) -> PaperFrameLayout {
    if !params.active || src_w == 0 || src_h == 0 {
        return PaperFrameLayout {
            crop_x: 0,
            crop_y: 0,
            win_w: src_w,
            win_h: src_h,
            left_m: 0,
            right_m: 0,
            top_m: 0,
            bottom_m: 0,
            out_w: src_w,
            out_h: src_h,
        };
    }

    let thickness = if params.border_thickness.is_finite() {
        params.border_thickness.clamp(0.0, 0.35) as f64
    } else {
        0.06
    };
    let chin_extra = if params.bottom_chin_extra.is_finite() {
        params.bottom_chin_extra.clamp(0.0, 0.35) as f64
    } else {
        0.0
    };

    let (win_aspect_opt, outer_aspect_opt) = target_window_and_outer_aspect(params.aspect_ratio);

    // 1. Determine source crop window (Cover crops at 100% native pixel density; Contain keeps 100% of photo)
    let (crop_x, crop_y, win_w, win_h) = match (params.fit_mode, win_aspect_opt) {
        (FrameFitMode::Cover, Some(target_ar)) => {
            let cur_ar = src_w as f64 / src_h as f64;
            if cur_ar > target_ar {
                let nw = ((src_h as f64) * target_ar).round().clamp(1.0, src_w as f64) as u32;
                let cx = (src_w - nw) / 2;
                (cx, 0, nw, src_h)
            } else {
                let nh = ((src_w as f64) / target_ar).round().clamp(1.0, src_h as f64) as u32;
                let cy = (src_h - nh) / 2;
                (0, cy, src_w, nh)
            }
        }
        _ => (0, 0, src_w, src_h),
    };

    // 2. Compute baseline physical margins relative to inner photo short edge
    let short_edge = win_w.min(win_h) as f64;
    let mut left_m = (short_edge * thickness).round() as u32;
    let mut right_m = left_m;
    let mut top_m = left_m;
    let mut bottom_m = (short_edge * (thickness + chin_extra)).round() as u32;

    // 3. In Contain mode with an explicit outer aspect ratio, expand symmetric padding to meet outer aspect
    //    while strictly honoring the peak-RAM expansion safety guard (never downscaling photo pixels).
    if params.fit_mode == FrameFitMode::Contain {
        if let Some(target_outer_ar) = outer_aspect_opt {
            let base_w = (win_w + left_m + right_m) as f64;
            let base_h = (win_h + top_m + bottom_m) as f64;
            let cur_outer_ar = base_w / base_h.max(1.0);
            let (desired_w, desired_h) = if cur_outer_ar < target_outer_ar {
                ((base_h * target_outer_ar).round(), base_h)
            } else {
                (base_w, (base_w / target_outer_ar).round())
            };

            let src_pixels = (src_w as f64) * (src_h as f64);
            let max_pixels =
                (src_pixels * MAX_CONTAIN_EXPANSION_RATIO).min(MAX_CONTAIN_TOTAL_PIXELS);
            let desired_pixels = desired_w * desired_h;

            let (final_w, final_h) =
                if desired_pixels > max_pixels && desired_pixels > base_w * base_h {
                    // Clamp only the extra aspect-padding margin above base_w/base_h, keeping 100% of photo intact
                    let extra_w = (desired_w - base_w).max(0.0);
                    let extra_h = (desired_h - base_h).max(0.0);
                    if extra_w > 0.0 {
                        let allowed_w = (max_pixels / base_h.max(1.0)).max(base_w).min(desired_w);
                        (allowed_w.floor(), base_h)
                    } else if extra_h > 0.0 {
                        let allowed_h = (max_pixels / base_w.max(1.0)).max(base_h).min(desired_h);
                        (base_w, allowed_h.floor())
                    } else {
                        (base_w, base_h)
                    }
                } else {
                    (desired_w, desired_h)
                };

            let add_w = (final_w as u32).saturating_sub(win_w + left_m + right_m);
            let add_h = (final_h as u32).saturating_sub(win_h + top_m + bottom_m);
            left_m += add_w / 2;
            right_m += add_w - add_w / 2;
            // Slightly bias vertical placement upward for gallery balance
            let top_add = (add_h * 45) / 100;
            top_m += top_add;
            bottom_m += add_h - top_add;
        }
    }

    // 4. Hard peak-RAM safety cap for giant 50 MP photos with extreme manual borders:
    //    proportionally trim only empty paper margins so total canvas stays <= MAX_CONTAIN_TOTAL_PIXELS
    //    while NEVER downscaling a single pixel of the photograph itself (`win_w x win_h`).
    clamp_margins_to_pixel_budget(
        win_w,
        win_h,
        &mut left_m,
        &mut right_m,
        &mut top_m,
        &mut bottom_m,
        MAX_CONTAIN_TOTAL_PIXELS,
    );

    let mut out_w = win_w.saturating_add(left_m).saturating_add(right_m).max(1);
    let mut out_h = win_h.saturating_add(top_m).saturating_add(bottom_m).max(1);
    if even_output_dims {
        if out_w % 2 == 1 {
            right_m = right_m.saturating_add(1);
            out_w = out_w.saturating_add(1);
        }
        if out_h % 2 == 1 {
            bottom_m = bottom_m.saturating_add(1);
            out_h = out_h.saturating_add(1);
        }
    }

    PaperFrameLayout {
        crop_x,
        crop_y,
        win_w,
        win_h,
        left_m,
        right_m,
        top_m,
        bottom_m,
        out_w,
        out_h,
    }
}

/// Return the outer framed `(width, height)` for an inner image of `(src_w, src_h)`.
pub fn framed_dimensions(
    src_w: u32,
    src_h: u32,
    params: &PaperFrameParams,
    even_output_dims: bool,
) -> (u32, u32) {
    let layout = compute_paper_frame_layout(src_w, src_h, params, even_output_dims);
    (layout.out_w, layout.out_h)
}

/// Apply a simulated physical photo paper border/frame around `img` in linear `ITU-R BT.2020`.
/// Never downscales photo pixels; obeys `Cover` (1:1 center-crop) and `Contain` (100% uncropped
/// photo with peak-RAM expansion safety guard).
pub fn apply_paper_frame(
    img: &ImageBuf,
    params: &PaperFrameParams,
    paper_base_rec2020: Option<[f64; 3]>,
) -> ImageBuf {
    apply_paper_frame_with_options(img, params, paper_base_rec2020, false)
}

/// Same as [`apply_paper_frame`], optionally padding outer paper margins by 1 px so output
/// dimensions are even for `yuv420p` video encoding.
pub fn apply_paper_frame_with_options(
    img: &ImageBuf,
    params: &PaperFrameParams,
    paper_base_rec2020: Option<[f64; 3]>,
    even_output_dims: bool,
) -> ImageBuf {
    if !params.active || img.width == 0 || img.height == 0 {
        return img.clone();
    }

    let texture_amt = if params.paper_texture.is_finite() {
        params.paper_texture.clamp(0.0, 1.0) as f64
    } else {
        0.35
    };
    let bevel_amt = if params.inner_bevel.is_finite() {
        params.inner_bevel.clamp(0.0, 1.0) as f64
    } else {
        0.35
    };

    let PaperFrameLayout {
        crop_x,
        crop_y,
        win_w,
        win_h,
        left_m,
        top_m,
        out_w,
        out_h,
        ..
    } = compute_paper_frame_layout(img.width, img.height, params, even_output_dims);
    let base_rgb = resolve_frame_base_color(params, paper_base_rec2020);
    let outer_long = out_w.max(out_h).max(1) as f64;
    let seed = params.seed;
    let finish = params.surface_finish;

    // Subtle recessed inner bevel width (resolution-independent)
    let bevel_px = (outer_long * 0.0045).clamp(1.5, 14.0) * bevel_amt;
    let is_instant = matches!(
        params.aspect_ratio,
        FrameAspectRatio::Polaroid600
            | FrameAspectRatio::InstaxMini
            | FrameAspectRatio::InstaxSquare
            | FrameAspectRatio::InstaxWide
    );
    let style = params.style;
    let inner_corner_r = match style {
        PaperFrameStyle::SlideMount => (outer_long * 0.012).clamp(3.0, 32.0),
        PaperFrameStyle::NegativeCarrier => (outer_long * 0.002).clamp(0.5, 5.0),
        PaperFrameStyle::FilmStrip35mm => (outer_long * 0.003).clamp(1.0, 8.0),
        PaperFrameStyle::Classic if is_instant && bevel_amt > 0.05 => {
            (outer_long * 0.004).clamp(1.0, 10.0)
        }
        _ => 0.0,
    };
    let light_table_rgb = srgb_u8_to_linear_rec2020([244, 240, 231]);
    let rebate_line_rgb = srgb_u8_to_linear_rec2020([204, 152, 74]);

    let wx0 = left_m as i64;
    let wy0 = top_m as i64;
    let wx1 = (left_m + win_w) as i64;
    let wy1 = (top_m + win_h) as i64;

    let mut out = ImageBuf::new(out_w, out_h);
    let row_stride = (out_w as usize) * 3;

    out.data
        .par_chunks_exact_mut(row_stride)
        .enumerate()
        .for_each(|(oy_u, row_out)| {
            let oy = oy_u as i64;
            let v_norm = oy_u as f64 / outer_long;

            for ox_u in 0..(out_w as usize) {
                let ox = ox_u as i64;
                let u_norm = ox_u as f64 / outer_long;

                // Evaluate paper surface color at (ox, oy)
                let eval_paper = || -> [f64; 3] {
                    let mut delta = 0.0;
                    if texture_amt > 1e-4 {
                        match finish {
                            PaperSurfaceFinish::BarytaFiber => {
                                let fine = smooth_noise(u_norm * 420.0, v_norm * 420.0, seed) - 0.5;
                                let fiber = smooth_noise(u_norm * 140.0, v_norm * 240.0, seed ^ 0x51a3) - 0.5;
                                delta = (fine * 0.030 + fiber * 0.022) * texture_amt;
                            }
                            PaperSurfaceFinish::RcPearl => {
                                let stipple = smooth_noise(u_norm * 560.0, v_norm * 560.0, seed) - 0.5;
                                let sheen = ((u_norm * 0.6 + v_norm * 0.4) - 0.5) * 0.018;
                                delta = (stipple * 0.022 + sheen) * texture_amt;
                            }
                            PaperSurfaceFinish::InstantGloss => {
                                // Smooth polymer sheen + gentle warm paper ageing gradient near outer edge
                                let micro = smooth_noise(u_norm * 260.0, v_norm * 260.0, seed) - 0.5;
                                let diag = ((1.0 - u_norm) * 0.55 + (1.0 - v_norm) * 0.45 - 0.5) * 0.028;
                                let edge_x = (ox_u as f64 / out_w as f64).min(1.0 - ox_u as f64 / out_w as f64);
                                let edge_y = (oy_u as f64 / out_h as f64).min(1.0 - oy_u as f64 / out_h as f64);
                                let edge_v = (edge_x.min(edge_y) / 0.06).clamp(0.0, 1.0);
                                let edge_shade = (edge_v - 1.0) * 0.022;
                                delta = (micro * 0.010 + diag + edge_shade) * texture_amt;
                            }
                            PaperSurfaceFinish::MatteCotton => {
                                let rag1 = smooth_noise(u_norm * 260.0, v_norm * 260.0, seed) - 0.5;
                                let rag2 = smooth_noise(u_norm * 95.0, v_norm * 135.0, seed ^ 0x9931) - 0.5;
                                delta = (rag1 * 0.048 + rag2 * 0.032) * texture_amt;
                            }
                        }
                    }

                    // Subtle paper rim highlight just outside the bottom/right edge of the recessed window
                    let mut rim = 0.0;
                    if bevel_px > 0.5 {
                        let dist_out_l = (wx0 - ox) as f64;
                        let dist_out_t = (wy0 - oy) as f64;
                        let dist_out_r = (ox - wx1) as f64;
                        let dist_out_b = (oy - wy1) as f64;
                        let near_x = ox >= wx0 - 2 && ox <= wx1 + 2;
                        let near_y = oy >= wy0 - 2 && oy <= wy1 + 2;
                        if near_x && dist_out_b >= 0.0 && dist_out_b < bevel_px {
                            rim += (1.0 - dist_out_b / bevel_px) * 0.038 * bevel_amt;
                        }
                        if near_y && dist_out_r >= 0.0 && dist_out_r < bevel_px {
                            rim += (1.0 - dist_out_r / bevel_px) * 0.030 * bevel_amt;
                        }
                        if near_x && dist_out_t >= 0.0 && dist_out_t < bevel_px * 0.8 {
                            rim -= (1.0 - dist_out_t / (bevel_px * 0.8)) * 0.032 * bevel_amt;
                        }
                        if near_y && dist_out_l >= 0.0 && dist_out_l < bevel_px * 0.8 {
                            rim -= (1.0 - dist_out_l / (bevel_px * 0.8)) * 0.026 * bevel_amt;
                        }
                    }

                    let scale = (1.0 + delta + rim).clamp(0.0, 1.12);
                    let mut border_rgb = [
                        (base_rgb[0] * scale).clamp(0.0, 1.0),
                        (base_rgb[1] * scale).clamp(0.0, 1.0),
                        (base_rgb[2] * scale).clamp(0.0, 1.0),
                    ];

                    match style {
                        PaperFrameStyle::Classic => {}
                        PaperFrameStyle::NegativeCarrier => {
                            // Subtle brushed dark metal carrier grain + bright filed inner rebate edge
                            let brushed = (smooth_noise(u_norm * 32.0, v_norm * 480.0, seed ^ 0x31F) - 0.5) * 0.035;
                            let d_l = (wx0 - ox) as f64;
                            let d_t = (wy0 - oy) as f64;
                            let d_r = (ox - wx1) as f64;
                            let d_b = (oy - wy1) as f64;
                            let min_out = d_l.max(d_t).max(d_r).max(d_b);
                            let in_span_x = ox >= wx0 - 4 && ox <= wx1 + 4;
                            let in_span_y = oy >= wy0 - 4 && oy <= wy1 + 4;
                            let lip = if (in_span_x && in_span_y) && min_out >= 0.0 && min_out < (outer_long * 0.005).clamp(1.5, 16.0) {
                                let wob = smooth_noise(u_norm * 180.0, v_norm * 180.0, seed ^ 0x77D);
                                if wob > 0.35 { 0.065 * bevel_amt } else { 0.015 * bevel_amt }
                            } else {
                                0.0
                            };
                            for c in 0..3 {
                                border_rgb[c] = (border_rgb[c] * (1.0 + brushed) + lip).clamp(0.0, 1.0);
                            }
                        }
                        PaperFrameStyle::FilmStrip35mm => {
                            // Perforated 35mm sprocket holes along top/bottom margins + amber edge rebate stripe
                            let band_top = top_m as f64;
                            let band_bot = (out_h - (top_m + win_h)) as f64;
                            let in_top_band = oy < wy0 && band_top > 6.0;
                            let in_bot_band = oy >= wy1 && band_bot > 6.0;
                            if in_top_band || in_bot_band {
                                let band_h = if in_top_band { band_top } else { band_bot };
                                let local_y = if in_top_band {
                                    oy_u as f64 / band_h
                                } else {
                                    (oy - wy1) as f64 / band_h
                                };
                                // 10 sprocket perforations across frame width
                                let cell = (ox_u as f64 / out_w as f64) * 10.0;
                                let frac = cell.fract();
                                let hole_cy = if in_top_band { 0.46 } else { 0.54 };
                                let hx = (frac - 0.5).abs();
                                let hy = (local_y - hole_cy).abs();
                                let hw = 0.23;
                                let hh = 0.24;
                                let cr = 0.07;
                                let qx = (hx - (hw - cr)).max(0.0);
                                let qy = (hy - (hh - cr)).max(0.0);
                                let dist = (qx * qx + qy * qy).sqrt() - cr;
                                if dist < 0.015 {
                                    let aa = ((0.015 - dist) / 0.03).clamp(0.0, 1.0);
                                    for c in 0..3 {
                                        border_rgb[c] = border_rgb[c] * (1.0 - aa) + light_table_rgb[c] * aa;
                                    }
                                } else {
                                    // Subtle amber film code strip near inner window edge
                                    let stripe_y = if in_top_band {
                                        (local_y - 0.87).abs()
                                    } else {
                                        (local_y - 0.13).abs()
                                    };
                                    if stripe_y < 0.025 && (cell * 2.0).fract() < 0.65 {
                                        for c in 0..3 {
                                            border_rgb[c] = border_rgb[c] * 0.58 + rebate_line_rgb[c] * 0.42;
                                        }
                                    }
                                }
                            }
                        }
                        PaperFrameStyle::SlideMount => {
                            // Subtle embossed step groove around the cardboard/plastic slide mount
                            let step_x = (ox_u as f64 / out_w as f64).min(1.0 - ox_u as f64 / out_w as f64);
                            let step_y = (oy_u as f64 / out_h as f64).min(1.0 - oy_u as f64 / out_h as f64);
                            let edge_min = step_x.min(step_y);
                            if (edge_min - 0.045).abs() < 0.004 {
                                for c in 0..3 {
                                    border_rgb[c] = (border_rgb[c] * 0.90).clamp(0.0, 1.0);
                                }
                            } else if (edge_min - 0.050).abs() < 0.003 {
                                for c in 0..3 {
                                    border_rgb[c] = (border_rgb[c] * 1.04).clamp(0.0, 1.0);
                                }
                            }
                        }
                    }

                    border_rgb
                };

                let in_box = ox >= wx0 && ox < wx1 && oy >= wy0 && oy < wy1;
                let px_rgb = if in_box {
                    // Check optional subtle rounded inner emulsion-well corner for Polaroid/Instax
                    let mut mask_photo = 1.0f64;
                    if inner_corner_r > 0.5 {
                        let lx = (ox - wx0) as f64;
                        let ly = (oy - wy0) as f64;
                        let rx = (wx1 - 1 - ox) as f64;
                        let ry = (wy1 - 1 - oy) as f64;
                        let cx = lx.min(rx);
                        let cy = ly.min(ry);
                        if cx < inner_corner_r && cy < inner_corner_r {
                            let dx = inner_corner_r - cx;
                            let dy = inner_corner_r - cy;
                            let d = (dx * dx + dy * dy).sqrt();
                            mask_photo = (inner_corner_r + 0.5 - d).clamp(0.0, 1.0);
                        }
                    }

                    let sx = crop_x + (ox - wx0) as u32;
                    let sy = crop_y + (oy - wy0) as u32;
                    let src_px = img.get(sx, sy);
                    let mut p = [to_f64(src_px[0]), to_f64(src_px[1]), to_f64(src_px[2])];

                    // Soft recessed inner shadow cast from top/left paper edge onto the photo emulsion
                    if bevel_px > 0.5 {
                        let d_left = (ox - wx0) as f64;
                        let d_top = (oy - wy0) as f64;
                        let d_right = (wx1 - 1 - ox) as f64;
                        let d_bot = (wy1 - 1 - oy) as f64;
                        let shadow_tl = (1.0 - (d_left.min(d_top) / bevel_px).clamp(0.0, 1.0))
                            .powf(1.8)
                            * 0.24
                            * bevel_amt;
                        let shadow_br = (1.0 - (d_right.min(d_bot) / (bevel_px * 0.65)).clamp(0.0, 1.0))
                            .powf(2.0)
                            * 0.10
                            * bevel_amt;
                        let att = (1.0 - shadow_tl - shadow_br).clamp(0.55, 1.0);
                        p[0] *= att;
                        p[1] *= att;
                        p[2] *= att;
                    }

                    if mask_photo < 0.999 {
                        let paper = eval_paper();
                        [
                            p[0] * mask_photo + paper[0] * (1.0 - mask_photo),
                            p[1] * mask_photo + paper[1] * (1.0 - mask_photo),
                            p[2] * mask_photo + paper[2] * (1.0 - mask_photo),
                        ]
                    } else {
                        p
                    }
                } else {
                    eval_paper()
                };

                let base = ox_u * 3;
                row_out[base] = from_f64(px_rgb[0]);
                row_out[base + 1] = from_f64(px_rgb[1]);
                row_out[base + 2] = from_f64(px_rgb[2]);
            }
        });

    out
}

/// Proportionally shrink only the empty outer margins when `(win_w + left + right) * (win_h + top + bottom)`
/// exceeds `max_total_pixels`, strictly preserving 100% of native photograph pixels (`win_w x win_h`).
pub fn clamp_margins_to_pixel_budget(
    win_w: u32,
    win_h: u32,
    left: &mut u32,
    right: &mut u32,
    top: &mut u32,
    bottom: &mut u32,
    max_total_pixels: f64,
) {
    let w = win_w as f64;
    let h = win_h as f64;
    let mw = (*left + *right) as f64;
    let mh = (*top + *bottom) as f64;
    if (w + mw) * (h + mh) <= max_total_pixels || (mw <= 0.0 && mh <= 0.0) {
        return;
    }
    if w * h >= max_total_pixels {
        *left = 0;
        *right = 0;
        *top = 0;
        *bottom = 0;
        return;
    }
    // Solve (w + s*mw) * (h + s*mh) = max_total_pixels for s in (0, 1)
    let a = mw * mh;
    let b = w * mh + h * mw;
    let c = w * h - max_total_pixels;
    let s = if a > 1e-6 {
        let disc = (b * b - 4.0 * a * c).max(0.0).sqrt();
        ((-b + disc) / (2.0 * a)).clamp(0.0, 1.0)
    } else if b > 1e-6 {
        (-c / b).clamp(0.0, 1.0)
    } else {
        0.0
    };
    *left = ((*left as f64) * s).floor() as u32;
    *right = ((*right as f64) * s).floor() as u32;
    *top = ((*top as f64) * s).floor() as u32;
    *bottom = ((*bottom as f64) * s).floor() as u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framed_dimensions_matches_apply_paper_frame_and_enforces_even_dims() {
        for (w, h) in [(120u32, 80u32), (121, 81), (95, 130)] {
            let img = ImageBuf::new(w, h);
            for aspect in [
                FrameAspectRatio::Original,
                FrameAspectRatio::Polaroid600,
                FrameAspectRatio::InstaxMini,
                FrameAspectRatio::InstaxWide,
            ] {
                let params = PaperFrameParams {
                    active: true,
                    aspect_ratio: aspect,
                    border_thickness: 0.055,
                    bottom_chin_extra: 0.14,
                    ..PaperFrameParams::default()
                };
                let (ew, eh) = framed_dimensions(w, h, &params, true);
                assert_eq!(ew % 2, 0, "expected even width for {w}x{h} {aspect:?}");
                assert_eq!(eh % 2, 0, "expected even height for {w}x{h} {aspect:?}");
                let rendered = apply_paper_frame_with_options(&img, &params, None, true);
                assert_eq!((rendered.width, rendered.height), (ew, eh));
            }
        }
    }

    #[test]
    fn extended_photographic_aspect_ratios_cover_and_even_dims() {
        let img = ImageBuf::new(600, 400);
        let cases = [
            (FrameAspectRatio::XPan, 65.0 / 24.0),
            (FrameAspectRatio::Ratio6x17, 17.0 / 6.0),
            (FrameAspectRatio::Ratio7x6, 7.0 / 6.0),
            (FrameAspectRatio::DinA, std::f64::consts::SQRT_2),
            (FrameAspectRatio::CinemaScope, 2.39),
        ];
        for (aspect, want_ar) in cases {
            let params = PaperFrameParams {
                active: true,
                aspect_ratio: aspect,
                fit_mode: FrameFitMode::Cover,
                border_thickness: 0.0,
                bottom_chin_extra: 0.0,
                ..PaperFrameParams::default()
            };
            let (ew, eh) = framed_dimensions(img.width, img.height, &params, true);
            assert_eq!(ew % 2, 0);
            assert_eq!(eh % 2, 0);
            let got_ar = ew as f64 / eh as f64;
            assert!(
                (got_ar - want_ar).abs() < 0.05,
                "{aspect:?}: expected ~{want_ar:.3}, got {got_ar:.3} ({ew}x{eh})"
            );
        }
    }
}
