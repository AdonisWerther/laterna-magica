// Poisson-binomial film grain on density CMY with:
// - Per-sublayer crystal-size scaling (coarse/medium/fine emulsion layers)
// - Exact Knuth Poisson + Bernoulli Binomial for small λ (< 20, critical for 8mm/16mm!)
// - Normal approximation for large λ (≥ 20, fast on 35mm/medium/large format)
// - Optional physical lognormal micro-structure clumping scaled in film-plane µm
//
// Reads `density_cmy` and writes the post-grain density back to the same buffer.
// Caller follows up with combined dye-cloud + clump blur and multiplicative acutance USM.

struct Params {
    n_pixels: u32,
    width: u32,
    height: u32,
    base_seed: u32,
    n_sub_layers: u32,
    monochrome: u32,
    micro_strength: f32,
    micro_blur_px: f32,
    density_min: vec4<f32>,            // .xyz used
    density_max: vec4<f32>,            // .xyz used (already includes density_min)
    n_particles_per_pixel: vec4<f32>,  // .xyz used (already divided by n_sub_layers)
    grain_uniformity: vec4<f32>,       // .xyz used
    sublayer_scales: vec4<f32>,        // .xyz used (normalized per-sublayer crystal area scale)
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> density_cmy: array<f32>;

fn pcg(state: u32) -> u32 {
    var s: u32 = state * 747796405u + 2891336453u;
    let word: u32 = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (word >> 22u) ^ word;
}

fn unit_f32(x: u32) -> f32 {
    return f32(x) * (1.0 / 4294967296.0);
}

fn splitmix32(x: u32) -> u32 {
    var z: u32 = x;
    z = (z ^ (z >> 16u)) * 0x85ebca6bu;
    z = (z ^ (z >> 13u)) * 0xc2b2ae35u;
    return z ^ (z >> 16u);
}

fn next_u32(state: ptr<function, u32>) -> u32 {
    let s = pcg(*state);
    *state = s;
    return s;
}

fn standard_normal(state: ptr<function, u32>) -> f32 {
    let u1 = unit_f32(next_u32(state));
    let u2 = unit_f32(next_u32(state));
    let r = sqrt(-2.0 * log(max(u1, 1e-7)));
    return r * cos(6.28318530717958647 * u2);
}

// Exact Knuth Poisson for small lambda (< 20), avoiding harsh normal clipping on 8mm/16mm.
fn sample_poisson(lam: f32, state: ptr<function, u32>) -> f32 {
    if lam <= 0.0 {
        return 0.0;
    }
    if lam < 20.0 {
        let l = exp(-lam);
        var k: u32 = 0u;
        var p: f32 = 1.0;
        loop {
            k = k + 1u;
            let u = max(unit_f32(next_u32(state)), 1e-7);
            p = p * u;
            if p <= l || k >= 80u {
                break;
            }
        }
        return f32(k - 1u);
    }
    let z = standard_normal(state);
    return max(0.0, round(lam + sqrt(lam) * z));
}

// Exact Bernoulli sum for small n (< 24), normal approx for larger n.
fn sample_binomial(n_seeds: f32, p: f32, state: ptr<function, u32>) -> f32 {
    let n_u = u32(max(0.0, n_seeds));
    if n_u == 0u {
        return 0.0;
    }
    if n_u < 24u {
        var hits: u32 = 0u;
        for (var i: u32 = 0u; i < n_u; i++) {
            if unit_f32(next_u32(state)) < p {
                hits = hits + 1u;
            }
        }
        return f32(hits);
    }
    let mean = n_seeds * p;
    let variance = n_seeds * p * (1.0 - p);
    if variance <= 0.0 {
        return mean;
    }
    let z = standard_normal(state);
    return clamp(round(mean + sqrt(variance) * z), 0.0, n_seeds);
}

// Smooth bilinear value-noise for organic emulsion micro-structure clumping (mean ~0, unit std).
fn hash2_normal(ix: i32, iy: i32, seed: u32) -> f32 {
    let hx = splitmix32(u32(ix) * 374761393u ^ u32(iy) * 668265263u ^ seed);
    let hy = splitmix32(hx ^ 0x9e3779b9u);
    let u1 = max(unit_f32(hx), 1e-7);
    let u2 = unit_f32(hy);
    return sqrt(-2.0 * log(u1)) * cos(6.28318530717958647 * u2);
}

fn smooth_clump_noise(px: f32, py: f32, cell: f32, seed: u32) -> f32 {
    let gx = px / max(cell, 1.0);
    let gy = py / max(cell, 1.0);
    let x0 = i32(floor(gx));
    let y0 = i32(floor(gy));
    let fx = gx - f32(x0);
    let fy = gy - f32(y0);
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let n00 = hash2_normal(x0, y0, seed);
    let n10 = hash2_normal(x0 + 1, y0, seed);
    let n01 = hash2_normal(x0, y0 + 1, seed);
    let n11 = hash2_normal(x0 + 1, y0 + 1, seed);
    let top = mix(n00, n10, sx);
    let bot = mix(n01, n11, sx);
    return mix(top, bot, sy);
}

@compute @workgroup_size(1024)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if idx >= params.n_pixels { return; }
    let base = idx * 3u;
    let x_f = f32(idx % max(params.width, 1u));
    let y_f = f32(idx / max(params.width, 1u));

    let n_sl = i32(clamp(params.n_sub_layers, 1u, 3u));
    let n_sl_f = f32(n_sl);

    for (var ch_i: i32 = 0; ch_i < 3; ch_i++) {
        let ch = u32(ch_i);
        let dmin = params.density_min[ch];
        let dmax = params.density_max[ch];
        let base_npp = max(params.n_particles_per_pixel[ch], 0.5);
        let gu = params.grain_uniformity[ch];

        let d_in = density_cmy[base + ch] + dmin;
        let p_raw = d_in / max(dmax, 1e-5);
        let p = clamp(p_raw, 1e-6, 1.0 - 1e-6);
        let saturation = 1.0 - p * gu * (1.0 - 1e-6);

        var sum: f32 = 0.0;
        for (var sl: i32 = 0; sl < n_sl; sl++) {
            var sl_scale = 1.0;
            if sl == 0 {
                sl_scale = max(params.sublayer_scales.x, 0.1);
            } else if sl == 1 {
                sl_scale = max(params.sublayer_scales.y, 0.1);
            } else {
                sl_scale = max(params.sublayer_scales.z, 0.1);
            }
            let npp = max(base_npp / sl_scale, 0.5);
            let od_particle = dmax / npp;
            let lambda = npp / saturation;

            var seed_ch = u32(ch_i);
            if params.monochrome != 0u {
                seed_ch = 0u;
            }
            let layer_seed = seed_ch + u32(sl) * 10u + params.base_seed;
            var rng = splitmix32(layer_seed) ^ splitmix32(idx);

            let n_seeds = sample_poisson(lambda, &rng);
            let developed = sample_binomial(n_seeds, p, &rng);
            sum = sum + developed * od_particle * saturation;
        }

        var d_out = sum / n_sl_f;

        // Organic emulsion micro-structure clumping (mean-preserving lognormal modulation).
        if params.micro_strength > 0.001 && params.micro_blur_px >= 0.5 {
            let m_seed = select(u32(ch_i) + 101u, 101u, params.monochrome != 0u) + params.base_seed;
            let z_clump = smooth_clump_noise(x_f, y_f, params.micro_blur_px, m_seed);
            let sig = clamp(params.micro_strength * 0.08, 0.0, 0.25);
            let sig2 = log(1.0 + sig * sig);
            let clump = exp(clamp(z_clump * sqrt(sig2) - 0.5 * sig2, -0.5, 0.5));
            d_out = d_out * clump;
        }

        density_cmy[base + ch] = max(d_out - dmin, 0.0);
    }
}
