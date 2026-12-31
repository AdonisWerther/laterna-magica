use std::path::Path;

use anyhow::{Result, bail};
use spektrafilm_lut::{Lut3D, LutColorSpace, write_lumix_cube};
use spektrafilm_math::colorspace::{
    ADOBE_RGB_TO_XYZ_F64, REC2020_TO_XYZ_F64, SRGB_TO_XYZ_F64, VGAMUT_TO_XYZ_F64,
    XYZ_TO_REC2020_F64, XYZ_TO_SRGB_F64, adobe_rgb_decode, convert_rgb_linear, srgb_decode_f64,
    srgb_encode_f64, vlog_decode,
};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

use crate::engine::StudioEngine;
use crate::recipe::{ExportBackend, StudioRecipe};
use crate::store::UserStore;

/// Bake the color-only transform of `recipe` into a Lumix S9 / LUMIX Lab `.cube` 3D LUT.
/// Automatically disables spatial/stochastic effects (grain, halation, diffusion, blur, auto-exposure).
pub fn bake_lumix_lut(
    engine: &StudioEngine,
    recipe: &StudioRecipe,
    store: &UserStore,
    input_space: LutColorSpace,
    size: usize,
    output: &Path,
) -> Result<()> {
    if !(2..=65).contains(&size) {
        bail!("LUT size must be in 2..=65, got {size}");
    }

    // 1. Build a (size*size) x size identity lattice in red-fastest Adobe .cube order
    let w = (size * size) as u32;
    let h = size as u32;
    let denom = (size - 1) as f64;

    let (src_to_xyz, decode_fn): (&[[f64; 3]; 3], fn(f64) -> f64) = match input_space {
        LutColorSpace::Srgb => (&SRGB_TO_XYZ_F64, srgb_decode_f64),
        LutColorSpace::AdobeRgb => (&ADOBE_RGB_TO_XYZ_F64, adobe_rgb_decode),
        LutColorSpace::VLog => (&VGAMUT_TO_XYZ_F64, vlog_decode),
    };

    let mut strip = ImageBuf::new(w, h);
    for b in 0..size {
        for g in 0..size {
            for r in 0..size {
                let enc = [r as f64 / denom, g as f64 / denom, b as f64 / denom];
                let lin_src = [decode_fn(enc[0]), decode_fn(enc[1]), decode_fn(enc[2])];
                let lin_2020 = convert_rgb_linear(lin_src, src_to_xyz, &XYZ_TO_REC2020_F64);
                let x = (g * size + r) as u32;
                let y = b as u32;
                strip.set(
                    x,
                    y,
                    [
                        from_f64(lin_2020[0].max(0.0)),
                        from_f64(lin_2020[1].max(0.0)),
                        from_f64(lin_2020[2].max(0.0)),
                    ],
                );
            }
        }
    }

    // 2. Strip spatial & stochastic effects so the LUT captures pure color science cleanly
    //    (Note: `reference_grade` stays active intentionally because it is pure pointwise color science.)
    let mut color_only = recipe.clone();
    color_only.runtime.camera.auto_exposure = false;
    color_only.runtime.camera.lens_blur_um = 0.0;
    color_only.runtime.camera.diffusion_filter.active = false;
    color_only.runtime.film_render.grain.active = false;
    color_only.runtime.film_render.halation.active = false;
    color_only.runtime.enlarger.lens_blur = 0.0;
    color_only.runtime.enlarger.diffusion_filter.active = false;
    color_only.runtime.scanner.lens_blur = 0.0;
    color_only.runtime.scanner.unsharp_mask = [0.0, 0.0];
    color_only.preconditioning.softening_sigma = 0.0;
    color_only.scanner_fx.light_noise_amount = 0.0;
    color_only.scanner_fx.shadow_noise_amount = 0.0;
    color_only.vintage_bokeh.active = false;
    color_only.chromatic_aberration.active = false;
    color_only.analog_defects.light_leaks.active = false;
    color_only.analog_defects.scratches.active = false;
    color_only.analog_video.enabled = false;
    color_only.rotation = crate::recipe::Rotation90::Deg0;
    color_only.crop.active = false;
    color_only.paper_frame.active = false;
    color_only.double_exposure.active = false;

    // 3. Evaluate through the exact StudioEngine pipeline on CPU for maximum precision
    let rendered = engine.render_image(
        &strip,
        &color_only,
        store,
        None,
        Some(ExportBackend::CpuF64),
    )?;

    // 4. Encode rendered linear Rec.2020 into display sRGB/Rec.709 [0, 1] table (Lumix S9 display output)
    let mut table = Vec::with_capacity(size * size * size);
    for b in 0..size {
        for g in 0..size {
            for r in 0..size {
                let px = rendered.linear_rec2020.get((g * size + r) as u32, b as u32);
                let lin_2020 = [to_f64(px[0]), to_f64(px[1]), to_f64(px[2])];
                let lin_srgb = convert_rgb_linear(lin_2020, &REC2020_TO_XYZ_F64, &XYZ_TO_SRGB_F64);
                table.push([
                    srgb_encode_f64(lin_srgb[0].clamp(0.0, 1.0)).clamp(0.0, 1.0) as f32,
                    srgb_encode_f64(lin_srgb[1].clamp(0.0, 1.0)).clamp(0.0, 1.0) as f32,
                    srgb_encode_f64(lin_srgb[2].clamp(0.0, 1.0)).clamp(0.0, 1.0) as f32,
                ]);
            }
        }
    }

    let lut = Lut3D {
        title: Some(recipe.name.clone()),
        size,
        domain_min: [0.0, 0.0, 0.0],
        domain_max: [1.0, 1.0, 1.0],
        photostyle: None,
        table,
        is_1d: false,
    };

    write_lumix_cube(&lut, Some(input_space.lumix_photostyle_tag()), output)
}
