use rayon::prelude::*;
use spektrafilm_gpu::ComputeBackend;
use spektrafilm_lut::Lut3D;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_model::{diffusion, grain};

use crate::engine::apply_lut_to_linear_rec2020;
use crate::recipe::StudioRecipe;

/// Mode 3 (*Lumix LUT + Analog-Optik*):
/// 1. Linear pre-LUT optics (camera exposure EV, lens blur, physical halation, Black Pro Mist diffusion).
/// 2. User's Lumix LUT applied in its declared color space with adjustable strength.
/// 3. Color-preserving physical Spektrafilm grain (zero-centered optical density delta so LUT colors stay exact).
pub fn render_lut_plus_analog_optics(
    input_linear_rec2020: &ImageBuf,
    recipe: &StudioRecipe,
    lut: Option<&Lut3D>,
    backend: &dyn ComputeBackend,
) -> ImageBuf {
    let mut img = input_linear_rec2020.clone();

    // Physical pixel pitch derived from film format (default 35mm = 36mm wide sensor/frame)
    let long_px = img.width.max(img.height).max(1) as f32;
    let film_mm = recipe.runtime.camera.film_format_mm.max(8.0);
    let pixel_size_um = (film_mm * 1000.0) / long_px;

    // Optional exposure EV shift in linear scene light
    let ev = recipe.runtime.camera.exposure_compensation_ev;
    if ev.abs() > 1e-4 {
        let gain = 2.0_f64.powf(ev as f64);
        img.data.par_iter_mut().for_each(|v| {
            *v = from_f64((to_f64(*v) * gain).max(0.0));
        });
    }

    // Optional camera lens blur
    if recipe.runtime.camera.lens_blur_um > 0.05 {
        img = diffusion::apply_gaussian_blur_um(
            &img,
            recipe.runtime.camera.lens_blur_um,
            pixel_size_um,
            backend,
        );
    }

    // Linear pre-LUT Black Pro Mist / optical diffusion
    if recipe.runtime.camera.diffusion_filter.active
        && recipe.runtime.camera.diffusion_filter.strength > 0.0
    {
        let df = recipe.runtime.camera.diffusion_filter.to_model();
        img = diffusion::apply_diffusion_filter_blur(&img, &df, pixel_size_um as f64, backend);
    }

    // Linear pre-LUT physical film halation & scatter
    let hal = &recipe.runtime.film_render.halation;
    if hal.active && (hal.halation_amount > 0.0 || hal.scatter_amount > 0.0) {
        img = diffusion::apply_halation_um(
            &img,
            pixel_size_um,
            hal.scatter_amount,
            hal.scatter_spatial_scale,
            hal.scatter_core_um,
            hal.scatter_tail_um,
            hal.scatter_tail_weight,
            hal.halation_amount,
            hal.halation_spatial_scale,
            hal.halation_strength,
            hal.halation_first_sigma_um,
            hal.halation_n_bounces,
            hal.halation_bounce_decay,
            hal.halation_renormalize,
            backend,
        );
    }

    // Apply user's Lumix LUT in its native color space
    if let Some(lut) = lut {
        img = apply_lut_to_linear_rec2020(&img, lut, recipe.lut.input_space, recipe.lut.strength);
    }

    // Post-LUT color-preserving physical Spektrafilm grain
    let gr = &recipe.runtime.film_render.grain;
    if gr.active && gr.agx_particle_area_um2 > 0.0 {
        img = apply_color_preserving_spektrafilm_grain(&img, pixel_size_um, gr, backend);
    }

    img
}

/// Run `spektrafilm_model::grain::apply_grain_to_density` through a neutral synthetic optical-density
/// round-trip and subtract any tiny per-channel mean density bias so the LUT's color balance stays 100% intact.
fn apply_color_preserving_spektrafilm_grain(
    linear_img: &ImageBuf,
    pixel_size_um: f32,
    gr: &spektrafilm_core::params::GrainParams,
    backend: &dyn ComputeBackend,
) -> ImageBuf {
    const D_MAX: f64 = 3.0;
    const FLOOR: f64 = 1e-3;

    // 1. Map linear RGB -> neutral optical density D = -log10(clamp(x, 1e-3, 1.0)) in [0, 3]
    let mut density = ImageBuf::new(linear_img.width, linear_img.height);
    density
        .data
        .par_iter_mut()
        .zip(linear_img.data.par_iter())
        .for_each(|(d, &x)| {
            let clamped = to_f64(x).clamp(FLOOR, 1.0);
            *d = from_f64((-clamped.log10()).clamp(0.0, D_MAX));
        });

    // 2. Run authentic Spektrafilm Poisson-binomial dye-cloud particle model
    let grained_density = grain::apply_grain_to_density(
        &density,
        pixel_size_um,
        gr.agx_particle_area_um2,
        gr.agx_particle_scale,
        [0.0, 0.0, 0.0],
        [D_MAX, D_MAX, D_MAX],
        gr.uniformity,
        gr.blur,
        gr.n_sub_layers.max(1),
        gr.monochrome,
        backend,
    );

    // 3. Measure per-channel mean density shift so we re-center to 0.0 (color-preserving!)
    let n = linear_img.pixel_count().max(1) as f64;
    let mut mean_delta = [0.0_f64; 3];
    for (orig_px, gr_px) in density.pixels().zip(grained_density.pixels()) {
        for c in 0..3 {
            mean_delta[c] += (to_f64(gr_px[c]) - to_f64(orig_px[c])) / n;
        }
    }

    // 4. Apply zero-centered optical-density fluctuation multiplicatively in linear light: x' = x * 10^(-delta_D)
    let mut out = linear_img.clone();
    out.par_pixels_mut()
        .zip(density.par_pixels())
        .zip(grained_density.par_pixels())
        .for_each(|((px, orig_d), gr_d)| {
            for c in 0..3 {
                let delta_d = (to_f64(gr_d[c]) - to_f64(orig_d[c])) - mean_delta[c];
                let scale = 10.0_f64.powf(-delta_d);
                px[c] = from_f64((to_f64(px[c]) * scale).clamp(0.0, 2.0));
            }
        });
    out
}
