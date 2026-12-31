use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anyhow::{Result, bail};
use spektrafilm_math::image::ImageBuf;

use crate::chromatic_aberration;
use crate::crop;
use crate::double_exposure::{self, DoubleExposureContext};
use crate::engine::{FullFrameCoord, RenderResult, StudioEngine, apply_preconditioning};
use crate::recipe::{ExportBackend, Rotation90, StudioRecipe};
use crate::store::UserStore;
use crate::vintage_bokeh::{self, DepthMapBuf};

/// Compute required spatial overlap padding around each tile so Vintage Bokeh,
/// Chromatic Aberration, and Double Exposure softness/redscale produce zero seams between tiles.
pub fn required_spatial_overlap(recipe: &StudioRecipe, full_long: f32) -> u32 {
    let bokeh_pad = vintage_bokeh::max_bokeh_radius_px(&recipe.vintage_bokeh, full_long);
    let ca_pad = chromatic_aberration::max_ca_padding_px(&recipe.chromatic_aberration, full_long);
    let de_pad = double_exposure::max_double_exposure_padding_px(&recipe.double_exposure, full_long);
    let creative_pad = if recipe.creative_optics.active
        && (recipe.creative_optics.soft_focus_amount > 1e-3
            || recipe.creative_optics.blur_vignette_amount > 1e-3)
    {
        let r = if recipe.creative_optics.soft_focus_radius.is_finite() {
            recipe.creative_optics.soft_focus_radius.clamp(0.002, 0.04)
        } else {
            0.015
        };
        let sigma = (r * full_long).clamp(1.0, 28.0);
        (sigma * 3.0).ceil() as u32
    } else {
        0
    };
    let total = bokeh_pad
        .saturating_add(ca_pad)
        .saturating_add(de_pad)
        .saturating_add(creative_pad);
    if total == 0 {
        0
    } else {
        total.saturating_add(8)
    }
}

/// Backwards-compatible tiled renderer delegating to `render_image_tiled_with_depth` with `None` depth map.
#[allow(clippy::too_many_arguments)]
pub fn render_image_tiled(
    engine: &StudioEngine,
    input_linear_rec2020: &ImageBuf,
    recipe: &StudioRecipe,
    store: &UserStore,
    tile_size: u32,
    overlap: u32,
    force_backend: Option<ExportBackend>,
    cancel: Option<&AtomicBool>,
    progress: Option<&dyn Fn(f32)>,
) -> Result<RenderResult> {
    render_image_tiled_with_depth(
        engine,
        input_linear_rec2020,
        recipe,
        store,
        tile_size,
        overlap,
        force_backend,
        None,
        cancel,
        progress,
    )
}

/// Render an image at 100% full resolution using overlapping spatial tiles when the image exceeds
/// `tile_size`. Preserves full original pixel dimensions while keeping peak GPU/CPU RAM bounded.
///
/// Seam-prevention guarantees:
/// - `film_format_mm` scales proportionally to each tile's long edge so physical `pixel_size_um` matches.
/// - Auto-exposure is measured ONCE on the pre-conditioned full scene (matching `render_image_with_context`).
/// - Dynamic `effective_overlap` accounts for Vintage Bokeh + CA spatial support, and tile origins snap
///   down to 16-pixel multiples so mipmap pyramids stay phase-aligned with full-frame renders.
#[allow(clippy::too_many_arguments)]
pub fn render_image_tiled_with_depth(
    engine: &StudioEngine,
    input_linear_rec2020: &ImageBuf,
    recipe: &StudioRecipe,
    store: &UserStore,
    tile_size: u32,
    overlap: u32,
    force_backend: Option<ExportBackend>,
    depth_map: Option<&DepthMapBuf>,
    cancel: Option<&AtomicBool>,
    progress: Option<&dyn Fn(f32)>,
) -> Result<RenderResult> {
    render_image_tiled_with_context(
        engine,
        input_linear_rec2020,
        recipe,
        store,
        tile_size,
        overlap,
        force_backend,
        depth_map,
        None,
        cancel,
        progress,
    )
}

/// Full-context tiled renderer supporting both an external `DepthMapBuf` and a physically
/// simulated second exposure (`DoubleExposureParams`) with 0-seam full-frame alignment and metering.
#[allow(clippy::too_many_arguments)]
pub fn render_image_tiled_with_context(
    engine: &StudioEngine,
    input_linear_rec2020: &ImageBuf,
    recipe: &StudioRecipe,
    store: &UserStore,
    tile_size: u32,
    overlap: u32,
    force_backend: Option<ExportBackend>,
    depth_map: Option<&DepthMapBuf>,
    second_exposure: Option<&ImageBuf>,
    cancel: Option<&AtomicBool>,
    progress: Option<&dyn Fn(f32)>,
) -> Result<RenderResult> {
    let rot_active = !recipe.rotation.is_identity();
    let crop_active = recipe.crop.is_active();
    let rotated_input_storage =
        rot_active.then(|| crop::rotate_image(input_linear_rec2020, recipe.rotation));
    let rotated_depth_storage = if rot_active {
        depth_map.map(|dm| crop::rotate_depth_map(dm, recipe.rotation))
    } else {
        None
    };
    let post_rot_input = rotated_input_storage.as_ref().unwrap_or(input_linear_rec2020);
    let post_rot_depth = rotated_depth_storage.as_ref().or(depth_map);
    let cropped_input_storage = crop_active.then(|| crop::apply_crop(post_rot_input, &recipe.crop));
    let cropped_depth_storage = if crop_active {
        post_rot_depth.map(|dm| crop::crop_depth_map(dm, &recipe.crop))
    } else {
        None
    };
    let active_input = cropped_input_storage.as_ref().unwrap_or(post_rot_input);
    let active_depth = cropped_depth_storage.as_ref().or(post_rot_depth);
    let mut tile_recipe = recipe.clone();
    tile_recipe.rotation = Rotation90::Deg0;
    tile_recipe.crop.active = false;

    let w = active_input.width;
    let h = active_input.height;

    if tile_recipe.is_pure_passthrough() {
        if let Some(cb) = progress {
            cb(1.0);
        }
        return Ok(RenderResult {
            linear_rec2020: active_input.clone(),
            elapsed_ms: 0,
            backend_used: "original".to_string(),
        });
    }

    if tile_size == 0 || (w <= tile_size && h <= tile_size) {
        if let Some(cb) = progress {
            cb(0.05);
        }
        let de_ctx = second_exposure.map(DoubleExposureContext::new);
        let res = engine.render_image_with_double_exposure(
            active_input,
            &tile_recipe,
            store,
            None,
            force_backend,
            None,
            active_depth,
            de_ctx.as_ref(),
        )?;
        if let Some(cb) = progress {
            cb(1.0);
        }
        return Ok(res);
    }

    let start = Instant::now();

    let rgb_to_xyz = spektrafilm_core::stages::filming::input_colorspace_to_xyz("ITU-R BT.2020");
    let ae_source = if tile_recipe.preconditioning.softening_sigma > 0.05
        || tile_recipe.preconditioning.highlight_headroom > 0.001
    {
        std::borrow::Cow::Owned(apply_preconditioning(
            active_input,
            &tile_recipe.preconditioning,
        ))
    } else {
        std::borrow::Cow::Borrowed(active_input)
    };

    // Measure double-exposure auto-balance AE ONCE on full-res frames so tiles share exact EV gains
    let de_ctx = if tile_recipe.double_exposure.active {
        second_exposure.map(|exp2| {
            let (ae1, ae2) = if tile_recipe.double_exposure.auto_balance_ev {
                let ev1 = spektrafilm_core::stages::filming::measure_autoexposure_ev(
                    &ae_source,
                    &rgb_to_xyz,
                    &tile_recipe.runtime.camera.auto_exposure_method,
                );
                let aligned_full = if exp2.width == w && exp2.height == h
                    && tile_recipe.double_exposure.offset_x.abs() < 1e-4
                    && tile_recipe.double_exposure.offset_y.abs() < 1e-4
                    && (tile_recipe.double_exposure.scale - 1.0).abs() < 1e-4
                    && tile_recipe.double_exposure.rotation_deg.abs() < 1e-4
                {
                    std::borrow::Cow::Borrowed(exp2)
                } else {
                    let scale = (512.0 / w.max(h) as f64).min(1.0);
                    let sw = ((w as f64 * scale).round() as u32).max(1);
                    let sh = ((h as f64 * scale).round() as u32).max(1);
                    std::borrow::Cow::Owned(double_exposure::sample_aligned_exposure2(
                        exp2,
                        FullFrameCoord::full(sw, sh),
                        sw,
                        sh,
                        &tile_recipe.double_exposure,
                    ))
                };
                let ev2 = spektrafilm_core::stages::filming::measure_autoexposure_ev(
                    &aligned_full,
                    &rgb_to_xyz,
                    &tile_recipe.runtime.camera.auto_exposure_method,
                );
                (Some(ev1), Some(ev2))
            } else {
                (None, None)
            };
            DoubleExposureContext {
                second_exposure: exp2,
                precomputed_exp1_ae_ev: ae1,
                precomputed_exp2_ae_ev: ae2,
            }
        })
    } else {
        None
    };

    // Measure auto-exposure ONCE on the pre-conditioned full scene (BEFORE pre-film Light Leaks!)
    // and pass it via `precomputed_ae_ev` so linear pixels are scaled identically to `filming.rs`
    // WITHOUT touching `exposure_compensation_ev` (which enlarger compensation would otherwise invert).
    let film_stage_active = tile_recipe.film_active
        && tile_recipe.mode != crate::recipe::WorkflowMode::LutPlusAnalogOptics;
    let precomputed_ae_ev = if de_ctx.is_some() {
        tile_recipe.runtime.camera.auto_exposure = false;
        None
    } else if film_stage_active && tile_recipe.runtime.camera.auto_exposure {
        let ae_ev = spektrafilm_core::stages::filming::measure_autoexposure_ev(
            &ae_source,
            &rgb_to_xyz,
            &tile_recipe.runtime.camera.auto_exposure_method,
        );
        tile_recipe.runtime.camera.auto_exposure = false;
        Some(ae_ev)
    } else {
        None
    };

    let full_long = w.max(h).max(1) as f32;
    let full_format_mm = tile_recipe.runtime.camera.film_format_mm;

    let raw_req_overlap = overlap.max(required_spatial_overlap(&tile_recipe, full_long));
    let effective_tile = tile_size.max((raw_req_overlap.saturating_mul(3)).min(2560));
    let effective_overlap = raw_req_overlap.min(effective_tile / 2);

    let cols = w.div_ceil(effective_tile);
    let rows = h.div_ceil(effective_tile);
    let total_tiles = (cols * rows).max(1);
    let mut done_tiles = 0u32;
    let mut output = ImageBuf::new(w, h);
    let mut last_backend = String::new();

    for ty in 0..rows {
        for tx in 0..cols {
            if let Some(flag) = cancel {
                if flag.load(Ordering::Relaxed) {
                    bail!("Export vom Benutzer abgebrochen");
                }
            }

            let dst_x0 = tx * effective_tile;
            let dst_y0 = ty * effective_tile;
            let dst_x1 = (dst_x0 + effective_tile).min(w);
            let dst_y1 = (dst_y0 + effective_tile).min(h);

            // Snap tile origins down (and extents up) to 64-px multiples so all 7 bokeh mipmap levels
            // (levels 0..=6, max stride 64 px) stay bit-aligned with full-frame pyramids.
            let src_x0 = dst_x0.saturating_sub(effective_overlap) & !63;
            let src_y0 = dst_y0.saturating_sub(effective_overlap) & !63;
            let src_x1 = ((dst_x1 + effective_overlap + 63) & !63).min(w);
            let src_y1 = ((dst_y1 + effective_overlap + 63) & !63).min(h);

            let tw = src_x1 - src_x0;
            let th = src_y1 - src_y0;

            let tile_in = crop_image(active_input, src_x0, src_y0, tw, th);

            // Preserve exact physical pixel pitch (µm/px) on the cropped tile
            let tile_long = tw.max(th).max(1) as f32;
            tile_recipe.runtime.camera.film_format_mm = full_format_mm * (tile_long / full_long);

            let coord = FullFrameCoord {
                full_width: w,
                full_height: h,
                origin_x: src_x0,
                origin_y: src_y0,
            };

            let Some(tile_res) = engine.render_image_internal(
                &tile_in,
                &tile_recipe,
                store,
                None,
                force_backend,
                Some(coord),
                active_depth,
                de_ctx.as_ref(),
                precomputed_ae_ev,
                cancel,
            )? else {
                bail!("Export vom Benutzer abgebrochen");
            };
            last_backend = tile_res.backend_used;

            // Copy non-overlapping interior into output
            let off_x = dst_x0 - src_x0;
            let off_y = dst_y0 - src_y0;
            let copy_w = (dst_x1 - dst_x0) as usize;
            let copy_h = (dst_y1 - dst_y0) as usize;

            for row in 0..copy_h {
                let src_row_start = (((off_y as usize + row) * (tw as usize)) + off_x as usize) * 3;
                let dst_row_start = (((dst_y0 as usize + row) * (w as usize)) + dst_x0 as usize) * 3;
                let count = copy_w * 3;
                output.data[dst_row_start..dst_row_start + count].copy_from_slice(
                    &tile_res.linear_rec2020.data[src_row_start..src_row_start + count],
                );
            }

            done_tiles += 1;
            if let Some(cb) = progress {
                cb(done_tiles as f32 / total_tiles as f32);
            }
        }
    }

    // Apply whole-frame analog electronic video (VHS-Phys / ntsc-rs + CRT) ONCE post-stitch!
    if recipe.analog_video.is_active() {
        output = crate::analog_video::apply_analog_video_frame(&output, &recipe.analog_video, 0);
    }

    // Apply physical photo-paper frame ONCE on the stitched full-resolution image (never per tile!)
    if recipe.paper_frame.active {
        let overlay = store.spektrafilm_overlay_dir();
        let overlay_opt = overlay.is_dir().then_some(overlay.as_path());
        let paper_base = engine.resolve_paper_base_rec2020(recipe, overlay_opt);
        output = crate::paper_frame::apply_paper_frame(&output, &recipe.paper_frame, paper_base);
    }

    Ok(RenderResult {
        linear_rec2020: output,
        elapsed_ms: start.elapsed().as_millis() as u64,
        backend_used: last_backend,
    })
}

fn crop_image(src: &ImageBuf, x0: u32, y0: u32, w: u32, h: u32) -> ImageBuf {
    let mut out = ImageBuf::new(w, h);
    let src_w = src.width as usize;
    let dst_w = w as usize;
    for row in 0..(h as usize) {
        let src_off = ((y0 as usize + row) * src_w + x0 as usize) * 3;
        let dst_off = row * dst_w * 3;
        let count = dst_w * 3;
        out.data[dst_off..dst_off + count].copy_from_slice(&src.data[src_off..src_off + count]);
    }
    out
}
