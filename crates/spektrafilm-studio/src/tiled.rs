use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anyhow::{Result, bail};
use spektrafilm_math::image::ImageBuf;

use crate::engine::{RenderResult, StudioEngine};
use crate::recipe::{ExportBackend, StudioRecipe};
use crate::store::UserStore;

/// Render an image at 100% full resolution using overlapping spatial tiles when the image exceeds
/// `tile_size`. Preserves full original pixel dimensions while keeping peak GPU/CPU RAM bounded
/// (essential for high-megapixel Android exports and large Windows panoramas).
///
/// Note on auto-exposure & film format scaling:
/// - `film_format_mm` is scaled proportionally to each tile's long edge relative to the full image's
///   long edge so physical `pixel_size_um` stays identical between full-frame and tiled rendering!
/// - Auto-exposure is measured once on the full image before tiling and folded into
///   `exposure_compensation_ev` with `auto_exposure = false` per tile, preventing tile brightness seams!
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
    let w = input_linear_rec2020.width;
    let h = input_linear_rec2020.height;

    // Small enough to render in one shot without tiling overhead
    if tile_size == 0 || (w <= tile_size && h <= tile_size) {
        if let Some(cb) = progress {
            cb(0.05);
        }
        let res = engine.render_image(input_linear_rec2020, recipe, store, None, force_backend)?;
        if let Some(cb) = progress {
            cb(1.0);
        }
        return Ok(res);
    }

    let start = Instant::now();
    let mut tile_recipe = recipe.clone();

    // Measure auto-exposure ONCE on the whole image so adjacent tiles share identical exposure!
    if tile_recipe.runtime.camera.auto_exposure {
        let rgb_to_xyz = spektrafilm_core::stages::filming::input_colorspace_to_xyz("ITU-R BT.2020");
        let ae_ev = spektrafilm_core::stages::filming::measure_autoexposure_ev(
            input_linear_rec2020,
            &rgb_to_xyz,
            &tile_recipe.runtime.camera.auto_exposure_method,
        );
        tile_recipe.runtime.camera.exposure_compensation_ev += ae_ev;
        tile_recipe.runtime.camera.auto_exposure = false;
    }

    let full_long = w.max(h).max(1) as f32;
    let full_format_mm = tile_recipe.runtime.camera.film_format_mm;

    let cols = w.div_ceil(tile_size);
    let rows = h.div_ceil(tile_size);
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

            let dst_x0 = tx * tile_size;
            let dst_y0 = ty * tile_size;
            let dst_x1 = (dst_x0 + tile_size).min(w);
            let dst_y1 = (dst_y0 + tile_size).min(h);

            let src_x0 = dst_x0.saturating_sub(overlap);
            let src_y0 = dst_y0.saturating_sub(overlap);
            let src_x1 = (dst_x1 + overlap).min(w);
            let src_y1 = (dst_y1 + overlap).min(h);

            let tw = src_x1 - src_x0;
            let th = src_y1 - src_y0;

            let tile_in = crop_image(input_linear_rec2020, src_x0, src_y0, tw, th);

            // Preserve exact physical pixel pitch (µm/px) on the cropped tile
            let tile_long = tw.max(th).max(1) as f32;
            tile_recipe.runtime.camera.film_format_mm = full_format_mm * (tile_long / full_long);

            let tile_res = engine.render_image_with_origin(
                &tile_in,
                &tile_recipe,
                store,
                None,
                force_backend,
                src_x0,
                src_y0,
            )?;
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
                output.data[dst_row_start..dst_row_start + count]
                    .copy_from_slice(&tile_res.linear_rec2020.data[src_row_start..src_row_start + count]);
            }

            done_tiles += 1;
            if let Some(cb) = progress {
                cb(done_tiles as f32 / total_tiles as f32);
            }
        }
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
