use rayon::prelude::*;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

use crate::recipe::ScannerFxParams;

/// Apply deterministic, physically motivated scanner photonic shot noise + shadow CCD/PMT read noise
/// in linear `ITU-R BT.2020` space.
///
/// Uses a fast coordinate-hashed Box-Muller Gaussian generator so tiled full-resolution rendering
/// produces bit-identical noise regardless of tile boundaries!
pub fn apply_scanner_light_noise_in_place(
    img: &mut ImageBuf,
    fx: &ScannerFxParams,
    origin_x: u32,
    origin_y: u32,
) {
    let light_amt = fx.light_noise_amount.clamp(0.0, 1.0) as f64;
    let shadow_amt = fx.shadow_noise_amount.clamp(0.0, 1.0) as f64;
    if light_amt <= 1e-5 && shadow_amt <= 1e-5 {
        return;
    }

    let chroma = fx.chroma_noise_ratio.clamp(0.0, 1.0) as f64;
    let seed = fx.seed;
    let w = img.width as usize;

    // Physical calibration: at light_amt=1.0, mid-gray (0.18) gets ~0.045 linear std (clearly visible
    // organic scanner photon noise without destroying tonal structure); shadow read noise adds
    // low-density sensor floor grain in deep shadows (0.015 linear std at shadow_amt=1.0).
    let photon_scale = light_amt * 0.065;
    let read_scale = shadow_amt * 0.018;

    img.data
        .par_chunks_exact_mut(3)
        .enumerate()
        .for_each(|(idx, px)| {
            let x = (idx % w) as u32 + origin_x;
            let y = (idx / w) as u32 + origin_y;

            let n_luma = hash_gaussian(x, y, 0, seed);
            let n_rgb = [
                hash_gaussian(x, y, 1, seed),
                hash_gaussian(x, y, 2, seed),
                hash_gaussian(x, y, 3, seed),
            ];

            for c in 0..3 {
                let v = to_f64(px[c]).max(0.0);
                // Mix correlated luminance scanner noise with independent per-channel sensor noise
                let n = (1.0 - chroma) * n_luma + chroma * n_rgb[c];
                // Photon shot noise scales with sqrt(signal); shadow read noise peaks in dark dense areas
                let shadow_weight = (-v * 6.0).exp();
                let sigma = photon_scale * (v + 0.02).sqrt() + read_scale * (0.25 + 0.75 * shadow_weight);
                let noisy = (v + n * sigma).clamp(0.0, 2.0);
                px[c] = from_f64(noisy);
            }
        });
}

pub fn apply_scanner_light_noise(
    img: &ImageBuf,
    fx: &ScannerFxParams,
    origin_x: u32,
    origin_y: u32,
) -> ImageBuf {
    let mut out = img.clone();
    apply_scanner_light_noise_in_place(&mut out, fx, origin_x, origin_y);
    out
}

/// SplitMix64 coordinate hash -> uniform (0, 1) -> Box-Muller standard normal N(0, 1).
#[inline]
fn hash_gaussian(x: u32, y: u32, ch: u32, seed: u64) -> f64 {
    let key = ((x as u64) << 32) ^ (y as u64) ^ ((ch as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)) ^ seed;
    let h1 = splitmix64(key);
    let h2 = splitmix64(h1 ^ 0xBF58_476D_1CE4_E5B9);
    // Map to (1e-12, 1.0 - 1e-12)
    let u1 = ((h1 >> 11) as f64 * (1.0 / ((1u64 << 53) as f64))).clamp(1e-12, 1.0 - 1e-12);
    let u2 = (h2 >> 11) as f64 * (1.0 / ((1u64 << 53) as f64));
    (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}
