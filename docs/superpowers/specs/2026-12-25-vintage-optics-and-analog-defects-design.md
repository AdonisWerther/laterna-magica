# Spektrafilm Studio — Design Spec: Vintage/Swirly Bokeh, Realistic Chromatic Aberration & Analog Defects (Light Leaks, Scratches & Dust)

**Date:** 2026-12-25  
**Repository:** `C:\Users\LarsJ\.gemini\antigravity\scratch\spektrafilm-studio`  
**Target Release:** `v0.3.0` (Windows Portable + Android `arm64-v8a` APK + CLI/MCP)  
**Status:** Draft (pending user approval)

---

## 1. Intent & Why

Users of Spektrafilm Studio want to push authentic analog film and vintage lens character beyond stock color curves, grain, and halation — particularly when adapting modern sharp lenses (e.g., Panasonic 18–40mm), Samsung S24 smartphone JPGs, or surreal hand-made/AI artwork into convincing analog photographs.

This feature set adds three physically motivated, highly configurable optical & film-defect stages:
1. **Swirly & Vintage Bokeh** (Helios 44-2 cat's-eye swirl, Petzval 85 field curvature, Meyer-Optik Trioplan soap-bubble rings, Vintage Anamorphic oval, and Fast 50mm f/1.1 creamy vintage optics) with an extensible `DepthField` abstraction (Variant A today: optical focus zone + optional external grayscale depth map; architecture kept explicitly open for future Variant B ONNX depth estimation).
2. **Realistic Chromatic Aberration** combining multi-wavelength spectral lateral radial dispersion (no crude 3-channel RGB shift) and localized longitudinal/axial purple & green fringing on high-contrast specular edges, executed in linear wide-gamut light prior to film tonemapping.
3. **Configurable Analog Defects** split physically across the pipeline: spectral camera **Light Leaks** injected in linear scene light *before* film exposure (so they undergo authentic Spektrafilm shoulder roll-off and halation), and multi-layer procedural **Film Scratches, Dust & Hair Fibers** applied *after* film development/scanning with deterministic global coordinates for seamless full-resolution tiled exports.

---

## 2. Goals, Non-Goals & Anti-Goals

### Goals
- **Physical authenticity:** Linear `ITU-R BT.2020` light math; spectral dispersion weights summing to exact neutral white; real two-circle pupil-intersection optical vignetting for cat's-eye swirl; film-layer-aware scratches (base white/black + top-emulsion cyan/red/yellow color scratches).
- **Resolution invariance:** Every spatial parameter is scaled relative to the full image's long edge (`full_long = max(full_width, full_height)`) so a `1280 px` preview matches a `6000×4000 px` 100% export identically.
- **Seamless tiled full-resolution export:** Full-frame coordinate tracking (`FullFrameCoord`) and dynamic tile overlap guarantee zero tile seams on Android and high-MP Windows exports while preserving 100% original resolution.
- **Future-ready for Variant B (AI Depth):** Pluggable `DepthField` / `DepthSource` interface (`RadialZone` | `ExternalMap` | reserved `AutoAi`) so an ONNX depth estimator can later drop in without altering the bokeh PSF kernel or breaking saved recipes.
- **Cross-platform parity & modularity:** Shared pure-Rust core (`crates/spektrafilm-studio`), polished controls in both Windows (`egui`) and Android (Jetpack Compose), and zero breaking changes to existing `.sfrecipe.json` presets, CLI/MCP, or Android JNI ABI.

### Non-Goals
- No bundled ONNX runtime or AI depth model weights in `v0.3.0` (deferred to a potential future Variant B upgrade).
- No WGSL/GPU compute-shader port of the three new effects in `v0.3.0` (can be added later as an acceleration backend if profiling shows a need).
- No external heavy OpenFX/Defocus crate dependency (e.g., `opendefocus` crate is not added to `Cargo.toml`; its optical vignetting math is implemented cleanly in native Rust).
- No Lumix 3D `.cube` LUT baking of spatial effects (bokeh, CA, leaks, and scratches are spatial and must stay disabled during pointwise 3D LUT baking in `lut_bake.rs`).

### Anti-Goals
- Never break or shift output of existing recipes where the new effects are inactive (`active = false` by default).
- Never create tile boundary seams in `render_image_tiled`.
- Never produce harsh neon post-tonemap CA outlines or cheap linear-gradient light leaks.
- Never allow bokeh blur to wash out or bleed heavily across the sharp in-focus subject core.

---

## 3. Approaches Considered

| Approach | Summary | Trade-offs | Decision |
|---|---|---|---|
| **Approach 1: Native Parallel Rust (`rayon`) in `spektrafilm-studio`** | Three dedicated pure-Rust modules (`vintage_bokeh.rs`, `chromatic_aberration.rs`, `analog_defects.rs`) with `FullFrameCoord` tiling support and pluggable `DepthField`. | 100% identical across Windows, Android `arm64-v8a`, CLI, MCP, and `CpuF64`; zero Vulkan driver issues; very fast preview. Large bokeh radii at 24–50 MP take several seconds CPU time during export (mitigated by progress bar + cancel). | **Selected (User confirmed)** |
| **Approach 2: Custom `wgpu`/WGSL Shaders + CPU Fallback** | Write WGSL compute shaders in `spektrafilm-gpu` plus CPU mirror for `CpuF64`. | Faster extreme-radius full-res GPU export, but doubles code/maintenance, increases Android Vulkan driver risk, and complicates global-coord tiling. | Deferred (optional future optimization) |
| **Approach 3: Depend on `opendefocus` Crate** | Pull `opendefocus` directly as a Cargo dependency. | Heavy custom `wgpu`/OpenFX dependency tree, Android cross-compile friction, and doesn't cover spectral CA or film defects. | Rejected |

---

## 4. Architecture & Pipeline Integration

### 4.1 Global Coordinate & Tiling Contract (`FullFrameCoord`)

Introduce a lightweight coordinate descriptor in `crates/spektrafilm-studio/src/engine.rs` (re-exported from `lib.rs`):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullFrameCoord {
    pub full_width: u32,
    pub full_height: u32,
    pub origin_x: u32,
    pub origin_y: u32,
}
```

- For full-image renders (`render_image`), `FullFrameCoord` is `{ full_width: working.width, full_height: working.height, origin_x: 0, origin_y: 0 }`.
- For tiled exports (`render_image_tiled` in `tiled.rs`), `FullFrameCoord` carries `{ full_width: full_w, full_height: full_h, origin_x: src_x0, origin_y: src_y0 }`.
- `render_image_with_origin` is generalized to `render_image_with_context` taking `coord: FullFrameCoord` and `depth_map: Option<&DepthMapBuf>` (keeping `render_image_with_origin` as a thin backwards-compatible wrapper if needed).
- **Dynamic Tile Overlap in `tiled.rs` (Builder-Check Call):**
  - Compute `required_overlap = overlap.max(required_spatial_overlap(&recipe, full_long))`.
  - `required_spatial_overlap` sums the max bokeh pixel radius (if `vintage_bokeh.active`) + max lateral/axial CA displacement pixels (if `chromatic_aberration.active`) + `8 px` safety margin.
  - Ensure `effective_tile = tile_size.max(required_overlap * 3).min(2560)` and clamp `required_overlap <= effective_tile / 3` (at `tile_size = 1536`, `tile_size / 3 = 512 px`, which easily covers `blur_strength = 0.04` on 24–50 MP images up to `full_long = 12,000 px`).
  - **Windows High-MP Export (Our Call):** Windows GUI full-res export (`spawn_full_export`) also routes images with `max(w, h) > 2560` through `render_image_tiled` (`tile_size = 2048`) and streams tile progress via `WorkerMsg::ExportProgress(f32)` to a compact status-bar progress bar + cancel button, giving parity with Android.

### 4.2 Auto-Exposure Timing & Physical Metering (Builder-Check Call)

- **Physics + Tiling Parity Rule:** Real camera auto-exposure meters the scene *through the lens*, **before** a leaky camera back-door fogs the film.
- Therefore, when `runtime.camera.auto_exposure` is enabled and any pre-film stage (`vintage_bokeh`, `chromatic_aberration`, or `light_leaks`) is active, **both** `render_image` and `render_image_tiled` measure auto-exposure ONCE on the pre-conditioned scene *before* Light Leaks (folded into `exposure_compensation_ev` with `auto_exposure = false` passed to `run_spektrafilm_core`).
- Result: Light leaks authentically overexpose the emulsion instead of tricking the meter into darkening the frame, and full-frame vs. tiled renders stay bit-consistent (`max_abs_diff < 1e-3`).

### 4.2 Exact Pipeline Order (All 3 Workflow Modes)

All operations run in linear `ITU-R BT.2020`:

```text
Input Image (Linear BT.2020)
  │
  ├─ 1. Pre-Conditioning (softening_sigma, highlight_headroom)
  ├─ 2. [NEW] Vintage / Swirly Bokeh         (if vintage_bokeh.active)
  ├─ 3. [NEW] Chromatic Aberration           (if chromatic_aberration.active)
  ├─ 4. [NEW] Spectral Camera Light Leaks    (if analog_defects.light_leaks.active)
  │
  ├─ 5. Core Workflow Branch:
  │     • Mode 1 (Spektrafilm):       Spektrafilm Core (film + print/scan)
  │     • Mode 2 (Spektrafilm + LUT): [Pre-LUT] -> Spektrafilm Core -> [Post-LUT]
  │     • Mode 3 (LUT + AnalogOptics): Pre-LUT Optics -> Lumix LUT -> Color-Preserving Grain -> Scanner Optics
  │
  ├─ 6. Scanner Photonic Light & Shadow Noise (scanner_fx)
  └─ 7. [NEW] Emulsion Scratches, Dust & Hair (if analog_defects.scratches.active)
```

**Why this exact physical order:**
- **Bokeh before CA:** Lens defocus precedes/coincides with dispersion; doing bokeh first lets axial CA (LoCA) evaluate the defocus mask (`coc`) and fringe defocused specular circles authentically.
- **Light Leaks before Film:** Real camera light leaks hit the unexposed emulsion inside the camera body. Injecting them additively in linear scene light before `run_spektrafilm_core` means Spektrafilm's H&D shoulder, spectral couplers, and halation shape the leak organically instead of looking like a flat digital overlay.
- **Scratches & Dust after Film/Scan:** Physical film scratches and scanner-bed dust happen during film transport, handling, or scanning — *after* the latent image was exposed — so they cut cleanly across grain and highlights.
- **LUT Baking (`lut_bake.rs`):** Explicitly forces `vintage_bokeh.active = false`, `chromatic_aberration.active = false`, `analog_defects.light_leaks.active = false`, and `analog_defects.scratches.active = false` before baking a 33³ Lumix `.cube` LUT.

---

## 5. Module Specifications & Recipe Schema

All new structs live in `crates/spektrafilm-studio/src/recipe.rs` with `#[serde(default)]` so `RECIPE_SCHEMA_VERSION` remains `1` and all existing presets load cleanly.

### 5.1 Module 1: `vintage_bokeh.rs` — Swirly & Vintage Bokeh + Extensible `DepthField`

#### Pluggable Depth Abstraction (Variant A Now, Variant B Ready)
```rust
/// Single-channel normalized grayscale depth map in `[0.0, 1.0]` (`0.0` = near, `1.0` = far).
#[derive(Debug, Clone)]
pub struct DepthMapBuf {
    pub width: u32,
    pub height: u32,
    pub data: Vec<f32>,
}

/// Extensible depth provider trait so Variant B (e.g., ONNX Depth-Anything) can later be plugged in
/// without modifying the bokeh PSF engine or recipe format.
pub trait DepthEstimator: Send + Sync {
    fn estimate_depth(&self, linear_rec2020: &ImageBuf) -> anyhow::Result<DepthMapBuf>;
}
```
- `DepthMapBuf::from_image_file(path: &Path) -> Result<Self>` loads any PNG/JPG/TIFF grayscale or RGB image (converting via Rec.709 luma into `[0.0, 1.0]`).
- `DepthMapBuf::sample_bilinear(u: f32, v: f32) -> f32` samples seamlessly in global normalized `[0, 1]²` coordinates across both preview and tiled full-res renders.
- `DepthSource` enum:
  - `RadialZone` *(default — Variant A)*: Aspect-corrected elliptical/tilted optical focus zone centered at `(focus_x, focus_y)`.
  - `ExternalMap`: Uses loaded `DepthMapBuf` compared against `focus_depth` (`0.0..=1.0`) with sharp band `focus_radius` and smooth `falloff`. (Falls back cleanly to `RadialZone` if no depth map is currently loaded.)
  - `AutoAi`: Reserved variant for future Variant B ONNX estimator; currently falls back safely to `RadialZone` so future recipes deserialize cleanly.

#### `VintageBokehParams`
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BokehStyle {
    #[default]
    HeliosSwirl,   // Helios 44-2 58mm f/2 — strong cat's-eye optical vignetting + tangential swirl
    Petzval,       // Petzval 85mm f/2.2 — rapid field curvature + pronounced corner swirl
    SoapBubble,    // Meyer-Optik Trioplan 100mm f/2.8 — bright thin outer ring PSF
    Anamorphic,    // Vintage 2x Anamorphic — vertical oval bokeh + subtle horizontal flare bias
    SoftVintage,   // Fast 50mm f/1.1 (e.g., Mr. Ding / Noctilux) — creamy center-weighted PSF + soft cat's-eye
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DepthSource {
    #[default]
    RadialZone,
    ExternalMap,
    AutoAi, // Reserved for future Variant B (ONNX)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VintageBokehParams {
    pub active: bool,
    pub style: BokehStyle,
    pub depth_source: DepthSource,
    /// Normalized focus center X/Y in `[0.0, 1.0]` (default `[0.5, 0.5]`).
    pub focus_x: f32,
    pub focus_y: f32,
    /// Target depth plane when `depth_source == ExternalMap` (`0.0..=1.0`, default `0.35`).
    pub focus_depth: f32,
    /// Invert depth map values (`1.0 - z`) for disparity maps (e.g., Depth Anything v2 / MiDaS / smartphone portrait maps where `1.0` = near).
    pub invert_depth: bool,
    /// Sharp in-focus core radius (fraction of image short/long half-diagonal, `0.0..=0.85`, default `0.24`).
    pub focus_radius: f32,
    /// Transition width from sharp core to full defocus (`0.05..=0.9`, default `0.32`).
    pub falloff: f32,
    /// Elliptical focus zone aspect ratio (`0.3..=3.0`, `1.0` = circular, `<1` or `>1` = tilt-shift strip).
    pub zone_aspect: f32,
    /// Focus zone rotation in degrees (`-90.0..=90.0`, default `0.0`).
    pub zone_angle_deg: f32,
    /// Maximum blur disk radius as a fraction of the image's long edge (`0.0..=0.04`, default `0.016`).
    pub blur_strength: f32,
    /// Optical cat's-eye vignetting & tangential swirl intensity (`0.0..=1.0`, default `0.78`).
    pub swirl_amount: f32,
    /// Spherical aberration ring intensity (`-0.5` creamy center-heavy, `0.0` flat disk, `+1.0` Trioplan soap-bubble ring).
    pub ring_strength: f32,
    /// Specular highlight bokeh bloom boost (`0.0..=2.0`, default `0.65`).
    pub highlight_boost: f32,
    /// Anamorphic vertical aperture squeeze (`1.0..=2.2`, default `1.0`; `1.85` for Anamorphic preset).
    pub anamorphic_squeeze: f32,
    /// Optional subtle vintage optical corner darkening coupled to cat's-eye vignetting (`0.0..=0.6`, default `0.12`).
    pub optical_vignette: f32,
}
```

#### Physical PSF Algorithm
- **Global aspect-corrected radial coordinates:** For pixel `(gx, gy)`, let `nx = (gx + 0.5) / full_w`, `ny = (gy + 0.5) / full_h`, `aspect = full_w / full_h`.
  - Optical center vector `rx = (nx - 0.5) * aspect`, `ry = ny - 0.5`, radial distance `r_opt = hypot(rx, ry) / hypot(0.5 * aspect, 0.5)` in `[0, 1]`.
  - Unit radial axis `r_hat = (rx, ry) / hypot(rx, ry)` and unit tangential axis `t_hat = (-r_hat.y, r_hat.x)`.
- **Defocus Circle-of-Confusion (`coc` in `[0, 1]`):**
  - `RadialZone`: Rotate `((nx - focus_x) * aspect, ny - focus_y)` by `-zone_angle_deg`, scale by `(1/zone_aspect, zone_aspect)`, compute radial distance `d`, then `coc = smoothstep(focus_radius, focus_radius + falloff, d)` (for `Petzval`, apply an extra quadratic curvature boost `coc = coc.powf(0.85)`).
  - `ExternalMap`: `z = depth_map.sample_bilinear(nx, ny)`, `coc = smoothstep(focus_radius * 0.5, focus_radius * 0.5 + falloff * 0.5, (z - focus_depth).abs())`.
- **Pixel blur radius:** `r_px = coc * blur_strength * full_long`. If `r_px < 0.35`, copy pixel directly (only applying `optical_vignette` if > 0) — making sharp regions virtually free!
- **Mipmap-Filtered Vogel Spiral Aperture Sampling (Builder-Check Call for 24–50 MP Anti-Aliasing):**
  - Build a fast linear-BT.2020 2× box-filter mipmap pyramid of the input buffer (~33% extra RAM, <15 ms on 24 MP). Because downsampling happens in linear light, bright specular point lights conserve energy across mip levels!
  - Adaptive sample count based on `r_px`: `32` taps for small blur (`r_px <= 6`), `48` taps for medium (`<= 18`), `72` taps for large (`<= 42`), `96` taps for extreme full-res blur (`> 42`).
  - For a pixel with blur radius `r_px` and `N` taps, the inter-tap spacing is `s_tap = r_px * sqrt(pi / N)`. Sample the mipmap at trilinear LOD `lod = (s_tap.log2() - lod_bias).max(0.0)` (with `lod_bias = 0.45` when `ring_strength > 0.3` so Trioplan soap-bubble rings stay sharp while never fracturing into discrete dots!).
  - Sharp in-focus core (`r_px < 0.35`) reads LOD 0 directly at 100% original resolution with zero overhead.
  - **Depth Map Persistence & CLI/MCP Forwarding (Builder-Check Call):**
    - A loaded external depth map is **ephemeral per-image session state** (auto-cleared when a new image is loaded; never embedded into `.sfrecipe.json` or `.sfpreset.zip` since depth maps belong to a specific photo, not a reusable film look).
    - `spektrafilm-cli render` gains optional `--depth-map <PATH>`, MCP `render_preview`/`render_full` gain optional `depth_map` (enforced via `--allowed-dir`), and Windows GUI forwards the loaded depth-map path to `spektrafilm-f64.exe` when exporting with `CpuF64`.
  - For each unit-disk tap `(ux, uy)` with polar radius `rho = hypot(ux, uy)`:
    1. **Two-circle mechanical cat's-eye vignetting:** Offset `shift = swirl_amount * r_opt * 1.25`. Soft clip by testing `(ux - shift)^2 + uy^2 <= 1.0` with a smooth 0.08 feather band so bokeh edges stay anti-aliased. Because `ux` is aligned along `r_hat` and `uy` along `t_hat`, the remaining pupil is a classic tangential cat's-eye almond pointing circumferentially around the image center!
    2. **Tangential astigmatism & anamorphic warp:**
       - `dx_local = ux * (1.0 - 0.28 * swirl_amount * r_opt)` (radial compression)
       - `dy_local = uy * (1.0 + 0.32 * swirl_amount * r_opt)` (tangential elongation)
       - Rotate `(dx_local, dy_local)` into image axes via `r_hat` / `t_hat`; if `anamorphic_squeeze > 1.01`, stretch vertical axis by `anamorphic_squeeze` and compress horizontal by `1 / sqrt(anamorphic_squeeze)`.
    3. **Spherical aberration profile weight `w_psf(rho)`:**
       - `ring_strength > 0`: blends uniform disk with bright rim ring `exp(-((rho - 0.90) / 0.14)^2)` (at `ring_strength = 1.0`, classic Trioplan hollow soap-bubble disc!).
       - `ring_strength < 0`: Gaussian center-heavy creamy falloff `exp(-2.2 * (-ring_strength) * rho^2)` (Fast 50mm f/1.1 vintage smoothness).
    4. **Specular highlight weighting:** Compute sample linear BT.2020 luminance `Y = 0.2627 R + 0.6780 G + 0.0593 B`. Boost weight by `1.0 + highlight_boost * max(0.0, Y - 0.35).powi(2) * 3.0` so specular highlights stand out as crisp swirling cat's-eye/bubble discs.
    5. **In-focus bleed protection:** Evaluate neighbor's `coc_n` (cheap analytic function for `RadialZone`, or fast `DepthMapBuf` lookup). Multiply sample weight by `0.12 + 0.88 * coc_n.min(coc)` when `coc_n < coc` so sharp foreground/center subjects do not bleed softly into the background.
  - Accumulate `sum_rgb / sum_w` in `f64`, apply optional smooth cosine-fourth `optical_vignette` (`1.0 - optical_vignette * r_opt^2.2`), and write back in linear `BT.2020`.

---

### 5.2 Module 2: `chromatic_aberration.rs` — Spectral Lateral CA & Longitudinal Purple/Green Fringing

#### `ChromaticAberrationParams`
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ChromaticAberrationParams {
    pub active: bool,
    pub preset_id: String, // "neutral", "subtle_vintage", "helios_m42", "fast50_loca", "lomo_heavy", "custom"
    /// Overall radial lateral CA magnitude (`0.0..=1.0`; 1.0 = ~0.65% of long edge at corners).
    pub lateral_strength: f32,
    /// Red/Cyan lateral dispersion channel multiplier (`-1.0..=1.0`, default `0.85`).
    pub red_cyan: f32,
    /// Blue/Yellow lateral dispersion channel multiplier (`-1.0..=1.0`, default `-0.95`).
    pub blue_yellow: f32,
    /// Radial falloff exponent (`1.0` linear .. `3.0` corner-concentrated, default `2.0`).
    pub radial_power: f32,
    /// Longitudinal (axial) CA purple/green fringing strength on high-contrast specular edges (`0.0..=1.0`, default `0.35`).
    pub axial_strength: f32,
    /// Luminance threshold above which high-contrast edges develop axial purple/green fringes (`0.15..=0.95`, default `0.45`).
    pub axial_threshold: f32,
    /// Balance between classic purple/magenta foreground fringe (`-1.0`) and balanced purple+green (`0.0`) to green-dominant (`+1.0`).
    pub axial_purple_green: f32,
    /// Optical center offset X/Y for subtle vintage lens decentering (`0.3..=0.7`, default `[0.5, 0.5]`).
    pub center_x: f32,
    pub center_y: f32,
}
```

#### Physical Algorithm (Linear BT.2020)
1. **Pass A — 7-Tap Spectral Lateral Dispersion (inspired by `MartysMods`):**
   - For each pixel `(gx, gy)`, compute vector `d = (gx - cx, gy - cy)` from optical center `(center_x * full_w, center_y * full_h)`, normalized distance `r_norm = hypot(dx, dy) / half_diag`.
   - Radial displacement magnitude `disp_px = lateral_strength * 0.0065 * full_long * r_norm.powf(radial_power)`.
   - Sample 7 wavelength taps `t_k in [-1.0, -0.667, -0.333, 0.0, +0.333, +0.667, +1.0]` along the radial ray using continuous smooth spectral RGB filter weights `W_R(t), W_G(t), W_B(t)` (pre-normalized so `sum_k W_c(t_k) == 1.0` for each channel `c`).
   - Channel shifts are modulated by `red_cyan` (long-wavelength shift for `t > 0`) and `blue_yellow` (short-wavelength shift for `t < 0`), producing smooth continuous optical prism rainbows rather than discrete R/G/B ghost copies!
   - When `disp_px < 0.05` (image center), fast-path copies input directly.
2. **Pass B — Localized Longitudinal CA / Axial Purple & Green Fringing (inspired by `KinoFringe`):**
   - Only runs when `axial_strength > 1e-4`.
   - Compute a fast separable blur (radius `sigma_px = (0.0012 + 0.0022 * axial_strength) * full_long`, clamped to `0.6..=12.0` px) of the **high-contrast highlight excess** (`max(0, luma - axial_threshold)`).
   - Compare local edge contrast (`|luma_blurred - luma_local|` + highlight gradient magnitude) so flat bright skies are NOT tinted — only sharp bright-to-dark transitions (tree branches against sky, specular chrome edges, window frames, bokeh disc rims)!
   - Modulate fringe strength by `0.35 + 0.65 * defocus_or_radial_weight` (using bokeh `coc` if `vintage_bokeh.active`, otherwise gentle radial weighting).
   - Inject physically plausible axial chromatic dispersion in linear light:
     - **Purple/Magenta fringe:** excess `R` (`+0.55`) and `B` (`+0.95`) with slight `G` suppression (`-0.25`) bleeding into the dark side of bright edges.
     - **Green/Cyan secondary fringe** (controlled by `axial_purple_green`): subtle `G` (`+0.55`) + mild `B` (`+0.15`) halo on the opposing transition / defocused background zone.
   - Result stays strictly clamped `>= 0.0` in linear BT.2020 so Spektrafilm's emulsion curves naturally desaturate intense fringes just like real film.

---

### 5.3 Module 3: `analog_defects.rs` — Spectral Camera Light Leaks & Procedural Emulsion Scratches/Dust

#### `AnalogDefectsParams`
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LightLeakEdge {
    #[default]
    Right,
    Left,
    Top,
    Bottom,
    CornerTopLeft,
    CornerBottomRight,
    VerticalHingeBand,
    SprocketEdge,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LightLeakParams {
    pub active: bool,
    pub preset_id: String, // "off", "backdoor_right", "hinge_left", "sprocket_burn", "warm_corner", "cinema_cloud", "custom"
    pub edge: LightLeakEdge,
    /// Additive linear exposure boost (`0.0..=2.0`, default `0.55`).
    pub intensity: f32,
    /// Along-edge anchor position (`0.0..=1.0`, default `0.5`).
    pub position: f32,
    /// Penetration depth/width as fraction of frame (`0.05..=0.85`, default `0.28`).
    pub width: f32,
    /// Spectral color temperature: `-1.0` deep rear-door crimson red -> `0.0` classic fiery orange/amber -> `+1.0` golden yellow/warm peach.
    pub warmth: f32,
    /// Secondary magenta/cool edge bloom (`0.0..=1.0`, default `0.20`).
    pub flare_spread: f32,
    /// Organic FBM cloud irregularity (`0.0..=1.0`, default `0.55`).
    pub organic_roughness: f32,
    /// Deterministic seed (supports "Neu würfeln" button).
    pub seed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DefectPolarity {
    #[default]
    Auto,       // Bright/white dust & scratches for negatives, dark/black for positive/slide film
    Bright,     // Negative print look (white dust & bright scratches)
    Dark,       // Slide / direct scan look (dark dust & scratches)
    Mixed,      // Both dark & bright defects
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScratchDustParams {
    pub active: bool,
    pub preset_id: String, // "off", "light_archive", "pocket_35mm", "projector_8mm", "heavy_worn", "custom"
    pub polarity: DefectPolarity,
    /// Vertical & micro scratch count density (`0.0..=1.0`, default `0.30`).
    pub scratch_density: f32,
    /// Scratch visibility/opacity (`0.0..=1.0`, default `0.55`).
    pub scratch_intensity: f32,
    /// Relative scratch thickness multiplier (`0.25..=2.5`, default `1.0`).
    pub scratch_width: f32,
    /// Share of realistic multi-layer color emulsion scratches (cyan/red/yellow top-layer gouges, `0.0..=1.0`, default `0.45`).
    pub emulsion_color_scratches: f32,
    /// Dust specks density (`0.0..=1.0`, default `0.35`).
    pub dust_density: f32,
    /// Lint / hair fiber density (`0.0..=1.0`, default `0.20`).
    pub hair_fibers: f32,
    /// Deterministic seed (supports "Neu würfeln" button).
    pub seed: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AnalogDefectsParams {
    pub light_leaks: LightLeakParams,
    pub scratches: ScratchDustParams,
}
```

#### Physical Algorithms (Global Coordinate Deterministic — Zero Tile Seams)
1. **Spectral Light Leaks (`apply_light_leaks`, pre-film linear BT.2020):**
   - Evaluates smooth 2D gradient/value FBM (4 octaves, seeded via SplitMix64) in global normalized coordinates `(u, v) in [0, 1]²`.
   - Builds an edge/hinge/sprocket spatial envelope `E(u, v)` warped gently by low-frequency FBM so leaks look like real stray light diffracting past worn light-trap foam or camera back-door hinges (for `SprocketEdge`, adds periodic subtle sprocket-hole modulation along the top/bottom border).
   - Computes two layered spectral components:
     - **Deep rear-emulsion leak core** (passes through orange/red film base & antihalation layer → strong red `R`, moderate `G`, tiny `B`, shifted smoothly by `warmth` from crimson `[1.0, 0.08, 0.02]` through classic amber `[1.0, 0.34, 0.05]` to warm gold `[1.0, 0.68, 0.16]`).
     - **Wider soft stray-light skirt** (`flare_spread`) with warm orange-magenta scatter.
   - Adds `leak_rgb * intensity * 1.4` directly in linear BT.2020 scene exposure so Spektrafilm's real film curves compress intense leak cores smoothly into glowing highlights.
2. **Emulsion Scratches, Dust & Hair Fibers (`apply_scratches_and_dust`, post-film linear BT.2020):**
   - Deterministically generates normalized `[0, 1]²` primitives from `seed`:
     - **Vertical transport scratches** (0..22 lines based on `scratch_density`): nearly vertical (`x(v) = x0 + drift * v + sin_jitter(v)`), segmented opacity envelope (intermittent breaks like real cassette felt scratches), width `w_px = (0.00028..0.00085) * full_long * scratch_width` (clamped `>= 0.55 px` so always cleanly anti-aliased).
     - **Curved micro handling scratches** (0..35 quadratic Bezier arcs, length `0.015..0.11`).
     - **Dust specks** (0..180 tiny irregular multi-lobe blobs, radius `0.0005..0.0028 * full_long`, soft anti-aliased edge).
     - **Hair / lint fibers** (0..18 thin curved quadratic/cubic strands, length `0.012..0.065`, tapered ends).
   - Indexes all primitives into a `32×32` spatial hash grid in `< 1 ms` so every pixel only evaluates primitives overlapping its cell (`O(1)` per pixel, bit-identical across full-frame and tiled renders!).
   - **Physical Layer Coloring:**
     - Base-layer scratches/dust use `effective_polarity` (`Auto` checks whether active film is positive/slide → `Dark`, else negative → `Bright`).
     - For `emulsion_color_scratches > 0` on color films, a deterministic fraction of scratches simulates partial-depth emulsion gouges (only the top yellow-forming blue layer or magenta-forming green layer is scraped off): on negatives these print as authentic narrow **cyan (`[0.12, 0.85, 0.95]`)**, **warm red/orange (`[0.95, 0.25, 0.12]`)**, or **yellow-green (`[0.85, 0.90, 0.20]`)** hairline streaks! On B&W films, color scratches automatically stay monochrome.

---

## 6. Catalog Presets & Starter Looks (`catalog.rs`)

Add structured preset lists (serialized in FFI catalog JSON so Windows & Android stay 100% in sync):
- `bokeh_presets()`: *Helios 44-2 (58mm Swirl)*, *Petzval 85mm f/2.2*, *Trioplan 100mm Seifenblasen*, *Anamorph 2× Oval*, *Fast 50mm f/1.1 Vintage*.
- `ca_presets()`: *Aus*, *Dezent (Modern Vintage)*, *Helios / M42 Klassik*, *Fast 50mm f/1.1 (Purple Fringe)*, *Lomo Stark*.
- `light_leak_presets()`: *Aus*, *Rückwand Rechts (Warm)*, *Scharnier-Balken Links*, *Perforation Oben/Unten*, *Goldene Ecke*, *Kino-Wolke*.
- `scratch_presets()`: *Aus*, *Leicht Archiviert*, *Taschen-Negativ 35mm*, *8mm Projektor*, *Stark Vernutzt*.
- Append 3 curated entries to `starter_looks()` (keeping all 8 existing looks untouched):
  - *Helios 44-2 Swirl — Portra 400*
  - *Trioplan Seifenblasen — Provia Dia*
  - *8mm Projektor — Leak & Kratzer*

---

## 7. UI Design (Windows `egui` + Android Jetpack Compose)

### 7.1 Navigation: 8 Modular Tabs (Unified on Both Platforms)
`Film` · `Optik` · `Korn` · `Labor` · `Scan` · **`Defekte`** · `LUT` · `Setup`
- `Defekte` is active in **all 3 workflow modes** (including Mode 3 *LUT + Optik*).

### 7.2 `Optik` Tab Additions (Windows `tabs/optics.rs` & Android `ui/tabs/OpticsTab.kt`)
1. **Card: Vintage & Swirly Bokeh**
   - Enable checkbox + 5 lens preset pills (`Helios 44-2`, `Petzval 85`, `Trioplan`, `Anamorph`, `50mm f/1.1`).
   - Focus-picker toggle button: **"🎯 Fokuspunkt im Bild setzen"** (Windows also supports `Shift+Klick` anytime; Android enables tap-to-focus on preview canvas) + checkbox **"Fokus-Zone anzeigen"** (draws subtle amber crosshair + dashed ellipse on canvas without affecting export).
   - Main sliders: *Bokeh-Stärke*, *Swirl / Katzenauge*, *Ring / Seifenblase*, *Highlight-Glanz*, *Scharfer Kern (Radius)*, *Übergang (Falloff)*, *Fokus X / Y*.
   - Collapsible *Erweitert & Tiefenkarte*: *Zonen-Form (Aspect)*, *Neigung (°)*, *Anamorph-Stretch*, *Optische Vignette*, plus **Externe Tiefenkarte (.png/.jpg) laden / entfernen** (switches `depth_source` to `ExternalMap`, revealing **Fokus-Tiefe (`focus_depth`, 0.0–1.0)** slider + **Tiefe invertieren (`invert_depth`)** toggle for disparity maps like Depth Anything / MiDaS, with clear note that AI Depth / Variant B plugs in here later).
   - **Focus Picker in `ExternalMap` Mode (Builder-Check Call):** Clicking/tapping the canvas samples the loaded `DepthMapBuf` at `(u, v)` and sets `focus_depth` directly; *"Fokus-Zone anzeigen"* draws the subtle amber crosshair only (no radial ellipse).
2. **Card: Chromatic Aberration (Laterale & LoCA)**
   - Enable checkbox + 5 preset pills.
   - Sliders: *Laterale Stärke (Spektral)*, *Rot / Cyan*, *Blau / Gelb*, *Randabfall*, *Longitudinale Fringes (Purple/Green)*, *Kanten-Schwellwert*, *Purple ↔ Grün Balance*.
   - Collapsible *Optisches Zentrum*: *Zentrum X / Y* (for authentic vintage decentering).

### 7.3 New `Defekte` Tab (Windows `tabs/defects.rs` & Android `ui/tabs/DefectsTab.kt`)
1. **Card: Kamera Light Leaks**
   - Enable checkbox + preset pills + **"🎲 Neu würfeln"** (increments/randomizes `seed`).
   - Edge selector pills (*Rechts*, *Links*, *Oben*, *Unten*, *Ecke OL*, *Ecke UR*, *Scharnier*, *Perforation*).
   - Sliders: *Intensität*, *Position*, *Breite/Tiefe*, *Farbtemperatur (Tiefrot ↔ Gold)*, *Streulicht-Saum*, *Organische Wolken*.
2. **Card: Film-Kratzer, Staub & Fussel**
   - Enable checkbox + preset pills + **"🎲 Neu würfeln"** (randomizes `seed`).
   - Polarity chips (*Auto*, *Hell (Negativ)*, *Dunkel (Dia)*, *Gemischt*).
   - Sliders: *Kratzer-Dichte*, *Kratzer-Stärke*, *Kratzer-Breite*, *Farb-Emulsionskratzer*, *Staub-Dichte*, *Härchen / Fussel*.

### 7.4 Android JNI Bridge Additions (`crates/spektrafilm-ffi/src/lib.rs` + `NativeBridge.kt`)
- Zero breaking changes to existing JNI functions (all new recipe fields ride inside the existing JSON recipe string).
- Add three small optional JNI functions for external grayscale depth map support:
  - `nativeLoadDepthMap(path: String): String` (loads & caches `DepthMapBuf` in `BridgeSession`)
  - `nativeClearDepthMap(): String` (clears cached depth map)
  - `nativeSampleDepthMap(u: Float, v: Float): Float` (samples normalized depth at `(u, v)` for tap-to-focus in `ExternalMap` mode; returns `-1f` if none loaded)
- `load_image_into_session` automatically clears any stale `depth_map` when loading a new photo.
- `BridgeSession` passes `depth_map.as_ref()` into both `render_preview_packet` and `export_full_res`.

---

## 8. Verification & Test Plan

1. **Identity & Backwards Compatibility (`cargo test --workspace`):**
   - Default `StudioRecipe` (`active = false` for all 3 new modules) produces bit-identical output to v0.2.0.
   - Old v0.2.0 JSON recipes without the new fields deserialize cleanly via `#[serde(default)]`.
   - `bake_lumix_lut` ignores spatial effects (bokeh/CA/leaks/scratches) and still produces smooth monotonic 3D `.cube` LUTs.
2. **Physical & Algorithmic Unit Tests:**
   - **Swirly Bokeh:** Sharp focus center stays unblurred (`MAE < 1e-4`); outer corners blur with tangential cat's-eye asymmetry; `SoapBubble` produces higher perimeter energy than center energy on a synthetic point light; `ExternalMap` keeps pixels at `depth == focus_depth` sharp while blurring distant pixels.
   - **Spectral Chromatic Aberration:** Neutral gray/white uniform field remains 100% color-neutral (energy-conserving normalized spectral weights); high-contrast vertical edge near corner shows smooth red/blue radial dispersion; axial LoCA produces magenta/purple fringe near bright specular edge without tinting flat bright regions.
   - **Light Leaks & Scratches:** Light leak increases linear brightness predominantly in red/orange along selected edge and reacts monotonically to `intensity`; deterministic seed gives reproducible output; different seeds change geometry; B&W film keeps scratches monochrome while color negative with `emulsion_color_scratches > 0` introduces colored micro-scratches.
   - **Seamless Tiling Parity:** Full-frame render vs `render_image_tiled` with ALL THREE new effects enabled simultaneously matches within tight tolerance (`max_abs_diff < 1e-3`, zero visible tile seam!).
3. **Cross-Platform Build & Smoke Verification:**
   - `cargo test --workspace` exits `0` (all existing 99 tests + all new unit/FFI tests pass).
   - Windows portable release built via `powershell.exe -ExecutionPolicy Bypass -File .\scripts\package_windows.ps1` and verified launching (`SpektrafilmStudio.exe`).
   - Android `arm64-v8a` APK built via `powershell.exe -ExecutionPolicy Bypass -File .\scripts\build_android.ps1` and verified containing updated `libspektrafilm_ffi.so`, profiles, and ICC profiles.

---

## 9. Left to the Builder

- Exact SplitMix64 hash constants, FBM octave frequencies, and spatial grid cell resolution (`32×32` vs `48×48`) for defect primitives.
- Exact visual styling tokens (badge colors, crosshair stroke alpha, slider decimal precision) matching existing `DarkroomTheme` / `theme.rs`.
- Exact sample-count ramp thresholds for Vogel-disk bokeh speed vs smoothness as long as preview stays snappy and full-res export has no visible banding.
