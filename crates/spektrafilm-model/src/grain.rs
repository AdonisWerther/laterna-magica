// Stochastic grain generation.
// Poisson-binomial particle model with per-sublayer dye cloud blur,
// lognormal micro-structure clumping, clump blur, and multiplicative acutance USM.

use rayon::prelude::*;
use spektrafilm_gpu::ComputeBackend;
use spektrafilm_math::gaussian;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{Scalar, ZERO, from_f64, to_f64};
use std::time::Instant;

fn stage_timings_enabled() -> bool {
    std::env::var_os("SPEKTRAFILM_STAGE_TIMINGS").is_some()
}

fn print_stage_timing(enabled: bool, stage: &str, start: Instant) {
    if enabled {
        eprintln!("stage {stage}: {} ms", start.elapsed().as_millis());
    }
}

/// Normalize the active `n_sub_layers` crystal-area scales so their mean equals 1.0.
pub fn normalized_sublayer_scales(
    sublayers_active: bool,
    scales: [f64; 3],
    n_sub_layers: u32,
) -> [f64; 3] {
    let n = n_sub_layers.clamp(1, 3) as usize;
    if !sublayers_active || n <= 1 {
        return [1.0, 1.0, 1.0];
    }
    let mut out = [1.0; 3];
    let mut sum = 0.0;
    for i in 0..n {
        let s = if scales[i].is_finite() {
            scales[i].max(0.1)
        } else {
            1.0
        };
        out[i] = s;
        sum += s;
    }
    let mean = sum / n as f64;
    if mean > 1e-6 {
        for v in out.iter_mut().take(n) {
            *v /= mean;
        }
    }
    out
}

/// Apply the Poisson-binomial grain particle model to a single-channel density image.
///
/// Port of Python `layer_particle_model`. Density values flow through in `Scalar`
/// (full f64 precision in `precision-f64` mode); RNG sampling uses f64 directly.
pub fn layer_particle_model(
    density: &[Scalar],
    width: u32,
    height: u32,
    density_max: f64,
    n_particles_per_pixel: f64,
    grain_uniformity: f64,
    seed: u64,
    blur_particle: f32,
) -> Vec<Scalar> {
    let dmax = density_max.max(1e-5);
    let npp = n_particles_per_pixel.max(0.5);
    let od_particle = dmax / npp;
    let gu = grain_uniformity.clamp(0.0, 1.0);

    let n = density.len();
    let mut rng = rand_mt::Mt::new(seed as u32);
    let mut p_arr = Vec::with_capacity(n);
    let mut sat_arr = Vec::with_capacity(n);
    for &d in density.iter() {
        let p = ((d as f64) / dmax).clamp(1e-6, 1.0 - 1e-6);
        let saturation = 1.0 - p * gu * (1.0 - 1e-6);
        p_arr.push(p);
        sat_arr.push(saturation);
    }
    let mut seeds = Vec::with_capacity(n);
    for sat in &sat_arr {
        seeds.push(spektrafilm_math::numpy_rng::rk_poisson(&mut rng, npp / sat));
    }
    let mut grain = vec![ZERO; n];
    for (i, slot) in grain.iter_mut().enumerate() {
        let developed = spektrafilm_math::numpy_rng::rk_binomial(&mut rng, seeds[i], p_arr[i]);
        *slot = from_f64((developed as f64) * od_particle * sat_arr[i]);
    }

    if blur_particle > 0.05 {
        // Match Darktable / upstream Spektrafilm: `sigma = blur_dye_clouds_um * sqrt(od_particle)`.
        // Scales naturally with 1 / film_format_mm so 8mm/16mm dye clouds swell organically.
        let sigma = (blur_particle as f64 * od_particle.sqrt()) as f32;
        if sigma > 0.15 {
            grain = gaussian::gaussian_blur_channel(&grain, width, height, sigma);
        }
    }

    grain
}

#[inline]
fn splitmix32(mut x: u32) -> u32 {
    x = (x ^ (x >> 16)).wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
    x ^ (x >> 16)
}

#[inline]
fn hash2_normal(ix: i32, iy: i32, seed: u32) -> f64 {
    let hx = splitmix32((ix as u32).wrapping_mul(374_761_393) ^ (iy as u32).wrapping_mul(668_265_263) ^ seed);
    let hy = splitmix32(hx ^ 0x9e37_79b9);
    let u1 = ((hx as f64) * (1.0 / 4_294_967_296.0)).max(1e-7);
    let u2 = (hy as f64) * (1.0 / 4_294_967_296.0);
    (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
}

/// Apply smooth lognormal micro-structure clumping (mean 1.0) matching `grain.wgsl`.
fn apply_micro_structure_channel(
    plane: &mut [Scalar],
    width: u32,
    height: u32,
    strength: f32,
    cell_px: f32,
    seed: u32,
) {
    if strength <= 0.001 || cell_px < 0.5 {
        return;
    }
    let sig = (strength as f64 * 0.08).clamp(0.0, 0.25);
    let sig2 = (1.0 + sig * sig).ln();
    let s = sig2.sqrt();
    let cell = (cell_px as f64).max(1.0);
    let w = width as usize;
    let h = height as usize;
    for y in 0..h {
        let gy = y as f64 / cell;
        let y0 = gy.floor() as i32;
        let fy = gy - y0 as f64;
        let sy = fy * fy * (3.0 - 2.0 * fy);
        let row_off = y * w;
        for x in 0..w {
            let gx = x as f64 / cell;
            let x0 = gx.floor() as i32;
            let fx = gx - x0 as f64;
            let sx = fx * fx * (3.0 - 2.0 * fx);
            let n00 = hash2_normal(x0, y0, seed);
            let n10 = hash2_normal(x0 + 1, y0, seed);
            let n01 = hash2_normal(x0, y0 + 1, seed);
            let n11 = hash2_normal(x0 + 1, y0 + 1, seed);
            let top = n00 + (n10 - n00) * sx;
            let bot = n01 + (n11 - n01) * sx;
            let z = top + (bot - top) * sy;
            let clump = (z * s - 0.5 * sig2).clamp(-0.5, 0.5).exp();
            plane[row_off + x] = from_f64((to_f64(plane[row_off + x]) * clump).max(0.0));
        }
    }
}

/// Apply Darktable / upstream Spektrafilm multiplicative acutance USM on absolute density
/// `(D + density_min)`, matching `grain_mult_usm.wgsl`.
pub fn apply_multiplicative_usm(
    density: &ImageBuf,
    density_min: [f64; 3],
    sigma: f32,
    amount: f32,
    backend: &dyn ComputeBackend,
) -> ImageBuf {
    if sigma <= 0.1 || amount <= 0.01 {
        return density.clone();
    }
    let blurred = backend.gaussian_blur(density, sigma);
    let amt = amount as f64;
    let mut out = density.clone();
    out.data
        .par_chunks_exact_mut(3)
        .zip(blurred.data.par_chunks_exact(3))
        .for_each(|(dst, bl)| {
            for c in 0..3 {
                let floor_d = density_min[c].max(0.02);
                let d_abs = (to_f64(dst[c]) + floor_d).max(0.01);
                let b_abs = (to_f64(bl[c]) + floor_d).max(0.01);
                let ratio = (d_abs / b_abs).clamp(0.35, 2.8);
                let sharpened = d_abs * ratio.powf(amt) - floor_d;
                dst[c] = from_f64(sharpened.max(0.0));
            }
        });
    out
}

/// Apply grain to a CMY density image (backwards-compatible wrapper).
#[allow(clippy::too_many_arguments)]
pub fn apply_grain_to_density(
    density_cmy: &ImageBuf,
    pixel_size_um: f32,
    agx_particle_area_um2: f64,
    agx_particle_scale: [f64; 3],
    density_min: [f64; 3],
    density_max_curves: [f64; 3],
    grain_uniformity: [f64; 3],
    grain_blur: f32,
    n_sub_layers: u32,
    monochrome: bool,
    backend: &dyn ComputeBackend,
) -> ImageBuf {
    apply_grain_to_density_full(
        density_cmy,
        pixel_size_um,
        agx_particle_area_um2,
        agx_particle_scale,
        false,
        [1.0, 1.0, 1.0],
        density_min,
        density_max_curves,
        grain_uniformity,
        grain_blur,
        0.0,
        [0.0, 30.0],
        [0.0, 0.0],
        n_sub_layers,
        monochrome,
        0,
        backend,
    )
}

/// Full physical Spektrafilm / Darktable emulsion grain pass:
/// per-sublayer Poisson-binomial particle sampling + per-sublayer dye-cloud blur
/// (`blur_dye_clouds_um * sqrt(od_particle)`) + organic micro-structure clumping +
/// combined clump blur + multiplicative acutance unsharp mask.
#[allow(clippy::too_many_arguments)]
pub fn apply_grain_to_density_full(
    density_cmy: &ImageBuf,
    pixel_size_um: f32,
    agx_particle_area_um2: f64,
    agx_particle_scale: [f64; 3],
    sublayers_active: bool,
    agx_particle_scale_layers: [f64; 3],
    density_min: [f64; 3],
    density_max_curves: [f64; 3],
    grain_uniformity: [f64; 3],
    grain_blur: f32,
    blur_dye_clouds_um: f32,
    micro_structure: [f32; 2],
    mult_usm: [f32; 2],
    n_sub_layers: u32,
    monochrome: bool,
    base_seed: u32,
    backend: &dyn ComputeBackend,
) -> ImageBuf {
    let stage_timings = stage_timings_enabled();
    let w = density_cmy.width;
    let h = density_cmy.height;
    let pix_um = pixel_size_um.max(1e-3);
    let pixel_area = (pix_um as f64) * (pix_um as f64);
    let n_sub = n_sub_layers.clamp(1, 3);
    let sl_scales = normalized_sublayer_scales(sublayers_active, agx_particle_scale_layers, n_sub);
    let micro_strength = micro_structure[0].clamp(0.0, 1.0);
    let micro_cell_px = if micro_structure[1] > 0.0 {
        micro_structure[1] / pix_um
    } else {
        0.0
    };
    let density_max: [f64; 3] = [
        density_max_curves[0] + density_min[0],
        density_max_curves[1] + density_min[1],
        density_max_curves[2] + density_min[2],
    ];

    let channels: Vec<(usize, Vec<Scalar>)> = (0..3)
        .into_par_iter()
        .map(|ch| {
            let t_ch = Instant::now();
            let particle_area = (agx_particle_area_um2 * agx_particle_scale[ch]).max(1e-6);
            let mut base_n_particles = pixel_area / particle_area;
            if n_sub > 1 {
                base_n_particles /= n_sub as f64;
            }

            let dmin_s = from_f64(density_min[ch]);
            let density_ch: Vec<Scalar> =
                density_cmy.pixels().map(|px| px[ch] + dmin_s).collect();

            let mut grain_sum = vec![ZERO; density_ch.len()];

            for sl in 0..n_sub {
                let npp_sl = (base_n_particles / sl_scales[sl as usize]).max(0.5);
                let seed_ch = if monochrome { 0 } else { ch as u64 };
                let seed = (base_seed as u64) + seed_ch + (sl as u64) * 10;
                let g = layer_particle_model(
                    &density_ch,
                    w,
                    h,
                    density_max[ch],
                    npp_sl,
                    grain_uniformity[ch],
                    seed,
                    blur_dye_clouds_um,
                );
                for (s, &v) in grain_sum.iter_mut().zip(g.iter()) {
                    *s += v;
                }
            }

            let scale = from_f64(1.0 / n_sub as f64);
            for v in &mut grain_sum {
                *v *= scale;
            }

            if micro_strength > 0.001 && micro_cell_px >= 0.5 {
                let m_seed = base_seed.wrapping_add(if monochrome { 101 } else { ch as u32 + 101 });
                apply_micro_structure_channel(
                    &mut grain_sum,
                    w,
                    h,
                    micro_strength,
                    micro_cell_px,
                    m_seed,
                );
            }

            for v in &mut grain_sum {
                *v = (*v - dmin_s).max(ZERO);
            }

            print_stage_timing(stage_timings, "grain.channel_total", t_ch);
            (ch, grain_sum)
        })
        .collect();

    let mut out = ImageBuf::new(w, h);
    for (ch, grain_sum) in channels {
        out.write_channel(ch, &grain_sum);
    }

    // Combined clump blur on the absolute grained density (image detail + grain together).
    let blurred = if grain_blur > 0.25 {
        let t = Instant::now();
        let b = backend.gaussian_blur(&out, grain_blur);
        print_stage_timing(stage_timings, "grain.final_blur", t);
        out = b;
        true
    } else {
        blur_dye_clouds_um > 0.05
    };

    // Multiplicative acutance USM paired with the blur above.
    if blurred && mult_usm[0] > 0.1 && mult_usm[1] > 0.01 {
        let t = Instant::now();
        out = apply_multiplicative_usm(&out, density_min, mult_usm[0], mult_usm[1], backend);
        print_stage_timing(stage_timings, "grain.mult_usm", t);
    }

    out
}
