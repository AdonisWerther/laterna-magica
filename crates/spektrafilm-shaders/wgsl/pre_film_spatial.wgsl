// Fused pre-film spatial pass: 7-tap spectral lateral Chromatic Aberration + off-center Creative Vignette.
// Uses 2D 16x16 workgroups so 96-100 MP images stay far below hardware workgroup-count limits.

struct Params {
    width: u32,
    height: u32,
    full_width: u32,
    full_height: u32,
    origin_x: u32,
    origin_y: u32,
    ca_active: u32,
    vig_active: u32,
    ca_cx: f32,
    ca_cy: f32,
    ca_half_diag: f32,
    ca_max_disp: f32,
    ca_red_cyan: f32,
    ca_blue_yellow: f32,
    ca_rad_pow: f32,
    vig_amount: f32,
    vig_r0: f32,
    vig_r1: f32,
    vig_cx: f32,
    vig_cy: f32,
    vig_aspect_x: f32,
    vig_aspect_y: f32,
    _pad0: f32,
    _pad1: f32,
    // Each vec4 is (t, weight_r, weight_g, weight_b) matching CPU SPECTRAL_KERNEL.
    taps: array<vec4<f32>, 7>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> src_rgb: array<f32>;
@group(0) @binding(2) var<storage, read_write> dst_rgb: array<f32>;

fn sanitize_lin(v: f32) -> f32 {
    return select(0.0, clamp(v, 0.0, 1e6), v >= 0.0 && v <= 1e6);
}

fn load_px(x: u32, y: u32) -> vec3<f32> {
    let off = (y * params.width + x) * 3u;
    return vec3<f32>(
        sanitize_lin(src_rgb[off]),
        sanitize_lin(src_rgb[off + 1u]),
        sanitize_lin(src_rgb[off + 2u]),
    );
}

fn sample_bilinear(sx: f32, sy: f32) -> vec3<f32> {
    let max_x = f32(params.width - 1u);
    let max_y = f32(params.height - 1u);
    let cx = clamp(sx, 0.0, max_x);
    let cy = clamp(sy, 0.0, max_y);
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, params.width - 1u);
    let y1 = min(y0 + 1u, params.height - 1u);
    let fx = cx - f32(x0);
    let fy = cy - f32(y0);
    let p00 = load_px(x0, y0);
    let p10 = load_px(x1, y0);
    let p01 = load_px(x0, y1);
    let p11 = load_px(x1, y1);
    let top = mix(p00, p10, fx);
    let bot = mix(p01, p11, fx);
    return max(mix(top, bot, fy), vec3<f32>(0.0));
}

fn smoothstep_cpu(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp((x - e0) / max(e1 - e0, 1e-6), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let x = gid.x;
    let y = gid.y;
    if x >= params.width || y >= params.height {
        return;
    }

    let gx = f32(x + params.origin_x) + 0.5;
    let gy = f32(y + params.origin_y) + 0.5;
    var rgb = load_px(x, y);

    if params.ca_active != 0u {
        let dx = gx - params.ca_cx;
        let dy = gy - params.ca_cy;
        let dist = sqrt(dx * dx + dy * dy);
        let r_norm = clamp(dist / max(params.ca_half_diag, 1.0), 0.0, 1.5);
        let disp_px = params.ca_max_disp * pow(r_norm, params.ca_rad_pow);
        if disp_px >= 0.04 && dist >= 1e-4 {
            let dir_x = dx / dist;
            let dir_y = dy / dist;
            var acc = vec3<f32>(0.0);
            for (var i: u32 = 0u; i < 7u; i = i + 1u) {
                let tap = params.taps[i];
                let shift_factor = select(
                    (-tap.x) * params.ca_blue_yellow,
                    tap.x * params.ca_red_cyan,
                    tap.x >= 0.0,
                );
                let px = sample_bilinear(
                    f32(x) + dir_x * disp_px * shift_factor,
                    f32(y) + dir_y * disp_px * shift_factor,
                );
                acc = acc + px * tap.yzw;
            }
            rgb = max(acc, vec3<f32>(0.0));
        }
    }

    if params.vig_active != 0u {
        let u = gx / f32(max(params.full_width, 1u));
        let v = gy / f32(max(params.full_height, 1u));
        let vdx = (u - params.vig_cx) * params.vig_aspect_x;
        let vdy = (v - params.vig_cy) * params.vig_aspect_y;
        let vdist = sqrt(vdx * vdx + vdy * vdy) * 1.414;
        let mask = smoothstep_cpu(params.vig_r0, params.vig_r1, vdist);
        if params.vig_amount < 0.0 {
            let gain = clamp(1.0 + params.vig_amount * mask * 0.88, 0.08, 1.0);
            rgb = rgb * gain;
        } else {
            let lift = clamp(params.vig_amount * mask * 0.58, 0.0, 0.72);
            rgb = rgb + lift * (vec3<f32>(1.0) - min(rgb, vec3<f32>(1.0)));
        }
    }

    let off = (y * params.width + x) * 3u;
    dst_rgb[off] = max(rgb.x, 0.0);
    dst_rgb[off + 1u] = max(rgb.y, 0.0);
    dst_rgb[off + 2u] = max(rgb.z, 0.0);
}
