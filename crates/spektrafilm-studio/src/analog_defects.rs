//! Physical Analog Defects in linear `ITU-R BT.2020` space:
//! - Pre-film `apply_light_leaks`: organic 4-octave FBM spectral camera back-door/hinge/sprocket
//!   light leaks injected additively BEFORE film development so Spektrafilm's H&D shoulder and
//!   halation shape them authentically.
//! - Post-film `apply_scratches_and_dust`: deterministic global-coordinate procedural vertical
//!   transport scratches, curved micro-scratches, irregular dust specks, and lint/hair fibers
//!   indexed in a 32x32 spatial grid for O(1)/px performance and zero tile seams.

use rayon::prelude::*;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

use crate::engine::FullFrameCoord;
use crate::recipe::{
    AnalogTextureParams, CreativeOpticsParams, DarkroomToningParams, DefectPolarity,
    LightLeakEdge, LightLeakMotionMode, LightLeakParams, LightLeakStyle, ScratchDustParams,
};

// ============================================================================
// Deterministic RNG & 2D FBM helpers
// ============================================================================

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

struct DetRng(u64);

impl DetRng {
    fn new(seed: u64) -> Self {
        Self(splitmix64(seed ^ 0xA5A5_5A5A_1357_2468))
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.0 = splitmix64(self.0);
        self.0
    }

    #[inline]
    fn f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) * (1.0 / ((1u32 << 24) as f32))
    }

    #[inline]
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }
}

#[inline]
fn hash_grid_2d(ix: i32, iy: i32, seed: u64) -> f32 {
    let key = ((ix as u32 as u64) << 32)
        ^ (iy as u32 as u64)
        ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let h = splitmix64(key);
    ((h >> 40) as f32) * (1.0 / ((1u32 << 24) as f32))
}

#[inline]
fn value_noise_2d(x: f32, y: f32, seed: u64) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);

    let a = hash_grid_2d(ix, iy, seed);
    let b = hash_grid_2d(ix + 1, iy, seed);
    let c = hash_grid_2d(ix, iy + 1, seed);
    let d = hash_grid_2d(ix + 1, iy + 1, seed);
    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}

#[inline]
fn fbm_4oct(x: f32, y: f32, seed: u64) -> f32 {
    let mut amp = 0.52;
    let mut freq = 1.0;
    let mut sum = 0.0;
    let mut norm = 0.0;
    for oct in 0..4u64 {
        sum += amp * value_noise_2d(x * freq, y * freq, seed.wrapping_add(oct * 1013));
        norm += amp;
        freq *= 2.05;
        amp *= 0.5;
    }
    sum / norm
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hash_1d(i: i64, seed: u64) -> f64 {
    let h = splitmix64((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seed);
    ((h >> 40) as f64) * (1.0 / ((1u32 << 24) as f64))
}

#[inline]
fn smooth_noise_1d(x: f64, seed: u64) -> f64 {
    let i0 = x.floor() as i64;
    let f = x - i0 as f64;
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash_1d(i0, seed);
    let b = hash_1d(i0 + 1, seed);
    a + (b - a) * u
}

#[inline]
fn fbm_1d(x: f64, seed: u64) -> f64 {
    0.55 * smooth_noise_1d(x, seed)
        + 0.30 * smooth_noise_1d(x * 2.07, seed ^ 0x91E1_0DA5)
        + 0.15 * smooth_noise_1d(x * 4.13, seed ^ 0x3C6E_F372)
}

#[inline]
fn sanitize_f32(v: f32, default: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        default
    }
}

/// Evaluate a dynamic cinema light leak at `time_secs`, returning a static snapshot with
/// continuous FBM cloud advection (`drift_offset`) and physical envelope modulation.
/// When `motion_mode == LightLeakMotionMode::Static` or inactive, returns `base.clone()`.
pub fn evaluate_light_leak_at_time(base: &LightLeakParams, time_secs: f64) -> LightLeakParams {
    if !base.active || base.motion_mode == LightLeakMotionMode::Static {
        return base.clone();
    }
    let speed = sanitize_f32(base.motion_speed, 1.0, 0.1, 4.0) as f64;
    let amount = sanitize_f32(base.motion_amount, 0.75, 0.0, 1.0) as f64;
    let phase = sanitize_f32(base.motion_phase_sec, 0.0, 0.0, 60.0) as f64;
    let t_in = if time_secs.is_finite() {
        time_secs.max(0.0)
    } else {
        0.0
    };
    let t = (t_in + phase) * speed;
    let seed = base.seed;
    let base_pos = sanitize_f32(base.position, 0.5, 0.0, 1.0) as f64;

    let (int_mul, wid_mul, pos, warm_delta, spread_delta, drift_u, drift_v) = match base.motion_mode
    {
        LightLeakMotionMode::Static => unreachable!(),
        LightLeakMotionMode::DoorSealDrift => {
            let n_int = fbm_1d(t * 0.65, seed ^ 0x101);
            let n_wid = fbm_1d(t * 0.45 + 11.3, seed ^ 0x202);
            let n_pos = fbm_1d(t * 0.35 + 23.7, seed ^ 0x303);
            let n_warm = fbm_1d(t * 0.50 + 37.1, seed ^ 0x404);
            (
                (1.0 + amount * (n_int - 0.5) * 1.45).clamp(0.15, 1.85),
                (1.0 + amount * (n_wid - 0.5) * 0.55).clamp(0.45, 1.85),
                (base_pos + amount * (n_pos - 0.5) * 0.36).clamp(0.0, 1.0),
                amount * (n_warm - 0.5) * 0.45,
                0.0,
                t * 0.55 * (0.4 + 0.6 * amount),
                t * 0.38 * (0.4 + 0.6 * amount),
            )
        }
        LightLeakMotionMode::ReelPulse => {
            let warp = 0.25 * fbm_1d(t * 0.4, seed ^ 0x505);
            let wave = (0.5 - 0.5 * (std::f64::consts::TAU * (t * 1.35 + warp)).cos()).powf(1.6);
            let slow_env = 0.65 + 0.55 * fbm_1d(t * 0.35 + 7.1, seed ^ 0x606);
            (
                ((1.0 - amount) + amount * (0.18 + 1.45 * wave * slow_env)).clamp(0.05, 2.2),
                (1.0 + amount * (wave - 0.35) * 0.55).clamp(0.45, 1.9),
                base_pos,
                amount * (wave - 0.3) * 0.45,
                amount * wave * 0.25,
                t * 0.85 * amount,
                (t * 0.45).sin() * 0.7 * amount,
            )
        }
        LightLeakMotionMode::FilmBurnFlash => {
            let slot_dur = 1.65_f64;
            let cur_slot = (t / slot_dur).floor() as i64;
            let trigger_prob = 0.55 + 0.35 * amount;
            let mut flash = 0.0_f64;
            let mut weight_sum = 0.0_f64;
            let mut pos_sum = 0.0_f64;

            for s in [cur_slot - 1, cur_slot] {
                let s_seed = splitmix64(seed ^ (s as u64).wrapping_mul(0xD1B5_4A32_D192_ED03));
                if hash_1d(s, s_seed ^ 0x710) < trigger_prob {
                    let onset = (s as f64 + 0.05 + 0.60 * hash_1d(s, s_seed ^ 0x720)) * slot_dur;
                    let dt = t - onset;
                    if dt >= 0.0 {
                        let attack = 0.04 + 0.07 * hash_1d(s, s_seed ^ 0x730);
                        let decay = 0.18 + 0.30 * hash_1d(s, s_seed ^ 0x740);
                        let peak_gain = 0.95 + 0.90 * hash_1d(s, s_seed ^ 0x750);
                        let burst_pos = 0.15 + 0.70 * hash_1d(s, s_seed ^ 0x760);
                        let env = if dt < attack {
                            let x = (dt / attack).clamp(0.0, 1.0);
                            x * x * (3.0 - 2.0 * x)
                        } else {
                            (-(dt - attack) / decay).exp()
                        };
                        let val = env * peak_gain;
                        if val > flash {
                            flash = val;
                        }
                        if val > 1e-4 {
                            weight_sum += val;
                            pos_sum += val * burst_pos;
                        }
                    }
                }
            }
            let burst_pos = if weight_sum > 1e-5 {
                pos_sum / weight_sum
            } else {
                base_pos
            };
            let base_floor = (1.0 - amount) * 0.85 + 0.06;
            let pos_blend = (amount * flash.min(1.0) * 0.65).clamp(0.0, 1.0);
            (
                (base_floor + amount * flash * 1.45).clamp(0.04, 2.5),
                (1.0 + amount * (flash * 0.75 - 0.15)).clamp(0.45, 2.0),
                (base_pos * (1.0 - pos_blend) + burst_pos * pos_blend).clamp(0.0, 1.0),
                amount * flash * 0.65,
                amount * flash * 0.45,
                t * 1.45 * (0.3 + 0.7 * amount),
                t * 0.95 * (0.3 + 0.7 * amount),
            )
        }
        LightLeakMotionMode::LightPiping => {
            let n_surge = fbm_1d(t * 1.15, seed ^ 0x909);
            let n_fine = fbm_1d(t * 2.8 + 11.0, seed ^ 0xA0A);
            (
                (1.0 + amount * ((0.7 * n_surge + 0.3 * n_fine - 0.45) * 1.35)).clamp(0.10, 2.2),
                (1.0 + amount * (n_surge - 0.45) * 0.50).clamp(0.45, 1.9),
                (base_pos + t * 0.28 * amount).rem_euclid(1.0),
                amount * (n_fine - 0.5) * 0.35,
                0.0,
                t * 0.45 * amount,
                t * 2.10 * (0.35 + 0.65 * amount),
            )
        }
    };

    let mut out = base.clone();
    out.motion_mode = LightLeakMotionMode::Static;
    out.intensity = (sanitize_f32(base.intensity, 0.55, 0.0, 2.0) * int_mul as f32).clamp(0.0, 2.0);
    out.width = (sanitize_f32(base.width, 0.28, 0.05, 0.85) * wid_mul as f32).clamp(0.05, 0.85);
    out.position = (pos as f32).clamp(0.0, 1.0);
    out.warmth = (sanitize_f32(base.warmth, -0.15, -1.0, 1.0) + warm_delta as f32).clamp(-1.0, 1.0);
    out.flare_spread =
        (sanitize_f32(base.flare_spread, 0.25, 0.0, 1.0) + spread_delta as f32).clamp(0.0, 1.0);
    out.drift_offset = [drift_u as f32, drift_v as f32];
    out
}

// ============================================================================
// 1. Pre-Film Spectral Camera Light Leaks
// ============================================================================

/// Inject additive spectral camera light leaks in-place in linear `ITU-R BT.2020` space BEFORE film exposure.
pub fn apply_light_leaks_in_place(
    img: &mut ImageBuf,
    params: &LightLeakParams,
    coord: FullFrameCoord,
) {
    if !params.active || img.width == 0 || img.height == 0 {
        return;
    }
    if params.motion_mode != LightLeakMotionMode::Static {
        let evaluated = evaluate_light_leak_at_time(params, 0.0);
        apply_light_leaks_in_place(img, &evaluated, coord);
        return;
    }
    let intensity = params.intensity.clamp(0.0, 2.0) as f64;
    if intensity <= 1e-5 {
        return;
    }

    let drift_u = if params.drift_offset[0].is_finite() {
        params.drift_offset[0]
    } else {
        0.0
    };
    let drift_v = if params.drift_offset[1].is_finite() {
        params.drift_offset[1]
    } else {
        0.0
    };

    let w = img.width;
    let h = img.height;
    let full_w = coord.full_width.max(w) as f32;
    let full_h = coord.full_height.max(h) as f32;
    let inv_full_w = 1.0 / full_w;
    let inv_full_h = 1.0 / full_h;

    let pos = params.position.clamp(0.0, 1.0);
    let width = params.width.clamp(0.05, 0.85);
    let warmth = params.warmth.clamp(-1.0, 1.0) as f64;
    let spread = params.flare_spread.clamp(0.0, 1.0) as f64;
    let rough = params.organic_roughness.clamp(0.0, 1.0);
    let seed = params.seed;

    // Spectral transmission color through rear film base (crimson -> fiery amber -> warm gold)
    let core_rgb: [f64; 3] = if warmth < 0.0 {
        let t = (warmth + 1.0).clamp(0.0, 1.0); // 0 = crimson, 1 = amber
        [
            1.0,
            0.07 + 0.27 * t,
            0.012 + 0.028 * t,
        ]
    } else {
        let t = warmth.clamp(0.0, 1.0); // 0 = amber, 1 = warm gold
        [
            1.0,
            0.34 + 0.38 * t,
            0.04 + 0.13 * t,
        ]
    };
    let skirt_rgb: [f64; 3] = [0.95, 0.26 + 0.14 * (warmth * 0.5 + 0.5), 0.18];

    // Seed-derived gentle spatial offset so "Neu würfeln" visibly shifts organic clouds
    let mut srng = DetRng::new(seed ^ 0x4C45_414B);
    let noise_ox = srng.range(0.0, 40.0);
    let noise_oy = srng.range(0.0, 40.0);
    let tilt = srng.range(-0.14, 0.14);

    img.par_rows_mut().enumerate().for_each(|(y, row)| {
        let gy = (y as u32 + coord.origin_y) as f32 + 0.5;
        let v = gy * inv_full_h;

        for x in 0..w {
            let gx = (x as u32 + coord.origin_x) as f32 + 0.5;
            let u = gx * inv_full_w;

            // Multi-octave organic FBM warp (with continuous advection for animated video leaks)
            let n1 = fbm_4oct(u * 3.2 + noise_ox + drift_u, v * 3.2 + noise_oy + drift_v, seed);
            let n2 = fbm_4oct(
                u * 6.5 - noise_oy * 0.5 - drift_v * 0.65,
                v * 6.5 + noise_ox * 0.5 + drift_u * 0.65,
                seed ^ 0x7711,
            );
            let warp = (n1 - 0.5) * 0.24 * rough;
            let cloud = 1.0 - rough * 0.62 + rough * 0.92 * (0.65 * n1 + 0.35 * n2);

            let (dist_edge, along_falloff) = match params.edge {
                LightLeakEdge::Right => {
                    let d = (1.0 - u) + (v - 0.5) * tilt + warp;
                    let along = 1.0 - ((v - pos).abs() / (0.55 + width)).clamp(0.0, 1.0).powf(1.8);
                    (d, 0.35 + 0.65 * along)
                }
                LightLeakEdge::Left => {
                    let d = u + (v - 0.5) * tilt + warp;
                    let along = 1.0 - ((v - pos).abs() / (0.55 + width)).clamp(0.0, 1.0).powf(1.8);
                    (d, 0.35 + 0.65 * along)
                }
                LightLeakEdge::Top => {
                    let d = v + (u - 0.5) * tilt + warp;
                    let along = 1.0 - ((u - pos).abs() / (0.55 + width)).clamp(0.0, 1.0).powf(1.8);
                    (d, 0.35 + 0.65 * along)
                }
                LightLeakEdge::Bottom => {
                    let d = (1.0 - v) + (u - 0.5) * tilt + warp;
                    let along = 1.0 - ((u - pos).abs() / (0.55 + width)).clamp(0.0, 1.0).powf(1.8);
                    (d, 0.35 + 0.65 * along)
                }
                LightLeakEdge::CornerTopLeft => {
                    let d = (u * 0.85 + 0.05 * pos).hypot(v * 0.85) + warp * 0.85;
                    (d, 1.0)
                }
                LightLeakEdge::CornerBottomRight => {
                    let d = ((1.0 - u) * 0.85 + 0.05 * (1.0 - pos)).hypot((1.0 - v) * 0.85) + warp * 0.85;
                    (d, 1.0)
                }
                LightLeakEdge::VerticalHingeBand => {
                    let center_u = pos.clamp(0.04, 0.96) + (v - 0.5) * tilt * 0.45 + warp * 0.45;
                    let d = (u - center_u).abs() * 1.45;
                    let along = 0.72 + 0.28 * (-(v - 0.5).powi(2) * 2.2).exp();
                    (d, along)
                }
                LightLeakEdge::SprocketEdge => {
                    let d_top = v + warp * 0.5;
                    let d_bot = (1.0 - v) - warp * 0.5;
                    let d = d_top.min(d_bot);
                    // 8 periodic 35mm sprocket holes across frame width
                    let wave = (u * std::f32::consts::TAU * 8.0 + pos * 6.28).cos() * 0.5 + 0.5;
                    let sprocket = 0.35 + 0.65 * wave.powf(2.2);
                    (d, sprocket)
                }
            };

            let core_env = (1.0 - smoothstep(0.0, width, dist_edge.max(0.0))).powf(1.65)
                * along_falloff
                * cloud;
            let skirt_env = (1.0 - smoothstep(0.0, (width * 2.1).min(1.15), dist_edge.max(0.0)))
                .powf(2.1)
                * along_falloff
                * (0.55 + 0.45 * n2);

            if core_env <= 1e-5 && skirt_env <= 1e-5 {
                continue;
            }

            let c_amt = (core_env as f64) * intensity * 1.45;
            let s_amt = (skirt_env as f64) * intensity * spread * 0.55;
            let (style_core, style_skirt, style_mul): ([f64; 3], [f64; 3], f64) = match params.style {
                LightLeakStyle::ClassicWarm => (core_rgb, skirt_rgb, 1.0),
                LightLeakStyle::WhiteOverexposure => ([1.0, 0.96, 0.88], [1.0, 0.88, 0.72], 1.25),
                LightLeakStyle::SprocketHoles => {
                    let s_wave = ((u * std::f32::consts::TAU * 8.0 + pos * 6.28).cos() * 0.5 + 0.5)
                        .powf(3.0) as f64;
                    let edge_band = (1.0 - smoothstep(0.0, (width * 0.65).max(0.04), (v.min(1.0 - v)).max(0.0))) as f64;
                    let extra = (0.3 + 0.9 * s_wave) * (0.4 + 0.6 * edge_band);
                    (core_rgb, [1.0, 0.65, 0.25], extra)
                }
                LightLeakStyle::PrismSpectrum => {
                    // 6-band analog spectral prism palette (Crimson -> Coral -> Orange -> Yellow -> Rose -> Cobalt)
                    let diag = ((u * 0.78 + v * 0.42 - pos * 0.4 + warp * 0.4) * 5.2).clamp(0.0, 5.0);
                    const BANDS: [[f64; 3]; 6] = [
                        [0.91, 0.11, 0.31],
                        [0.94, 0.36, 0.27],
                        [0.96, 0.55, 0.22],
                        [0.96, 0.85, 0.38],
                        [0.91, 0.66, 0.75],
                        [0.25, 0.34, 0.85],
                    ];
                    let i0 = (diag.floor() as usize).min(4);
                    let f = (diag - i0 as f32) as f64;
                    let a = BANDS[i0];
                    let b = BANDS[i0 + 1];
                    let spec = [
                        a[0] + (b[0] - a[0]) * f,
                        a[1] + (b[1] - a[1]) * f,
                        a[2] + (b[2] - a[2]) * f,
                    ];
                    (spec, [spec[0] * 0.8 + 0.2, spec[1] * 0.8 + 0.2, spec[2] * 0.8 + 0.2], 0.95)
                }
                LightLeakStyle::SoftHaze => ([0.98, 0.82, 0.68], [0.85, 0.72, 0.78], 0.52),
            };
            let off = (x as usize) * 3;
            for c in 0..3 {
                let raw = to_f64(row[off + c]);
                let v_lin = if raw.is_finite() { raw.clamp(0.0, 1e6) } else { 0.0 };
                let leaked = v_lin
                    + c_amt * style_mul * style_core[c]
                    + s_amt * style_mul * style_skirt[c];
                row[off + c] = from_f64(leaked.max(0.0));
            }
        }
    });
}

/// Apply procedural DxO-inspired physical textures & environmental aging in-place.
/// Seam-free across tiles via `FullFrameCoord` and B&W-safe when `is_bw == true`.
pub fn apply_analog_textures_in_place(
    img: &mut ImageBuf,
    params: &AnalogTextureParams,
    coord: FullFrameCoord,
    is_bw: bool,
) {
    if !params.active || img.width == 0 || img.height == 0 {
        return;
    }
    let water = sanitize_f32(params.water_stains, 0.0, 0.0, 1.0);
    let chem = sanitize_f32(params.chemical_stains, 0.0, 0.0, 1.0);
    let creases = sanitize_f32(params.paper_creases, 0.0, 0.0, 1.0);
    let grain = sanitize_f32(params.paper_grain, 0.0, 0.0, 1.0);
    if water <= 1e-4 && chem <= 1e-4 && creases <= 1e-4 && grain <= 1e-4 {
        return;
    }

    let w = img.width;
    let full_w = coord.full_width.max(w) as f32;
    let full_h = coord.full_height.max(img.height) as f32;
    let aspect = (full_w / full_h.max(1.0)).max(0.1);
    let seed = params.seed;

    // Pre-generate deterministic water droplet ring centers (6 rings)
    let mut rng = DetRng::new(seed ^ 0x5741_5452);
    let rings: [(f32, f32, f32, f32); 6] = std::array::from_fn(|_| {
        (
            rng.range(0.06, 0.94),
            rng.range(0.06, 0.94),
            rng.range(0.035, 0.12),
            rng.range(0.55, 1.0),
        )
    });
    // Pre-generate deterministic paper crease lines (4 angled folds)
    let folds: [(f32, f32, f32, f32); 4] = std::array::from_fn(|_| {
        let ang = rng.range(-1.4, 1.4);
        (rng.range(0.12, 0.88), rng.range(0.12, 0.88), ang.cos(), ang.sin())
    });

    img.par_rows_mut().enumerate().for_each(|(y, row)| {
        let v = ((y as u32 + coord.origin_y) as f32 + 0.5) / full_h;
        for x in 0..w {
            let u = ((x as u32 + coord.origin_x) as f32 + 0.5) / full_w;
            let off = (x as usize) * 3;
            let mut r = to_f64(row[off]);
            let mut g = to_f64(row[off + 1]);
            let mut b = to_f64(row[off + 2]);
            if !r.is_finite() { r = 0.0; }
            if !g.is_finite() { g = 0.0; }
            if !b.is_finite() { b = 0.0; }

            // 1. Dried mineral water droplet rings
            if water > 1e-4 {
                let mut ring_acc = 0.0f32;
                let warp = (fbm_4oct(u * 14.0, v * 14.0, seed ^ 0x331) - 0.5) * 0.015;
                for &(cx, cy, rad, wt) in &rings {
                    let dx = (u - cx) * aspect;
                    let dy = v - cy;
                    let d = (dx * dx + dy * dy).sqrt() + warp;
                    let rim = (-(d - rad).powi(2) / (0.0045_f32 * 0.0045_f32).max(1e-6)).exp();
                    let interior = if d < rad { 0.08 * (1.0 - d / rad) } else { 0.0 };
                    ring_acc += (rim * 0.72 + interior) * wt;
                }
                let boost = 1.0 + (ring_acc * water * 0.24).clamp(0.0, 0.45) as f64;
                r *= boost;
                g *= boost * if is_bw { 1.0 } else { 0.99 };
                b *= boost * if is_bw { 1.0 } else { 0.96 };
            }

            // 2. Chemical development stains / bromide drag streaks
            if chem > 1e-4 {
                let blotch = fbm_4oct(u * 5.2, v * 5.2, seed ^ 0x882);
                let drag = fbm_4oct(u * 2.1, v * 18.0, seed ^ 0x993);
                let stain = ((blotch - 0.48).max(0.0) * 1.45 + (drag - 0.56).max(0.0) * 0.85) * chem;
                let edge_mask = 1.0 - (smoothstep(0.0, 0.35, u.min(1.0 - u)) * smoothstep(0.0, 0.35, v.min(1.0 - v))) * 0.45;
                let amt = (stain * edge_mask * 0.55).clamp(0.0, 0.55) as f64;
                if is_bw {
                    let att = 1.0 - amt * 0.45;
                    r *= att;
                    g *= att;
                    b *= att;
                } else {
                    r *= 1.0 - amt * 0.22;
                    g *= 1.0 - amt * 0.36;
                    b *= 1.0 - amt * 0.50;
                }
            }

            // 3. Crumpled / folded darkroom paper creases
            if creases > 1e-4 {
                let jitter = (fbm_4oct(u * 22.0, v * 22.0, seed ^ 0x44A) - 0.5) * 0.008;
                let mut fold_light = 0.0f32;
                for &(fx, fy, nx, ny) in &folds {
                    let d = ((u - fx) * nx + (v - fy) * ny).abs() + jitter;
                    if d < 0.012 {
                        let line = 1.0 - d / 0.012;
                        fold_light += line * line;
                    }
                }
                let lift = (fold_light * creases * 0.22).clamp(0.0, 0.35) as f64;
                r = r + lift * (1.0 - r * 0.4);
                g = g + lift * (1.0 - g * 0.4);
                b = b + lift * (1.0 - b * 0.4);
            }

            // 4. Fibrous baryta / cotton paper grain & wet-plate edge wear
            if grain > 1e-4 {
                let f1 = value_noise_2d(u * 140.0 * aspect, v * 28.0, seed ^ 0xF1B);
                let f2 = value_noise_2d(u * 28.0 * aspect, v * 140.0, seed ^ 0xF2B);
                let fiber = ((f1 + f2) * 0.5 - 0.5) * 0.20 * grain;
                let ex = u.min(1.0 - u);
                let ey = v.min(1.0 - v);
                let edge_dist = ex.min(ey);
                let wear_n = fbm_4oct(u * 9.0, v * 9.0, seed ^ 0xED6);
                let wet_edge = (1.0 - smoothstep(0.0, 0.08 + 0.05 * wear_n, edge_dist)) * grain * 0.42;
                let mul = (1.0 + fiber - wet_edge).clamp(0.35, 1.25) as f64;
                r *= mul;
                g *= mul * if is_bw { 1.0 } else { 1.0 - wet_edge as f64 * 0.08 };
                b *= mul * if is_bw { 1.0 } else { 1.0 - wet_edge as f64 * 0.16 };
            }

            row[off] = from_f64(r.max(0.0));
            row[off + 1] = from_f64(g.max(0.0));
            row[off + 2] = from_f64(b.max(0.0));
        }
    });
}

/// Apply pointwise darkroom chemical toning / split-toning in-place (`Sepia`, `Selenium`, `Cyanotype`, etc.).
pub fn apply_darkroom_toning_in_place(img: &mut ImageBuf, params: &DarkroomToningParams) {
    if !params.is_effective() || img.width == 0 || img.height == 0 {
        return;
    }
    let s = sanitize_f32(params.strength, 0.65, 0.0, 1.0) as f64;
    let sh = params.shadow_tint.map(|v| sanitize_f32(v, 1.0, 0.1, 2.0) as f64);
    let hi = params.highlight_tint.map(|v| sanitize_f32(v, 1.0, 0.1, 2.0) as f64);

    img.par_pixels_mut().for_each(|px| {
        let r = to_f64(px[0]).max(0.0);
        let g = to_f64(px[1]).max(0.0);
        let b = to_f64(px[2]).max(0.0);
        let luma = (0.2627 * r + 0.6780 * g + 0.0593 * b).clamp(0.0, 1.0);
        let t = luma.powf(0.55);
        let tint = [
            sh[0] + (hi[0] - sh[0]) * t,
            sh[1] + (hi[1] - sh[1]) * t,
            sh[2] + (hi[2] - sh[2]) * t,
        ];
        // Blend monochromatic toned print with original channels by strength
        let tr = (luma * tint[0]).max(0.0);
        let tg = (luma * tint[1]).max(0.0);
        let tb = (luma * tint[2]).max(0.0);
        px[0] = from_f64(r + (tr - r) * s);
        px[1] = from_f64(g + (tg - g) * s);
        px[2] = from_f64(b + (tb - b) * s);
    });
}

/// Apply creative vignetting (dark or frosted bright, off-center), soft-focus Orton/Pro-Mist glow,
/// and Holga/meniscus blur vignetting. Seam-free across tiles via `FullFrameCoord`.
pub fn apply_creative_optics_in_place(
    img: &mut ImageBuf,
    params: &CreativeOpticsParams,
    coord: FullFrameCoord,
) {
    if !params.is_effective() || img.width == 0 || img.height == 0 {
        return;
    }
    let w = img.width;
    let h = img.height;
    let full_w = coord.full_width.max(w) as f32;
    let full_h = coord.full_height.max(h) as f32;
    let full_long = full_w.max(full_h);
    let aspect = full_w / full_h.max(1.0);

    let vig = sanitize_f32(params.vignette_amount, 0.0, -1.0, 1.0);
    let mid = sanitize_f32(params.vignette_midpoint, 0.55, 0.05, 1.0);
    let feather = sanitize_f32(params.vignette_feather, 0.65, 0.08, 1.0);
    let cx = sanitize_f32(params.vignette_center_x, 0.5, 0.0, 1.0);
    let cy = sanitize_f32(params.vignette_center_y, 0.5, 0.0, 1.0);
    let soft = sanitize_f32(params.soft_focus_amount, 0.0, 0.0, 1.0);
    let soft_r = sanitize_f32(params.soft_focus_radius, 0.015, 0.002, 0.04);
    let blur_vig = sanitize_f32(params.blur_vignette_amount, 0.0, 0.0, 1.0);

    // Optional separable Gaussian blur copy for Orton / Pro-Mist soft focus or Holga edge blur
    let blurred_opt = if soft > 1e-3 || blur_vig > 1e-3 {
        let sigma = (soft_r * full_long).clamp(1.0, 28.0);
        Some(spektrafilm_math::gaussian::gaussian_blur(img, sigma))
    } else {
        None
    };

    if let Some(ref blurred) = blurred_opt {
        img.par_rows_mut().enumerate().for_each(|(y, row)| {
            let v = ((y as u32 + coord.origin_y) as f32 + 0.5) / full_h;
            let row_off = y * (w as usize) * 3;
            for x in 0..w {
                let u = ((x as u32 + coord.origin_x) as f32 + 0.5) / full_w;
                let dx = (u - cx) * aspect.max(1.0);
                let dy = (v - cy) * (1.0 / aspect).max(1.0);
                let dist = (dx * dx + dy * dy).sqrt() * 1.414;
                let edge_t = smoothstep(0.28, 1.15, dist);
                let off = (x as usize) * 3;
                for c in 0..3 {
                    let orig = to_f64(row[off + c]).max(0.0);
                    let blr = to_f64(blurred.data[row_off + off + c]).max(0.0);
                    let mut val = orig;
                    if blur_vig > 1e-3 {
                        let k = (edge_t * blur_vig).clamp(0.0, 1.0) as f64;
                        val = val + (blr - val) * k;
                    }
                    if soft > 1e-3 {
                        // Pro-Mist / Orton highlight-weighted screen glow
                        let k = (soft * 0.62) as f64;
                        let screen = 1.0 - (1.0 - val.clamp(0.0, 1.0)) * (1.0 - blr.clamp(0.0, 1.0));
                        val = val * (1.0 - k) + screen.max(val) * k;
                    }
                    row[off + c] = from_f64(val.max(0.0));
                }
            }
        });
    }

    if vig.abs() > 1e-3 {
        let half_f = (feather * 0.55).max(0.06);
        let r0 = (mid - half_f).max(0.0);
        let r1 = (mid + half_f).max(r0 + 0.04);
        img.par_rows_mut().enumerate().for_each(|(y, row)| {
            let v = ((y as u32 + coord.origin_y) as f32 + 0.5) / full_h;
            for x in 0..w {
                let u = ((x as u32 + coord.origin_x) as f32 + 0.5) / full_w;
                let dx = (u - cx) * aspect.max(1.0);
                let dy = (v - cy) * (1.0 / aspect).max(1.0);
                let dist = (dx * dx + dy * dy).sqrt() * 1.414;
                let mask = smoothstep(r0, r1, dist) as f64;
                let off = (x as usize) * 3;
                if vig < 0.0 {
                    let gain = (1.0 + vig as f64 * mask * 0.88).clamp(0.08, 1.0);
                    row[off] = from_f64(to_f64(row[off]).max(0.0) * gain);
                    row[off + 1] = from_f64(to_f64(row[off + 1]).max(0.0) * gain);
                    row[off + 2] = from_f64(to_f64(row[off + 2]).max(0.0) * gain);
                } else {
                    let lift = (vig as f64 * mask * 0.58).clamp(0.0, 0.72);
                    for c in 0..3 {
                        let o = to_f64(row[off + c]).max(0.0);
                        row[off + c] = from_f64(o + lift * (1.0 - o.min(1.0)));
                    }
                }
            }
        });
    }
}

/// Inject additive spectral camera light leaks in linear `ITU-R BT.2020` space BEFORE film exposure.
pub fn apply_light_leaks(
    img: &ImageBuf,
    params: &LightLeakParams,
    coord: FullFrameCoord,
) -> ImageBuf {
    let mut out = img.clone();
    apply_light_leaks_in_place(&mut out, params, coord);
    out
}

// ============================================================================
// 2. Post-Film Procedural Emulsion Scratches, Dust & Hair Fibers (32x32 Grid)
// ============================================================================

const GRID_N: usize = 32;

#[derive(Clone, Copy)]
enum PrimitiveKind {
    /// Nearly vertical film-transport scratch spanning `[v0, v1]`.
    VerticalScratch {
        x0: f32,
        drift: f32,
        jitter_amp: f32,
        jitter_freq: f32,
        phase: f32,
        v0: f32,
        v1: f32,
        dash_freq: f32,
        dash_phase: f32,
        half_w: f32,
    },
    /// Short curved segment (used for micro handling scratches & hair/lint fibers).
    Segment {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        half_w: f32,
        taper: bool,
    },
    /// Irregular multi-lobe dust speck.
    Dust {
        cx: f32,
        cy: f32,
        radius: f32,
        lobe2_amp: f32,
        lobe2_phase: f32,
        lobe3_amp: f32,
        lobe3_phase: f32,
    },
}

#[derive(Clone, Copy)]
struct DefectPrimitive {
    kind: PrimitiveKind,
    color: [f64; 3],
    opacity: f32,
}

struct DefectField {
    primitives: Vec<DefectPrimitive>,
    cells: Vec<Vec<u32>>,
}

impl DefectField {
    fn build(
        params: &ScratchDustParams,
        film_is_positive: bool,
        film_is_bw: bool,
        full_w: f32,
        full_h: f32,
    ) -> Self {
        let mut rng = DetRng::new(params.seed ^ 0x5343_5241);
        let full_long = full_w.max(full_h).max(1.0);
        let aspect = full_w / full_h.max(1.0);
        // Resolution-independent minimum anti-aliased line width in normalized height units
        let px_norm_h = 1.0 / full_h.max(1.0);
        let width_mul = params.scratch_width.clamp(0.25, 2.5);
        let scratch_dens = params.scratch_density.clamp(0.0, 1.0);
        let scratch_int = params.scratch_intensity.clamp(0.0, 1.0);
        let color_share = if film_is_bw {
            0.0
        } else {
            params.emulsion_color_scratches.clamp(0.0, 1.0)
        };
        let dust_dens = params.dust_density.clamp(0.0, 1.0);
        let hair_dens = params.hair_fibers.clamp(0.0, 1.0);

        let mut primitives = Vec::new();
        let mut cells: Vec<Vec<u32>> = vec![Vec::new(); GRID_N * GRID_N];

        let pick_is_dark = |rng: &mut DetRng| -> bool {
            match params.polarity {
                DefectPolarity::Auto => film_is_positive,
                DefectPolarity::Bright => false,
                DefectPolarity::Dark => true,
                DefectPolarity::Mixed => rng.f32() < 0.5,
            }
        };

        let pick_mono_color = |rng: &mut DetRng| -> [f64; 3] {
            if pick_is_dark(rng) {
                [0.006, 0.006, 0.006]
            } else {
                [1.12, 1.12, 1.12]
            }
        };

        let pick_scratch_color = |rng: &mut DetRng| -> [f64; 3] {
            let is_dark = pick_is_dark(rng);
            if color_share > 1e-4 && rng.f32() < color_share {
                if is_dark {
                    // Subtractive dark dye-layer scratches for slide/positive film or Dark polarity
                    match (rng.next_u64() % 3) as u8 {
                        0 => [0.015, 0.16, 0.20], // Deep cyan-shadow gouge
                        1 => [0.22, 0.035, 0.015], // Deep crimson-shadow gouge
                        _ => [0.18, 0.19, 0.02],   // Deep olive-amber gouge
                    }
                } else {
                    // Bright top-emulsion-layer gouges on color negative film
                    match (rng.next_u64() % 3) as u8 {
                        0 => [0.08, 0.86, 0.96], // Cyan (top red/cyan layer damaged)
                        1 => [0.98, 0.22, 0.10], // Red-orange (yellow+magenta layers damaged)
                        _ => [0.88, 0.90, 0.16], // Yellow-green (top yellow layer damaged)
                    }
                }
            } else if is_dark {
                [0.006, 0.006, 0.006]
            } else {
                [1.12, 1.12, 1.12]
            }
        };

        let insert_bbox = |cells: &mut [Vec<u32>], idx: u32, min_u: f32, max_u: f32, min_v: f32, max_v: f32| {
            let x0 = ((min_u * GRID_N as f32).floor() as isize).clamp(0, GRID_N as isize - 1) as usize;
            let x1 = ((max_u * GRID_N as f32).floor() as isize).clamp(0, GRID_N as isize - 1) as usize;
            let y0 = ((min_v * GRID_N as f32).floor() as isize).clamp(0, GRID_N as isize - 1) as usize;
            let y1 = ((max_v * GRID_N as f32).floor() as isize).clamp(0, GRID_N as isize - 1) as usize;
            for cy in y0..=y1 {
                for cx in x0..=x1 {
                    cells[cy * GRID_N + cx].push(idx);
                }
            }
        };

        // 1. Vertical film-transport scratches
        let n_vert = (scratch_dens * 22.0).round() as usize;
        for _ in 0..n_vert {
            let x0 = rng.range(0.02, 0.98);
            let drift = rng.range(-0.012, 0.012);
            let jitter_amp = rng.range(0.0004, 0.0022);
            let jitter_freq = rng.range(4.0, 16.0);
            let phase = rng.range(0.0, std::f32::consts::TAU);
            let v0 = if rng.f32() < 0.55 { 0.0 } else { rng.range(0.0, 0.55) };
            let v1 = if rng.f32() < 0.55 { 1.0 } else { (v0 + rng.range(0.25, 0.75)).min(1.0) };
            let dash_freq = rng.range(3.0, 14.0);
            let dash_phase = rng.range(0.0, std::f32::consts::TAU);
            let half_w_px = (rng.range(0.00028, 0.00080) * full_long * width_mul).max(0.65);
            let half_w = half_w_px / full_w.max(1.0);
            let opacity = rng.range(0.32, 0.88) * scratch_int;
            let color = pick_scratch_color(&mut rng);

            let min_u = (x0 + drift.min(0.0) - jitter_amp - half_w * 2.5).clamp(0.0, 1.0);
            let max_u = (x0 + drift.max(0.0) + jitter_amp + half_w * 2.5).clamp(0.0, 1.0);
            let idx = primitives.len() as u32;
            primitives.push(DefectPrimitive {
                kind: PrimitiveKind::VerticalScratch {
                    x0,
                    drift,
                    jitter_amp,
                    jitter_freq,
                    phase,
                    v0,
                    v1,
                    dash_freq,
                    dash_phase,
                    half_w,
                },
                color,
                opacity,
            });
            insert_bbox(&mut cells, idx, min_u, max_u, v0, v1);
        }

        // 2. Curved micro handling scratches (subdivided quadratic Bezier)
        let n_micro = (scratch_dens * 28.0).round() as usize;
        for _ in 0..n_micro {
            let p0x = rng.range(0.03, 0.97);
            let p0y = rng.range(0.03, 0.97);
            let ang = rng.range(0.0, std::f32::consts::TAU);
            let len = rng.range(0.018, 0.095);
            let p2x = p0x + ang.cos() * len / aspect.max(0.4);
            let p2y = p0y + ang.sin() * len;
            let bend = rng.range(-0.35, 0.35) * len;
            let p1x = 0.5 * (p0x + p2x) - ang.sin() * bend / aspect.max(0.4);
            let p1y = 0.5 * (p0y + p2y) + ang.cos() * bend;
            let half_w_px = (rng.range(0.00025, 0.00065) * full_long * width_mul).max(0.60);
            let half_w = half_w_px * px_norm_h;
            let opacity = rng.range(0.28, 0.78) * scratch_int;
            let color = pick_scratch_color(&mut rng);

            let sub_segs = 5;
            for s in 0..sub_segs {
                let t0 = s as f32 / sub_segs as f32;
                let t1 = (s + 1) as f32 / sub_segs as f32;
                let (ax, ay) = eval_quad(p0x, p0y, p1x, p1y, p2x, p2y, t0);
                let (bx, by) = eval_quad(p0x, p0y, p1x, p1y, p2x, p2y, t1);
                let idx = primitives.len() as u32;
                primitives.push(DefectPrimitive {
                    kind: PrimitiveKind::Segment {
                        x0: ax,
                        y0: ay,
                        x1: bx,
                        y1: by,
                        half_w,
                        taper: s == 0 || s + 1 == sub_segs,
                    },
                    color,
                    opacity,
                });
                let pad_u = half_w * 2.5 / aspect.max(1e-4);
                let pad_v = half_w * 2.5;
                insert_bbox(
                    &mut cells,
                    idx,
                    (ax.min(bx) - pad_u).clamp(0.0, 1.0),
                    (ax.max(bx) + pad_u).clamp(0.0, 1.0),
                    (ay.min(by) - pad_v).clamp(0.0, 1.0),
                    (ay.max(by) + pad_v).clamp(0.0, 1.0),
                );
            }
        }

        // 3. Irregular organic dust specks
        let n_dust = (dust_dens * 180.0).round() as usize;
        for _ in 0..n_dust {
            let cx = rng.range(0.01, 0.99);
            let cy = rng.range(0.01, 0.99);
            let r_px = (rng.range(0.00055, 0.0026) * full_long * (0.65 + 0.35 * width_mul)).max(0.75);
            let radius = r_px * px_norm_h;
            let opacity = rng.range(0.35, 0.92) * (0.45 + 0.55 * scratch_int.max(0.35));
            let color = pick_mono_color(&mut rng);
            let idx = primitives.len() as u32;
            primitives.push(DefectPrimitive {
                kind: PrimitiveKind::Dust {
                    cx,
                    cy,
                    radius,
                    lobe2_amp: rng.range(0.08, 0.28),
                    lobe2_phase: rng.range(0.0, std::f32::consts::TAU),
                    lobe3_amp: rng.range(0.05, 0.22),
                    lobe3_phase: rng.range(0.0, std::f32::consts::TAU),
                },
                color,
                opacity,
            });
            let pad_u = radius * 1.85 / aspect.max(1e-4);
            let pad_v = radius * 1.85;
            insert_bbox(
                &mut cells,
                idx,
                (cx - pad_u).clamp(0.0, 1.0),
                (cx + pad_u).clamp(0.0, 1.0),
                (cy - pad_v).clamp(0.0, 1.0),
                (cy + pad_v).clamp(0.0, 1.0),
            );
        }

        // 4. Curved lint / hair fibers
        let n_hair = (hair_dens * 18.0).round() as usize;
        for _ in 0..n_hair {
            let p0x = rng.range(0.02, 0.98);
            let p0y = rng.range(0.02, 0.98);
            let ang = rng.range(0.0, std::f32::consts::TAU);
            let len = rng.range(0.014, 0.065);
            let p2x = p0x + ang.cos() * len / aspect.max(0.4);
            let p2y = p0y + ang.sin() * len;
            let bend = rng.range(-0.65, 0.65) * len;
            let p1x = 0.5 * (p0x + p2x) - ang.sin() * bend / aspect.max(0.4);
            let p1y = 0.5 * (p0y + p2y) + ang.cos() * bend;
            let half_w_px = (rng.range(0.00032, 0.00068) * full_long * (0.7 + 0.3 * width_mul)).max(0.65);
            let half_w = half_w_px * px_norm_h;
            let opacity = rng.range(0.42, 0.88) * (0.5 + 0.5 * scratch_int.max(0.4));
            let color = pick_mono_color(&mut rng);

            let sub_segs = 6;
            for s in 0..sub_segs {
                let t0 = s as f32 / sub_segs as f32;
                let t1 = (s + 1) as f32 / sub_segs as f32;
                let (ax, ay) = eval_quad(p0x, p0y, p1x, p1y, p2x, p2y, t0);
                let (bx, by) = eval_quad(p0x, p0y, p1x, p1y, p2x, p2y, t1);
                let idx = primitives.len() as u32;
                primitives.push(DefectPrimitive {
                    kind: PrimitiveKind::Segment {
                        x0: ax,
                        y0: ay,
                        x1: bx,
                        y1: by,
                        half_w,
                        taper: s == 0 || s + 1 == sub_segs,
                    },
                    color,
                    opacity,
                });
                let pad_u = half_w * 2.5 / aspect.max(1e-4);
                let pad_v = half_w * 2.5;
                insert_bbox(
                    &mut cells,
                    idx,
                    (ax.min(bx) - pad_u).clamp(0.0, 1.0),
                    (ax.max(bx) + pad_u).clamp(0.0, 1.0),
                    (ay.min(by) - pad_v).clamp(0.0, 1.0),
                    (ay.max(by) + pad_v).clamp(0.0, 1.0),
                );
            }
        }

        Self { primitives, cells }
    }
}

#[inline]
fn eval_quad(x0: f32, y0: f32, x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> (f32, f32) {
    let mt = 1.0 - t;
    let x = mt * mt * x0 + 2.0 * mt * t * x1 + t * t * x2;
    let y = mt * mt * y0 + 2.0 * mt * t * y1 + t * t * y2;
    (x, y)
}

/// Apply procedural film scratches, dust specks, and lint/hair fibers in-place in linear `ITU-R BT.2020` space.
pub fn apply_scratches_and_dust_in_place(
    img: &mut ImageBuf,
    params: &ScratchDustParams,
    film_is_positive: bool,
    film_is_bw: bool,
    coord: FullFrameCoord,
) {
    if !params.active || img.width == 0 || img.height == 0 {
        return;
    }
    if params.scratch_density <= 1e-4
        && params.dust_density <= 1e-4
        && params.hair_fibers <= 1e-4
    {
        return;
    }

    let w = img.width;
    let h = img.height;
    let full_w = coord.full_width.max(w) as f32;
    let full_h = coord.full_height.max(h) as f32;
    let inv_full_w = 1.0 / full_w;
    let inv_full_h = 1.0 / full_h;
    let aspect = full_w / full_h.max(1.0);

    let field = DefectField::build(params, film_is_positive, film_is_bw, full_w, full_h);
    if field.primitives.is_empty() {
        return;
    }

    img.par_rows_mut().enumerate().for_each(|(y, row)| {
        let gy = (y as u32 + coord.origin_y) as f32 + 0.5;
        let v = gy * inv_full_h;
        let cy = ((v * GRID_N as f32).floor() as isize).clamp(0, GRID_N as isize - 1) as usize;

        for x in 0..w {
            let gx = (x as u32 + coord.origin_x) as f32 + 0.5;
            let u = gx * inv_full_w;
            let cx = ((u * GRID_N as f32).floor() as isize).clamp(0, GRID_N as isize - 1) as usize;

            let bucket = &field.cells[cy * GRID_N + cx];
            if bucket.is_empty() {
                continue;
            }

            let off = (x as usize) * 3;
            let sanitize = |v: f64| if v.is_finite() { v.clamp(0.0, 1e6) } else { 0.0 };
            let mut rgb = [
                sanitize(to_f64(row[off])),
                sanitize(to_f64(row[off + 1])),
                sanitize(to_f64(row[off + 2])),
            ];

            for &prim_idx in bucket {
                let prim = &field.primitives[prim_idx as usize];
                let cov = match prim.kind {
                    PrimitiveKind::VerticalScratch {
                        x0,
                        drift,
                        jitter_amp,
                        jitter_freq,
                        phase,
                        v0,
                        v1,
                        dash_freq,
                        dash_phase,
                        half_w,
                    } => {
                        if v < v0 || v > v1 {
                            0.0
                        } else {
                            let sx = x0 + drift * v + (v * jitter_freq + phase).sin() * jitter_amp;
                            let d = (u - sx).abs();
                            if d > half_w * 2.2 {
                                0.0
                            } else {
                                let profile = (-(d / half_w.max(1e-6)).powi(2) * 1.6).exp();
                                let dash = 0.55 + 0.45 * (v * dash_freq + dash_phase).sin();
                                let end_fade = smoothstep(v0, v0 + 0.025, v)
                                    * (1.0 - smoothstep(v1 - 0.025, v1, v));
                                profile * dash * end_fade
                            }
                        }
                    }
                    PrimitiveKind::Segment {
                        x0,
                        y0,
                        x1,
                        y1,
                        half_w,
                        taper,
                    } => {
                        let dx = (x1 - x0) * aspect;
                        let dy = y1 - y0;
                        let px = (u - x0) * aspect;
                        let py = v - y0;
                        let len2 = (dx * dx + dy * dy).max(1e-10);
                        let t = ((px * dx + py * dy) / len2).clamp(0.0, 1.0);
                        let d = (px - dx * t).hypot(py - dy * t);
                        if d > half_w * 2.2 {
                            0.0
                        } else {
                            let profile = (-(d / half_w.max(1e-6)).powi(2) * 1.8).exp();
                            let taper_w = if taper { 0.45 + 0.55 * (t * std::f32::consts::PI).sin() } else { 1.0 };
                            profile * taper_w
                        }
                    }
                    PrimitiveKind::Dust {
                        cx,
                        cy,
                        radius,
                        lobe2_amp,
                        lobe2_phase,
                        lobe3_amp,
                        lobe3_phase,
                    } => {
                        let dx = (u - cx) * aspect;
                        let dy = v - cy;
                        let d = dx.hypot(dy);
                        if d > radius * 1.75 {
                            0.0
                        } else {
                            let ang = dy.atan2(dx);
                            let mod_r = radius
                                * (1.0
                                    + lobe2_amp * (2.0 * ang + lobe2_phase).cos()
                                    + lobe3_amp * (3.0 * ang + lobe3_phase).cos());
                            1.0 - smoothstep(mod_r * 0.55, mod_r * 1.15, d)
                        }
                    }
                };

                let alpha = (cov * prim.opacity).clamp(0.0, 0.94) as f64;
                if alpha > 1e-4 {
                    for c in 0..3 {
                        rgb[c] = rgb[c] * (1.0 - alpha) + prim.color[c] * alpha;
                    }
                }
            }

            row[off] = from_f64(rgb[0].max(0.0));
            row[off + 1] = from_f64(rgb[1].max(0.0));
            row[off + 2] = from_f64(rgb[2].max(0.0));
        }
    });
}

/// Apply procedural film scratches, dust specks, and lint/hair fibers in linear `ITU-R BT.2020` space.
pub fn apply_scratches_and_dust(
    img: &ImageBuf,
    params: &ScratchDustParams,
    film_is_positive: bool,
    film_is_bw: bool,
    coord: FullFrameCoord,
) -> ImageBuf {
    let mut out = img.clone();
    apply_scratches_and_dust_in_place(&mut out, params, film_is_positive, film_is_bw, coord);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mathematical proof for Finding #6: on an ultra-tall panorama (`aspect = 0.20 < 0.4`),
    /// every primitive's spatial-grid bbox must cover every pixel where the primitive has non-zero
    /// coverage — verified by checking every grid cell against brute-force primitive evaluation.
    #[test]
    fn test_spatial_grid_exact_equivalence_on_ultra_tall_panorama() {
        let (w, h) = (80u32, 400u32); // aspect = 0.20
        let sc = ScratchDustParams {
            active: true,
            polarity: DefectPolarity::Bright,
            scratch_density: 1.0,
            scratch_intensity: 1.0,
            scratch_width: 2.5,
            emulsion_color_scratches: 0.5,
            dust_density: 1.0,
            hair_fibers: 1.0,
            seed: 4242,
            ..ScratchDustParams::default()
        };
        let full_w = w as f32;
        let full_h = h as f32;
        let aspect = full_w / full_h;
        let field = DefectField::build(&sc, false, false, full_w, full_h);

        // Verify that for every pixel (x, y) and every primitive in the entire field,
        // if the primitive has non-zero coverage at (u, v), its index is present in that pixel's grid cell!
        let mut missing = 0usize;
        for y in 0..h {
            let v = (y as f32 + 0.5) / full_h;
            let cy = ((v * GRID_N as f32).floor() as isize).clamp(0, GRID_N as isize - 1) as usize;
            for x in 0..w {
                let u = (x as f32 + 0.5) / full_w;
                let cx = ((u * GRID_N as f32).floor() as isize).clamp(0, GRID_N as isize - 1) as usize;
                let bucket = &field.cells[cy * GRID_N + cx];

                for (idx, prim) in field.primitives.iter().enumerate() {
                    let hit = match prim.kind {
                        PrimitiveKind::VerticalScratch {
                            x0,
                            drift,
                            jitter_amp,
                            jitter_freq,
                            phase,
                            v0,
                            v1,
                            half_w,
                            ..
                        } => {
                            v >= v0
                                && v <= v1
                                && (u - (x0 + drift * v + (v * jitter_freq + phase).sin() * jitter_amp))
                                    .abs()
                                    <= half_w * 2.2
                        }
                        PrimitiveKind::Segment {
                            x0,
                            y0,
                            x1,
                            y1,
                            half_w,
                            ..
                        } => {
                            let dx = (x1 - x0) * aspect;
                            let dy = y1 - y0;
                            let px = (u - x0) * aspect;
                            let py = v - y0;
                            let len2 = (dx * dx + dy * dy).max(1e-10);
                            let t = ((px * dx + py * dy) / len2).clamp(0.0, 1.0);
                            (px - dx * t).hypot(py - dy * t) <= half_w * 2.2
                        }
                        PrimitiveKind::Dust { cx: dcx, cy: dcy, radius, .. } => {
                            ((u - dcx) * aspect).hypot(v - dcy) <= radius * 1.75
                        }
                    };
                    if hit && !bucket.contains(&(idx as u32)) {
                        missing += 1;
                    }
                }
            }
        }
        assert_eq!(
            missing, 0,
            "spatial grid missed {missing} primitive-pixel hits on ultra-tall panorama (aspect=0.20)"
        );
    }

    #[test]
    fn dynamic_light_leaks_static_mode_is_identity() {
        let base = LightLeakParams {
            active: true,
            preset_id: "test".to_string(),
            edge: LightLeakEdge::Right,
            intensity: 0.72,
            position: 0.48,
            width: 0.30,
            motion_mode: LightLeakMotionMode::Static,
            ..LightLeakParams::default()
        };
        let evaluated = evaluate_light_leak_at_time(&base, 2.5);
        assert_eq!(evaluated.intensity, base.intensity);
        assert_eq!(evaluated.width, base.width);
        assert_eq!(evaluated.position, base.position);
        assert_eq!(evaluated.drift_offset, [0.0, 0.0]);
    }

    #[test]
    fn dynamic_light_leaks_all_modes_vary_over_time_and_stay_finite() {
        let mut base_img = ImageBuf::new(64, 48);
        for px in base_img.data.chunks_exact_mut(3) {
            px[0] = from_f64(0.18);
            px[1] = from_f64(0.18);
            px[2] = from_f64(0.18);
        }
        let coord = FullFrameCoord::full(64, 48);
        for mode in [
            LightLeakMotionMode::DoorSealDrift,
            LightLeakMotionMode::ReelPulse,
            LightLeakMotionMode::FilmBurnFlash,
            LightLeakMotionMode::LightPiping,
        ] {
            let params = LightLeakParams {
                active: true,
                preset_id: "dyn".to_string(),
                edge: LightLeakEdge::Right,
                intensity: 0.85,
                position: 0.5,
                width: 0.36,
                motion_mode: mode,
                motion_speed: 1.2,
                motion_amount: 0.9,
                seed: 1337,
                ..LightLeakParams::default()
            };
            let p0 = evaluate_light_leak_at_time(&params, 0.0);
            let p0_repeat = evaluate_light_leak_at_time(&params, 0.0);
            assert_eq!(p0.drift_offset, p0_repeat.drift_offset);
            assert_eq!(p0.intensity, p0_repeat.intensity);

            let out0 = apply_light_leaks(&base_img, &p0, coord);
            let mut max_delta = 0.0_f64;
            for step in 1..=8 {
                let t = step as f64 * 0.35;
                let pt = evaluate_light_leak_at_time(&params, t);
                let out_t = apply_light_leaks(&base_img, &pt, coord);
                let mut sum_diff = 0.0_f64;
                for (a, b) in out0.data.iter().zip(out_t.data.iter()) {
                    let av = to_f64(*a);
                    let bv = to_f64(*b);
                    assert!(bv.is_finite(), "non-finite output for mode {mode:?} at t={t}");
                    sum_diff += (av - bv).abs();
                }
                if sum_diff > max_delta {
                    max_delta = sum_diff;
                }
            }
            assert!(
                max_delta > 1.0,
                "mode {mode:?} should visibly animate across frames (max_delta={max_delta})"
            );
        }
    }
}
