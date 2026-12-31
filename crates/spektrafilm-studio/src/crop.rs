//! Non-destructive pre-film crop engine in linear `ITU-R BT.2020`.
//!
//! Cropping executes at pipeline Stage 0 so grain pitch, vignetting, bokeh swirl,
//! light leaks, and analog video frames authentically honor the cropped film gate
//! while preserving 100% native pixel density on full-resolution exports.

use rayon::prelude::*;
use spektrafilm_math::image::ImageBuf;

use crate::recipe::{CropParams, Rotation90};
use crate::vintage_bokeh::DepthMapBuf;

/// Rotate an `ImageBuf` by a non-destructive right-angle increment (parallelized across rows).
pub fn rotate_image(src: &ImageBuf, rotation: Rotation90) -> ImageBuf {
    if rotation.is_identity() || src.width == 0 || src.height == 0 {
        return src.clone();
    }
    let w = src.width;
    let h = src.height;
    let src_w = w as usize;
    let src_h = h as usize;
    let src_data = &src.data;

    match rotation {
        Rotation90::Deg0 => src.clone(),
        Rotation90::Deg90 => {
            // 90° CW: out is (h x w), top-left (0,0) -> top-right (h-1,0)
            let mut out = ImageBuf::new(h, w);
            out.par_rows_mut().enumerate().for_each(|(dy, dst_row)| {
                let sx = dy;
                for dx in 0..src_h {
                    let sy = src_h - 1 - dx;
                    let src_off = (sy * src_w + sx) * 3;
                    let dst_off = dx * 3;
                    dst_row[dst_off..dst_off + 3].copy_from_slice(&src_data[src_off..src_off + 3]);
                }
            });
            out
        }
        Rotation90::Deg180 => {
            let mut out = ImageBuf::new(w, h);
            out.par_rows_mut().enumerate().for_each(|(dy, dst_row)| {
                let sy = src_h - 1 - dy;
                for dx in 0..src_w {
                    let sx = src_w - 1 - dx;
                    let src_off = (sy * src_w + sx) * 3;
                    let dst_off = dx * 3;
                    dst_row[dst_off..dst_off + 3].copy_from_slice(&src_data[src_off..src_off + 3]);
                }
            });
            out
        }
        Rotation90::Deg270 => {
            // 90° CCW (270° CW): out is (h x w), top-left (0,0) -> bottom-left (0,w-1)
            let mut out = ImageBuf::new(h, w);
            out.par_rows_mut().enumerate().for_each(|(dy, dst_row)| {
                let sx = src_w - 1 - dy;
                for dx in 0..src_h {
                    let sy = dx;
                    let src_off = (sy * src_w + sx) * 3;
                    let dst_off = dx * 3;
                    dst_row[dst_off..dst_off + 3].copy_from_slice(&src_data[src_off..src_off + 3]);
                }
            });
            out
        }
    }
}

/// Rotate an external `DepthMapBuf` with the exact same coordinate transform as `rotate_image`.
pub fn rotate_depth_map(dm: &DepthMapBuf, rotation: Rotation90) -> DepthMapBuf {
    if rotation.is_identity() || dm.width == 0 || dm.height == 0 {
        return dm.clone();
    }
    let w = dm.width as usize;
    let h = dm.height as usize;
    let (out_w, out_h) = rotation.rotated_dimensions(dm.width, dm.height);
    let mut data = vec![0.0_f32; (out_w as usize) * (out_h as usize)];
    match rotation {
        Rotation90::Deg0 => return dm.clone(),
        Rotation90::Deg90 => {
            for dy in 0..w {
                for dx in 0..h {
                    let sy = h - 1 - dx;
                    data[dy * h + dx] = dm.data[sy * w + dy];
                }
            }
        }
        Rotation90::Deg180 => {
            for dy in 0..h {
                let sy = h - 1 - dy;
                for dx in 0..w {
                    data[dy * w + dx] = dm.data[sy * w + (w - 1 - dx)];
                }
            }
        }
        Rotation90::Deg270 => {
            for dy in 0..w {
                let sx = w - 1 - dy;
                for dx in 0..h {
                    data[dy * h + dx] = dm.data[dx * w + sx];
                }
            }
        }
    }
    DepthMapBuf {
        width: out_w,
        height: out_h,
        data,
    }
}

/// Return output `(width, height)` after applying Stage-0 rotation and crop.
pub fn transformed_dimensions(
    src_w: u32,
    src_h: u32,
    rotation: Rotation90,
    crop: &CropParams,
    even_dims: bool,
) -> (u32, u32) {
    let (rw, rh) = rotation.rotated_dimensions(src_w, src_h);
    cropped_dimensions(rw, rh, crop, even_dims)
}

/// Computed pixel rectangle clamped strictly inside source bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Compute the pixel crop rectangle for `(src_w, src_h)` using `params`.
///
/// When `even_dims` is true (e.g. `yuv420p` video output without an outer paper frame),
/// both `width` and `height` are adjusted to even values `>= 2` (when source permits)
/// strictly within `0..=src_w` / `0..=src_h`.
pub fn compute_crop_rect(
    src_w: u32,
    src_h: u32,
    params: &CropParams,
    even_dims: bool,
) -> CropRect {
    if !params.is_active() || src_w == 0 || src_h == 0 {
        return CropRect {
            x: 0,
            y: 0,
            width: src_w,
            height: src_h,
        };
    }

    let s = params.sanitized();
    let mut x0 = ((s.x0 as f64) * (src_w as f64))
        .round()
        .clamp(0.0, src_w.saturating_sub(1) as f64) as u32;
    let mut y0 = ((s.y0 as f64) * (src_h as f64))
        .round()
        .clamp(0.0, src_h.saturating_sub(1) as f64) as u32;
    let x1 = ((s.x1 as f64) * (src_w as f64))
        .round()
        .clamp((x0 + 1) as f64, src_w as f64) as u32;
    let y1 = ((s.y1 as f64) * (src_h as f64))
        .round()
        .clamp((y0 + 1) as f64, src_h as f64) as u32;

    let mut w = x1.saturating_sub(x0).max(1);
    let mut h = y1.saturating_sub(y0).max(1);

    if even_dims {
        if src_w >= 2 {
            if w % 2 == 1 {
                if x0 + w < src_w {
                    w += 1;
                } else if x0 > 0 {
                    x0 -= 1;
                    w += 1;
                } else {
                    w = w.saturating_sub(1);
                }
            }
            if w < 2 {
                w = 2;
                if x0 + w > src_w {
                    x0 = src_w - w;
                }
            }
        }
        if src_h >= 2 {
            if h % 2 == 1 {
                if y0 + h < src_h {
                    h += 1;
                } else if y0 > 0 {
                    y0 -= 1;
                    h += 1;
                } else {
                    h = h.saturating_sub(1);
                }
            }
            if h < 2 {
                h = 2;
                if y0 + h > src_h {
                    y0 = src_h - h;
                }
            }
        }
    }

    CropRect {
        x: x0,
        y: y0,
        width: w.min(src_w.saturating_sub(x0)).max(1),
        height: h.min(src_h.saturating_sub(y0)).max(1),
    }
}

/// Return cropped output `(width, height)` for an image of size `(src_w, src_h)`.
pub fn cropped_dimensions(
    src_w: u32,
    src_h: u32,
    params: &CropParams,
    even_dims: bool,
) -> (u32, u32) {
    let rect = compute_crop_rect(src_w, src_h, params, even_dims);
    (rect.width, rect.height)
}

/// Extract `rect` from `src` in parallel row copies without resampling.
pub fn crop_image_rect(src: &ImageBuf, rect: CropRect) -> ImageBuf {
    if rect.width == 0 || rect.height == 0 || src.width == 0 || src.height == 0 {
        return src.clone();
    }
    if rect.x == 0 && rect.y == 0 && rect.width == src.width && rect.height == src.height {
        return src.clone();
    }

    let safe_x = rect.x.min(src.width.saturating_sub(1));
    let safe_y = rect.y.min(src.height.saturating_sub(1));
    let safe_w = rect.width.min(src.width.saturating_sub(safe_x)).max(1);
    let safe_h = rect.height.min(src.height.saturating_sub(safe_y)).max(1);

    let mut out = ImageBuf::new(safe_w, safe_h);
    let src_w = src.width as usize;
    let dst_w = safe_w as usize;
    let count = dst_w * 3;
    let src_data = &src.data;

    out.par_rows_mut().enumerate().for_each(|(row, dst_row)| {
        let src_off = ((safe_y as usize + row) * src_w + safe_x as usize) * 3;
        dst_row[..count].copy_from_slice(&src_data[src_off..src_off + count]);
    });
    out
}

/// Apply non-destructive crop with default (unrestricted) pixel dimensions.
pub fn apply_crop(src: &ImageBuf, params: &CropParams) -> ImageBuf {
    apply_crop_with_options(src, params, false)
}

/// Apply non-destructive crop, optionally enforcing even dimensions for `yuv420p` video.
pub fn apply_crop_with_options(src: &ImageBuf, params: &CropParams, even_dims: bool) -> ImageBuf {
    if !params.is_active() || src.width == 0 || src.height == 0 {
        return src.clone();
    }
    let rect = compute_crop_rect(src.width, src.height, params, even_dims);
    crop_image_rect(src, rect)
}

/// Extract the matching normalized sub-region of an external `DepthMapBuf` so depth-driven
/// Vintage Bokeh & LoCA stay perfectly aligned with the cropped image.
pub fn crop_depth_map(dm: &DepthMapBuf, params: &CropParams) -> DepthMapBuf {
    if !params.is_active() || dm.width == 0 || dm.height == 0 {
        return dm.clone();
    }
    let rect = compute_crop_rect(dm.width, dm.height, params, false);
    if rect.x == 0 && rect.y == 0 && rect.width == dm.width && rect.height == dm.height {
        return dm.clone();
    }
    let src_w = dm.width as usize;
    let dst_w = rect.width as usize;
    let mut data = Vec::with_capacity(dst_w * rect.height as usize);
    for row in 0..(rect.height as usize) {
        let off = (rect.y as usize + row) * src_w + rect.x as usize;
        data.extend_from_slice(&dm.data[off..off + dst_w]);
    }
    DepthMapBuf {
        width: rect.width,
        height: rect.height,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::StudioEngine;
    use crate::lut_bake::bake_lumix_lut;
    use crate::recipe::{CropAspectPreset, CropOrientation, ExportBackend, StudioRecipe};
    use crate::store::UserStore;
    use crate::tiled::render_image_tiled_with_context;
    use spektrafilm_lut::LutColorSpace;
    use spektrafilm_math::precision::from_f64;
    use std::path::PathBuf;

    fn repo_data_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("data")
    }

    #[test]
    fn centered_crop_aspect_ratios_and_orientation_flip() {
        let (sw, sh) = (6000u32, 4000u32);
        let cases = [
            (CropAspectPreset::XPan, CropOrientation::Landscape, 65.0 / 24.0),
            (CropAspectPreset::Ratio6x17, CropOrientation::Landscape, 17.0 / 6.0),
            (CropAspectPreset::Ratio7x6, CropOrientation::Landscape, 7.0 / 6.0),
            (CropAspectPreset::Ratio7x6, CropOrientation::Portrait, 6.0 / 7.0),
            (CropAspectPreset::DinA, CropOrientation::Landscape, std::f64::consts::SQRT_2),
            (CropAspectPreset::DinA, CropOrientation::Portrait, 1.0 / std::f64::consts::SQRT_2),
            (CropAspectPreset::CinemaScope, CropOrientation::Landscape, 2.39),
        ];
        for (preset, orient, want_ar) in cases {
            let crop = CropParams::centered_for_aspect(sw, sh, preset, orient);
            assert!(crop.is_active(), "expected active crop for {preset:?} {orient:?}");
            let rect = compute_crop_rect(sw, sh, &crop, false);
            let got_ar = rect.width as f64 / rect.height as f64;
            assert!(
                (got_ar - want_ar).abs() < 0.01,
                "{preset:?} {orient:?}: expected aspect {want_ar:.4}, got {got_ar:.4} ({rect:?})"
            );
            let rect_even = compute_crop_rect(sw, sh, &crop, true);
            assert_eq!(rect_even.width % 2, 0, "even width for {preset:?}");
            assert_eq!(rect_even.height % 2, 0, "even height for {preset:?}");
            assert!(rect_even.x + rect_even.width <= sw);
            assert!(rect_even.y + rect_even.height <= sh);
        }
    }

    #[test]
    fn crop_sanitizes_nan_and_out_of_bounds_and_enforces_even_dims() {
        let bad = CropParams {
            active: true,
            x0: f32::NAN,
            y0: -2.0,
            x1: 5.0,
            y1: f32::INFINITY,
            aspect: CropAspectPreset::Free,
            orientation: CropOrientation::Landscape,
        };
        let s = bad.sanitized();
        assert_eq!((s.x0, s.y0, s.x1, s.y1), (0.0, 0.0, 1.0, 1.0));
        assert!(!bad.is_active());

        let tiny = CropParams {
            active: true,
            x0: 0.5,
            y0: 0.5,
            x1: 0.5,
            y1: 0.5,
            aspect: CropAspectPreset::Free,
            orientation: CropOrientation::Landscape,
        };
        let rect = compute_crop_rect(101, 79, &tiny, true);
        assert_eq!(rect.width % 2, 0);
        assert_eq!(rect.height % 2, 0);
        assert!(rect.width >= 2 && rect.height >= 2);
        assert!(rect.x + rect.width <= 101 && rect.y + rect.height <= 79);

        let swapped = CropParams {
            active: true,
            x0: 0.8,
            y0: 0.7,
            x1: 0.2,
            y1: 0.1,
            aspect: CropAspectPreset::Free,
            orientation: CropOrientation::Landscape,
        };
        let s_swapped = swapped.sanitized();
        assert!((s_swapped.x0 - 0.2).abs() < 1e-6 && (s_swapped.x1 - 0.8).abs() < 1e-6);
        assert!((s_swapped.y0 - 0.1).abs() < 1e-6 && (s_swapped.y1 - 0.7).abs() < 1e-6);
    }

    #[test]
    fn crop_depth_map_matches_normalized_region() {
        let mut data = Vec::with_capacity(100 * 50);
        for y in 0..50u32 {
            for x in 0..100u32 {
                data.push((x as f32 / 99.0) * 0.5 + (y as f32 / 49.0) * 0.5);
            }
        }
        let dm = DepthMapBuf::new(100, 50, data).unwrap();
        let crop = CropParams {
            active: true,
            x0: 0.2,
            y0: 0.4,
            x1: 0.7,
            y1: 0.9,
            ..CropParams::default()
        };
        let cropped = crop_depth_map(&dm, &crop);
        assert_eq!((cropped.width, cropped.height), (50, 25));
        assert!((cropped.data[0] - dm.data[20 * 100 + 20]).abs() < 1e-6);
        let last_src = dm.data[44 * 100 + 69];
        assert!((cropped.data[cropped.data.len() - 1] - last_src).abs() < 1e-6);
    }

    #[test]
    fn tiled_crop_matches_full_frame_and_lut_bake_ignores_crop() {
        let engine = StudioEngine::new_cpu_only(repo_data_dir()).unwrap();
        let tmp = std::env::temp_dir().join(format!("sf_crop_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let store = UserStore::new(&tmp);

        let w = 160u32;
        let h = 120u32;
        let mut img = ImageBuf::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.set(
                    x,
                    y,
                    [
                        from_f64((x as f64 / w as f64) * 0.8 + 0.05),
                        from_f64((y as f64 / h as f64) * 0.8 + 0.05),
                        from_f64(0.3),
                    ],
                );
            }
        }

        let mut recipe = StudioRecipe::neutral_original();
        recipe.crop = CropParams::centered_for_aspect(
            w,
            h,
            CropAspectPreset::XPan,
            CropOrientation::Landscape,
        );
        let expected_dims = cropped_dimensions(w, h, &recipe.crop, false);
        let full = engine
            .render_image(&img, &recipe, &store, None, Some(ExportBackend::CpuF64))
            .unwrap();
        let tiled = render_image_tiled_with_context(
            &engine,
            &img,
            &recipe,
            &store,
            64,
            16,
            Some(ExportBackend::CpuF64),
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!((full.linear_rec2020.width, full.linear_rec2020.height), expected_dims);
        assert_eq!((tiled.linear_rec2020.width, tiled.linear_rec2020.height), expected_dims);
        assert_eq!(full.linear_rec2020.data, tiled.linear_rec2020.data);

        let mut uncropped = recipe.clone();
        uncropped.crop.active = false;
        let lut_a = tmp.join("crop_a.cube");
        let lut_b = tmp.join("crop_b.cube");
        bake_lumix_lut(&engine, &recipe, &store, LutColorSpace::Srgb, 9, &lut_a).unwrap();
        bake_lumix_lut(&engine, &uncropped, &store, LutColorSpace::Srgb, 9, &lut_b).unwrap();
        assert_eq!(
            std::fs::read_to_string(&lut_a).unwrap(),
            std::fs::read_to_string(&lut_b).unwrap(),
            "LUT baking must ignore crop.active"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rotate_image_and_depth_map_exact_corners_and_crop_commutation() {
        // 5x3 asymmetric image encoding exact source coordinates into (R, G, B).
        let (w, h) = (5u32, 3u32);
        let mut img = ImageBuf::new(w, h);
        let mut dm_data = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                img.set(
                    x,
                    y,
                    [
                        from_f64(x as f64 / 10.0),
                        from_f64(y as f64 / 10.0),
                        from_f64((y * w + x) as f64 / 20.0),
                    ],
                );
                dm_data.push((y * w + x) as f32 / 20.0);
            }
        }
        let dm = DepthMapBuf::new(w, h, dm_data).unwrap();

        let r0 = rotate_image(&img, Rotation90::Deg0);
        assert_eq!(r0.data, img.data);

        // 90° CW: (5x3) -> (3x5), TL(0,0)->TR(2,0), TR(4,0)->BR(2,4), BL(0,2)->TL(0,0), BR(4,2)->BL(0,4)
        let r90 = rotate_image(&img, Rotation90::Deg90);
        assert_eq!((r90.width, r90.height), (3, 5));
        assert_eq!(r90.get(2, 0), img.get(0, 0));
        assert_eq!(r90.get(2, 4), img.get(4, 0));
        assert_eq!(r90.get(0, 0), img.get(0, 2));
        assert_eq!(r90.get(0, 4), img.get(4, 2));

        let r180 = rotate_image(&img, Rotation90::Deg180);
        assert_eq!((r180.width, r180.height), (5, 3));
        assert_eq!(r180.get(4, 2), img.get(0, 0));
        assert_eq!(r180.get(0, 0), img.get(4, 2));

        let r270 = rotate_image(&img, Rotation90::Deg270);
        assert_eq!((r270.width, r270.height), (3, 5));
        assert_eq!(r270.get(0, 4), img.get(0, 0));
        assert_eq!(r270.get(0, 0), img.get(4, 0));
        assert_eq!(r270.get(2, 4), img.get(0, 2));
        assert_eq!(r270.get(2, 0), img.get(4, 2));

        // 4x CW == identity, CW then CCW == identity
        let roundtrip = rotate_image(
            &rotate_image(&rotate_image(&r90, Rotation90::Deg90), Rotation90::Deg90),
            Rotation90::Deg90,
        );
        assert_eq!((roundtrip.width, roundtrip.height), (w, h));
        assert_eq!(roundtrip.data, img.data);
        assert_eq!(rotate_image(&r90, Rotation90::Deg270).data, img.data);

        // Depth map mirrors image rotation exactly
        let dm90 = rotate_depth_map(&dm, Rotation90::Deg90);
        assert_eq!((dm90.width, dm90.height), (3, 5));
        assert_eq!(dm90.data[0 * 3 + 2], dm.data[0]);
        assert_eq!(dm90.data[0 * 3 + 0], dm.data[2 * 5 + 0]);

        let dm270 = rotate_depth_map(&dm, Rotation90::Deg270);
        assert_eq!((dm270.width, dm270.height), (3, 5));
        assert_eq!(dm270.data[4 * 3 + 0], dm.data[0]);
        assert_eq!(dm270.data[0 * 3 + 2], dm.data[2 * 5 + 4]);

        // Crop rotation commutes with image rotation
        let mut big = ImageBuf::new(20, 10);
        for y in 0..10u32 {
            for x in 0..20u32 {
                big.set(
                    x,
                    y,
                    [from_f64(x as f64 / 20.0), from_f64(y as f64 / 10.0), from_f64(0.25)],
                );
            }
        }
        let c = CropParams {
            active: true,
            x0: 0.1,
            y0: 0.2,
            x1: 0.6,
            y1: 0.8,
            aspect: CropAspectPreset::Free,
            orientation: CropOrientation::Landscape,
        };
        let cw_a = rotate_image(&apply_crop(&big, &c), Rotation90::Deg90);
        let cw_b = apply_crop(&rotate_image(&big, Rotation90::Deg90), &c.rotate_cw());
        assert_eq!((cw_a.width, cw_a.height), (cw_b.width, cw_b.height));
        assert_eq!(cw_a.data, cw_b.data);

        let ccw_a = rotate_image(&apply_crop(&big, &c), Rotation90::Deg270);
        let ccw_b = apply_crop(&rotate_image(&big, Rotation90::Deg270), &c.rotate_ccw());
        assert_eq!((ccw_a.width, ccw_a.height), (ccw_b.width, ccw_b.height));
        assert_eq!(ccw_a.data, ccw_b.data);
    }

    #[test]
    fn tiled_rotation_plus_crop_matches_full_frame_and_lut_bake_ignores_rotation() {
        let engine = StudioEngine::new_cpu_only(repo_data_dir()).unwrap();
        let tmp = std::env::temp_dir().join(format!("sf_rot_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let store = UserStore::new(&tmp);

        let w = 160u32;
        let h = 120u32;
        let mut img = ImageBuf::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.set(
                    x,
                    y,
                    [
                        from_f64((x as f64 / w as f64) * 0.8 + 0.05),
                        from_f64((y as f64 / h as f64) * 0.8 + 0.05),
                        from_f64(0.35),
                    ],
                );
            }
        }

        let mut recipe = StudioRecipe::neutral_original();
        recipe.rotation = Rotation90::Deg90;
        let (rw, rh) = recipe.rotation.rotated_dimensions(w, h);
        recipe.crop = CropParams::centered_for_aspect(
            rw,
            rh,
            CropAspectPreset::XPan,
            CropOrientation::Landscape,
        );
        let expected_dims = transformed_dimensions(w, h, recipe.rotation, &recipe.crop, false);
        let full = engine
            .render_image(&img, &recipe, &store, None, Some(ExportBackend::CpuF64))
            .unwrap();
        let tiled = render_image_tiled_with_context(
            &engine,
            &img,
            &recipe,
            &store,
            64,
            16,
            Some(ExportBackend::CpuF64),
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!((full.linear_rec2020.width, full.linear_rec2020.height), expected_dims);
        assert_eq!((tiled.linear_rec2020.width, tiled.linear_rec2020.height), expected_dims);
        assert_eq!(full.linear_rec2020.data, tiled.linear_rec2020.data);

        let mut unrotated = recipe.clone();
        unrotated.rotation = Rotation90::Deg0;
        let lut_a = tmp.join("rot_a.cube");
        let lut_b = tmp.join("rot_b.cube");
        bake_lumix_lut(&engine, &recipe, &store, LutColorSpace::Srgb, 9, &lut_a).unwrap();
        bake_lumix_lut(&engine, &unrotated, &store, LutColorSpace::Srgb, 9, &lut_b).unwrap();
        assert_eq!(
            std::fs::read_to_string(&lut_a).unwrap(),
            std::fs::read_to_string(&lut_b).unwrap(),
            "LUT baking must ignore recipe.rotation"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
