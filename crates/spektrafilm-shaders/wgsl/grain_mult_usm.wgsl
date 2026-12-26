// Multiplicative unsharp mask on film CMY density (Darktable / upstream Spektrafilm acutance pair).
//
// Recovers organic chemical acutance after grain dye-cloud + clump blur:
//   D_abs = max(D + dmin, 0.01)
//   B_abs = max(B + dmin, 0.01)
//   D'    = D_abs * clamp(D_abs / B_abs, 0.35, 2.8)^amount - dmin
// Operating on (D + density_min) keeps deep shadows well-conditioned and preserves flat-area mean density.

struct Params {
    n_pixels: u32,
    amount: f32,
    _pad0: u32,
    _pad1: u32,
    density_min: vec4<f32>, // .xyz used
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> blurred: array<f32>;
@group(0) @binding(2) var<storage, read_write> density: array<f32>;

@compute @workgroup_size(1024)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if idx >= params.n_pixels { return; }
    let base = idx * 3u;
    let amt = params.amount;
    let dmin = params.density_min.xyz;

    for (var c = 0u; c < 3u; c++) {
        let floor_d = max(dmin[c], 0.02);
        let d_abs = max(density[base + c] + floor_d, 0.01);
        let b_abs = max(blurred[base + c] + floor_d, 0.01);
        let ratio = clamp(d_abs / b_abs, 0.35, 2.8);
        let sharpened = d_abs * pow(ratio, amt) - floor_d;
        density[base + c] = max(sharpened, 0.0);
    }
}
