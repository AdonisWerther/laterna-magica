# Spektrafilm Studio v0.3.0 — Vintage Optics & Analog Defects Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add configurable Swirly/Vintage Bokeh (with extensible `DepthField`/`DepthEstimator` for future Variant B AI depth), realistic 7-tap spectral Lateral + Longitudinal Chromatic Aberration, and physical Analog Defects (pre-film spectral Light Leaks + post-film procedural Emulsion Scratches, Dust & Hair) across the shared Rust core, Windows `egui` Studio, Android Jetpack Compose app, CLI, and MCP server.

**Architecture:** Three pure-Rust `rayon`-parallel modules (`vintage_bokeh.rs`, `chromatic_aberration.rs`, `analog_defects.rs`) inside `crates/spektrafilm-studio` operate in linear `ITU-R BT.2020` with resolution-independent long-edge scaling and `FullFrameCoord` global coordinates so live previews and tiled 100%-resolution exports match seamlessly. All new recipe fields default to `active = false` (`#[serde(default)]`) inside `StudioRecipe`, preserving backwards compatibility and zero-ABI-break Android JSON bridging.

**Tech Stack:** Rust (`rayon`, `serde`, `image`, `anyhow`, `jni`), `eframe`/`egui` (Windows GUI), Kotlin + Jetpack Compose Material 3 (Android `arm64-v8a`), PowerShell 5.1 packaging scripts (`package_windows.ps1`, `build_android.ps1`).

**Spec:** [2026-12-25-vintage-optics-and-analog-defects-design.md](file:///C:/Users/LarsJ/.gemini/antigravity/scratch/spektrafilm-studio/docs/superpowers/specs/2026-12-25-vintage-optics-and-analog-defects-design.md)

## Global Constraints

- Repository root: `C:\Users\LarsJ\.gemini\antigravity\scratch\spektrafilm-studio`.
- Preserve 100% original resolution on export; preserve Adobe RGB (1998) default + sRGB selectable with embedded ICC; keep `SPEKTRAFILM_LICENSE.txt` unmodified.
- Keep `RECIPE_SCHEMA_VERSION = 1` and `#[serde(default)]` with `active = false` on all new recipe structs so v0.2.0 recipes produce bit-identical output.
- Keep `blas-src`/`cblas` excluded on Windows and Android; add no heavy external defocus/ONNX dependencies in v0.3.0.
- Run PowerShell 5.1 commands with `$ErrorActionPreference = 'Continue'`, WinLibs MinGW-w64 + Cargo on `PATH`, and `.ps1` scripts via `powershell.exe -ExecutionPolicy Bypass -File ...`.

## Review Focus

1. **Tiled vs. full-frame parity under Auto-Exposure + Light Leaks + large Bokeh + CA:** `render_image_tiled` with `auto_exposure = true` and all 3 new effects active must match full-frame `render_image` (`max_abs_diff < 2e-3`, zero tile seams or global exposure shift) — pinned in Task 5.
2. **Mismatched-resolution / inverted external depth maps & stale session cleanup:** An external depth map with a different aspect ratio/resolution and `invert_depth = true` must sample safely without panics and clear automatically when loading a new image — pinned in Tasks 2 & 7.
3. **Degenerate dimensions & extreme/HDR inputs:** `1×1` / `3×2` images, HDR linear values `> 1.5`, `falloff = 0.05`, `scratch_density = 1.0`, and `intensity = 2.0` must produce finite, non-negative RGB with no division-by-zero or panic — pinned in Tasks 2, 3 & 4.
4. **v0.2.0 recipe deserialization & Lumix 3D LUT baking isolation:** Legacy JSON lacking the new fields must deserialize cleanly; `bake_lumix_lut` must ignore active bokeh/CA/leaks/scratches and emit a clean, monotonic `.cube` LUT — pinned in Tasks 1 & 5.
5. **B&W vs. Color-Negative vs. Positive-Slide defect physics:** B&W films (`kodak_doublex`) with `emulsion_color_scratches = 1.0` must stay monochrome (`|R-G|, |G-B| < 1e-4` on gray input), while `DefectPolarity::Auto` must render dark defects on slide films (`fujifilm_provia_100f`) and bright defects on negative films (`kodak_portra_400`) — pinned in Task 4.

---

## File Map

| Crate / Area | Create | Modify |
|---|---|---|
| `crates/spektrafilm-studio` | `src/vintage_bokeh.rs`, `src/chromatic_aberration.rs`, `src/analog_defects.rs` | `src/recipe.rs`, `src/catalog.rs`, `src/engine.rs`, `src/tiled.rs`, `src/lut_bake.rs`, `src/lib.rs` |
| `crates/spektrafilm-cli` | — | `src/main.rs`, `src/mcp.rs` |
| `crates/spektrafilm-gui` | `src/tabs/defects.rs` | `src/state.rs`, `src/panels.rs`, `src/tabs/mod.rs`, `src/tabs/optics.rs`, `src/canvas.rs`, `src/main.rs` |
| `crates/spektrafilm-ffi` | — | `src/lib.rs` |
| `android/` | `.../ui/tabs/DefectsTab.kt` | `.../NativeBridge.kt`, `.../data/Models.kt`, `.../ui/StudioViewModel.kt`, `.../ui/components/StudioComponents.kt`, `.../ui/tabs/OpticsTab.kt`, `.../MainActivity.kt` |

---

### Task 1: Recipe Schema, `FullFrameCoord` & Catalog Presets

**Files:**
- Modify: `crates/spektrafilm-studio/src/recipe.rs`
- Modify: `crates/spektrafilm-studio/src/catalog.rs`
- Modify: `crates/spektrafilm-studio/src/engine.rs` (add `FullFrameCoord` struct)
- Modify: `crates/spektrafilm-studio/src/lib.rs` (re-exports)
- Test: `crates/spektrafilm-studio/tests/v03_schema_and_catalog.rs`

**Interfaces:**
- Produces in `recipe.rs`:
  - `BokehStyle` (`HeliosSwirl`, `Petzval`, `SoapBubble`, `Anamorphic`, `SoftVintage`)
  - `DepthSource` (`RadialZone`, `ExternalMap`, `AutoAi`)
  - `VintageBokehParams` (all fields from spec §5.1 incl. `focus_depth`, `invert_depth`; `Default` has `active: false`)
  - `ChromaticAberrationParams` (all fields from spec §5.2; `Default` has `active: false`)
  - `LightLeakEdge`, `LightLeakParams`, `DefectPolarity`, `ScratchDustParams`, `AnalogDefectsParams` (all fields from spec §5.3; `Default` has `active: false`)
  - `StudioRecipe` gains `#[serde(default)] pub vintage_bokeh: VintageBokehParams`, `pub chromatic_aberration: ChromaticAberrationParams`, `pub analog_defects: AnalogDefectsParams`.
- Produces in `engine.rs`:
  - `pub struct FullFrameCoord { pub full_width: u32, pub full_height: u32, pub origin_x: u32, pub origin_y: u32 }` with `FullFrameCoord::full(width: u32, height: u32) -> Self`.
- Produces in `catalog.rs`:
  - `BokehPreset`, `CaPreset`, `LightLeakPreset`, `ScratchPreset` (each with `id`, `label`, `description`, `params` and `apply_to_recipe(&self, recipe: &mut StudioRecipe)`).
  - `bokeh_presets() -> Vec<BokehPreset>` (5 presets), `ca_presets() -> Vec<CaPreset>` (5 presets), `light_leak_presets() -> Vec<LightLeakPreset>` (6 presets), `scratch_presets() -> Vec<ScratchPreset>` (5 presets).
  - 3 new entries appended to `starter_looks()` (*Helios 44-2 Swirl — Portra 400*, *Trioplan Seifenblasen — Provia Dia*, *8mm Projektor — Leak & Kratzer*).

- [ ] **Step 1: Write the failing test** (`crates/spektrafilm-studio/tests/v03_schema_and_catalog.rs`)
  - `test_legacy_v02_recipe_deserializes_with_inactive_v03_fx`: parses a minimal v0.2.0 JSON (`{"schema_version":1,"name":"Legacy","film_profile":"kodak_portra_400"}`), asserts `vintage_bokeh.active == false`, `chromatic_aberration.active == false`, `analog_defects.light_leaks.active == false`, `analog_defects.scratches.active == false`, and round-trips through `to_json_pretty` + `from_json_str`.
  - `test_v03_catalog_presets_and_starter_looks`: verifies counts (`bokeh_presets().len() == 5`, `ca_presets().len() == 5`, `light_leak_presets().len() == 6`, `scratch_presets().len() == 5`, `starter_looks().len() == 11`) and confirms applying each non-off preset activates its stage cleanly without failing `recipe.validate()`.
- [ ] **Step 2: Run test to verify it fails**
  - Run: `cargo test -p spektrafilm-studio --test v03_schema_and_catalog`
  - Expected: FAIL (missing structs and preset functions).
- [ ] **Step 3: Implement schema types, `FullFrameCoord`, catalog presets, and `lib.rs` re-exports**
  - Add all new structs/enums with `#[serde(default)]` and `#[serde(rename_all = "snake_case")]` to `recipe.rs`.
  - Add `FullFrameCoord` to `engine.rs`.
  - Add the 4 preset structs/builders and 3 new `StarterLook` entries to `catalog.rs`.
  - Export them from `lib.rs`.
- [ ] **Step 4: Run test to verify it passes**
  - Run: `cargo test -p spektrafilm-studio --test v03_schema_and_catalog`
  - Expected: PASS (2/2 tests).
- [ ] **Step 5: Commit**
  - `git add crates/spektrafilm-studio/src/recipe.rs crates/spektrafilm-studio/src/catalog.rs crates/spektrafilm-studio/src/engine.rs crates/spektrafilm-studio/src/lib.rs crates/spektrafilm-studio/tests/v03_schema_and_catalog.rs`
  - `git commit -m "feat(studio): add v0.3 vintage bokeh, CA, and analog defects recipe schema & presets"`

---

### Task 2: `vintage_bokeh.rs` — Mipmap-Filtered Swirly/Vintage Bokeh & Extensible `DepthField`

**Files:**
- Create: `crates/spektrafilm-studio/src/vintage_bokeh.rs`
- Modify: `crates/spektrafilm-studio/src/lib.rs` (declare `pub mod vintage_bokeh;` and re-export `DepthMapBuf`, `DepthEstimator`)
- Test: `crates/spektrafilm-studio/tests/v03_vintage_bokeh.rs`

**Interfaces:**
- Consumes: `VintageBokehParams`, `BokehStyle`, `DepthSource` (Task 1), `FullFrameCoord` (Task 1).
- Produces in `vintage_bokeh.rs`:
  - `pub struct DepthMapBuf { pub width: u32, pub height: u32, pub data: Vec<f32> }`
  - `impl DepthMapBuf`: `pub fn new(width: u32, height: u32, data: Vec<f32>) -> Result<Self>`, `pub fn from_image_file(path: &Path) -> Result<Self>`, `pub fn sample_bilinear(&self, u: f32, v: f32) -> f32`
  - `pub trait DepthEstimator: Send + Sync { fn estimate_depth(&self, linear_rec2020: &ImageBuf) -> Result<DepthMapBuf>; }`
  - `pub fn evaluate_coc(nx: f32, ny: f32, aspect: f32, params: &VintageBokehParams, depth_map: Option<&DepthMapBuf>) -> f32` (reused by `chromatic_aberration.rs`!)
  - `pub fn max_bokeh_radius_px(params: &VintageBokehParams, full_long: f32) -> u32` (reused by `tiled.rs`!)
  - `pub fn apply_vintage_bokeh(img: &ImageBuf, params: &VintageBokehParams, depth_map: Option<&DepthMapBuf>, coord: FullFrameCoord) -> ImageBuf`

- [ ] **Step 1: Write the failing tests** (`crates/spektrafilm-studio/tests/v03_vintage_bokeh.rs`)
  - `test_bokeh_inactive_is_identity`: returns bit-identical buffer when `active == false`.
  - `test_bokeh_sharp_center_preserved_and_corners_swirl`: on a `96×64` synthetic image with a sharp center checkerboard and corner point lights, center pixels (`d < focus_radius`) have `MAE < 1e-4`; `HeliosSwirl` produces a corner bokeh spot whose tangential spread exceeds its radial spread (`tangential_var > radial_var * 1.15`).
  - `test_soap_bubble_point_light_has_bright_rim`: on a dark `128×128` image with a single HDR point light `(2.5, 2.5, 2.5)` in the outer defocused region, `BokehStyle::SoapBubble` (`ring_strength = 0.9`) produces higher average energy in the outer ring (`0.65..1.0 * r_px`) than in the inner core (`0.0..0.35 * r_px`).
  - `test_external_depth_map_focus_plane_and_invert`: uses a `32×16` depth map (intentionally different aspect/resolution from a `64×64` photo!) with left half `z = 0.2`, right half `z = 0.9`; with `focus_depth = 0.2`, `invert_depth = false`, left stays sharp (`MAE < 1e-4`) and right blurs; flipping `invert_depth = true` with `focus_depth = 0.1` keeps right sharp and blurs left.
  - `test_auto_ai_fallback_and_degenerate_inputs`: verifies `DepthSource::AutoAi` gracefully falls back to `RadialZone` without panicking, and `1×1` / `3×2` HDR images with `falloff = 0.05` produce finite, non-negative RGB.
- [ ] **Step 2: Run test to verify it fails**
  - Run: `cargo test -p spektrafilm-studio --test v03_vintage_bokeh`
  - Expected: FAIL (module not defined).
- [ ] **Step 3: Implement `crates/spektrafilm-studio/src/vintage_bokeh.rs`**
  - Implement linear-BT.2020 `MipPyramid` (2× energy-conserving box downsample levels, trilinear sampling clamped safely to image bounds).
  - Implement precomputed Vogel-spiral unit-disk tables (32 / 48 / 72 / 96 taps), two-circle mechanical cat's-eye pupil clipping aligned along `r_hat`, tangential/radial astigmatism + anamorphic squeeze, spherical aberration `ring_strength` profile, linear specular `highlight_boost`, in-focus `coc_n` bleed protection, and `optical_vignette` via `rayon::par_rows_mut`.
- [ ] **Step 4: Run test to verify it passes**
  - Run: `cargo test -p spektrafilm-studio --test v03_vintage_bokeh`
  - Expected: PASS (5/5 tests).
- [ ] **Step 5: Commit**
  - `git add crates/spektrafilm-studio/src/vintage_bokeh.rs crates/spektrafilm-studio/src/lib.rs crates/spektrafilm-studio/tests/v03_vintage_bokeh.rs`
  - `git commit -m "feat(studio): implement mipmap-filtered vintage & swirly bokeh with pluggable DepthField"`

---

### Task 3: `chromatic_aberration.rs` — 7-Tap Spectral Lateral CA & Longitudinal LoCA

**Files:**
- Create: `crates/spektrafilm-studio/src/chromatic_aberration.rs`
- Modify: `crates/spektrafilm-studio/src/lib.rs` (declare `pub mod chromatic_aberration;`)
- Test: `crates/spektrafilm-studio/tests/v03_chromatic_aberration.rs`

**Interfaces:**
- Consumes: `ChromaticAberrationParams`, `VintageBokehParams`, `FullFrameCoord` (Task 1), `DepthMapBuf`, `evaluate_coc` (Task 2).
- Produces in `chromatic_aberration.rs`:
  - `pub fn max_ca_padding_px(params: &ChromaticAberrationParams, full_long: f32) -> u32` (reused by `tiled.rs`!)
  - `pub fn apply_chromatic_aberration(img: &ImageBuf, params: &ChromaticAberrationParams, bokeh: &VintageBokehParams, depth_map: Option<&DepthMapBuf>, coord: FullFrameCoord) -> ImageBuf`

- [ ] **Step 1: Write the failing tests** (`crates/spektrafilm-studio/tests/v03_chromatic_aberration.rs`)
  - `test_ca_inactive_is_identity`: bit-identical output when `active == false`.
  - `test_lateral_ca_preserves_neutral_gray_and_disperses_corner_edge`: uniform `(0.35, 0.35, 0.35)` image stays neutral everywhere (`max(|R-G|, |G-B|) < 1e-5`); a high-contrast vertical black/white edge near the right border shows measurable `R - B` separation at the edge while center remains clean.
  - `test_axial_loca_fringes_specular_edges_not_flat_sky`: on an image with a bright white square (`1.2`) against dark background (`0.02`), `axial_strength = 0.8` creates a purple/magenta fringe (`(R+B)/2 > G`) immediately along the dark side of the bright border, while the interior of a flat bright region stays neutral (`|R-G| < 1e-3`).
  - `test_ca_decentered_and_tiny_image_safe`: `1×1`, `3×2`, and decentered `(0.3, 0.7)` inputs never panic or emit `NaN`/negative values.
- [ ] **Step 2: Run test to verify it fails**
  - Run: `cargo test -p spektrafilm-studio --test v03_chromatic_aberration`
  - Expected: FAIL (module not defined).
- [ ] **Step 3: Implement `crates/spektrafilm-studio/src/chromatic_aberration.rs`**
  - Implement Pass A (7-tap normalized spectral radial dispersion along `d = (gx - cx, gy - cy)` with bilinear subpixel sampling and normalized per-channel weights summing to `1.0`).
  - Implement Pass B (fast separable Gaussian blur of highlight excess `max(0, luma - axial_threshold)` modulated by edge contrast and bokeh `coc` or radial weight, injecting purple/magenta & green/cyan axial fringes in linear BT.2020).
- [ ] **Step 4: Run test to verify it passes**
  - Run: `cargo test -p spektrafilm-studio --test v03_chromatic_aberration`
  - Expected: PASS (4/4 tests).
- [ ] **Step 5: Commit**
  - `git add crates/spektrafilm-studio/src/chromatic_aberration.rs crates/spektrafilm-studio/src/lib.rs crates/spektrafilm-studio/tests/v03_chromatic_aberration.rs`
  - `git commit -m "feat(studio): implement 7-tap spectral lateral CA and localized longitudinal LoCA"`

---

### Task 4: `analog_defects.rs` — Pre-Film Spectral Light Leaks & Post-Film Spatial-Grid Emulsion Scratches/Dust

**Files:**
- Create: `crates/spektrafilm-studio/src/analog_defects.rs`
- Modify: `crates/spektrafilm-studio/src/lib.rs` (declare `pub mod analog_defects;`)
- Test: `crates/spektrafilm-studio/tests/v03_analog_defects.rs`

**Interfaces:**
- Consumes: `LightLeakParams`, `LightLeakEdge`, `ScratchDustParams`, `DefectPolarity`, `FullFrameCoord` (Task 1).
- Produces in `analog_defects.rs`:
  - `pub fn apply_light_leaks(img: &ImageBuf, params: &LightLeakParams, coord: FullFrameCoord) -> ImageBuf`
  - `pub fn apply_scratches_and_dust(img: &ImageBuf, params: &ScratchDustParams, film_is_positive: bool, film_is_bw: bool, coord: FullFrameCoord) -> ImageBuf`

- [ ] **Step 1: Write the failing tests** (`crates/spektrafilm-studio/tests/v03_analog_defects.rs`)
  - `test_defects_inactive_are_identity`: both functions return bit-identical images when inactive.
  - `test_light_leak_warm_edge_monotonic_and_seed_deterministic`: `LightLeakEdge::Right` boosts linear `R > G > B` along the right border significantly more than the left border; higher `intensity` yields strictly higher mean brightness; identical seed gives bit-identical output, different seed alters pixel values.
  - `test_scratches_bw_monochrome_and_color_emulsion_channels`: on a uniform mid-gray `128×128` image with `emulsion_color_scratches = 1.0`, `scratch_density = 0.8`, `film_is_bw = true` yields strictly monochrome output (`max(|R-G|, |G-B|) < 1e-4`), whereas `film_is_bw = false` produces measurable chromatic emulsion scratches (`max(|R-G|) > 0.05`).
  - `test_scratches_auto_polarity_negative_vs_positive`: on a mid-gray image with `polarity = DefectPolarity::Auto`, `emulsion_color_scratches = 0.0`, `film_is_positive = false` (negative) increases mean luminance (bright scratches/dust), while `film_is_positive = true` (slide) decreases mean luminance (dark scratches/dust).
  - `test_defects_extreme_density_and_tiny_image_safe`: `1×1`, `3×2`, `scratch_density = 1.0`, `dust_density = 1.0`, `hair_fibers = 1.0`, `intensity = 2.0` produce finite, non-negative values without panicking.
- [ ] **Step 2: Run test to verify it fails**
  - Run: `cargo test -p spektrafilm-studio --test v03_analog_defects`
  - Expected: FAIL (module not defined).
- [ ] **Step 3: Implement `crates/spektrafilm-studio/src/analog_defects.rs`**
  - Implement seeded 4-octave smooth 2D gradient/value FBM + all 8 `LightLeakEdge` envelopes (incl. `SprocketEdge` periodic notches & `VerticalHingeBand`) + spectral warmth color mix in `apply_light_leaks`.
  - Implement deterministic primitive generator (vertical transport lines with dashed jitter, curved quadratic micro-scratches, irregular multi-lobe dust specks, tapered hair fibers) bucketed into a `32×32` spatial cell grid + layer-aware color/polarity compositing in `apply_scratches_and_dust`.
- [ ] **Step 4: Run test to verify it passes**
  - Run: `cargo test -p spektrafilm-studio --test v03_analog_defects`
  - Expected: PASS (5/5 tests).
- [ ] **Step 5: Commit**
  - `git add crates/spektrafilm-studio/src/analog_defects.rs crates/spektrafilm-studio/src/lib.rs crates/spektrafilm-studio/tests/v03_analog_defects.rs`
  - `git commit -m "feat(studio): implement pre-film spectral light leaks and spatial-grid emulsion scratches/dust"`

---

### Task 5: Pipeline Integration (`engine.rs`, `tiled.rs`, `lut_bake.rs`, `spektrafilm-cli` & MCP)

**Files:**
- Modify: `crates/spektrafilm-studio/src/engine.rs`
- Modify: `crates/spektrafilm-studio/src/tiled.rs`
- Modify: `crates/spektrafilm-studio/src/lut_bake.rs`
- Modify: `crates/spektrafilm-studio/src/lib.rs`
- Modify: `crates/spektrafilm-cli/src/main.rs`
- Modify: `crates/spektrafilm-cli/src/mcp.rs`
- Test: `crates/spektrafilm-studio/tests/v03_pipeline_and_tiling.rs`

**Interfaces:**
- Consumes: `vintage_bokeh`, `chromatic_aberration`, `analog_defects`, `FullFrameCoord`, `DepthMapBuf`.
- Produces in `engine.rs`:
  - `StudioEngine::render_image_with_context(&self, input_linear_rec2020: &ImageBuf, recipe: &StudioRecipe, store: &UserStore, max_dim: Option<u32>, force_backend: Option<ExportBackend>, coord: Option<FullFrameCoord>, depth_map: Option<&DepthMapBuf>) -> Result<RenderResult>`
  - `StudioEngine::render_file_to_file_with_depth(&self, input: &Path, output: &Path, recipe: &StudioRecipe, store: &UserStore, max_dim: Option<u32>, force_backend: Option<ExportBackend>, overwrite: bool, depth_map: Option<&DepthMapBuf>) -> Result<RenderSummary>`
  - Existing `render_image`, `render_image_with_origin`, and `render_file_to_file` delegate cleanly (100% backwards-compatible signatures!).
  - Auto-exposure hoisting: when `recipe.runtime.camera.auto_exposure` is true AND any pre-film stage (`vintage_bokeh`, `chromatic_aberration`, `light_leaks`) is active and `coord` is full-frame, measure AE once on `conditioned` *before* Bokeh/CA/Light Leaks and fold into `exposure_compensation_ev` with `auto_exposure = false` inside `run_spektrafilm_core`.
- Produces in `tiled.rs`:
  - `pub fn required_spatial_overlap(recipe: &StudioRecipe, full_long: f32) -> u32`
  - `pub fn render_image_tiled_with_depth(...) -> Result<RenderResult>` (with `render_image_tiled` delegating with `None` depth map). Measures AE once on `apply_preconditioning(input)` before tiling so full-frame and tiled exposure match identically!
- Produces in `spektrafilm-cli`:
  - `spektrafilm render --depth-map <PATH>` optional flag.
  - MCP `render_preview` & `render_full` optional `depth_map` string property enforced with `enforce_allowed_existing`.

- [ ] **Step 1: Write the failing integration tests** (`crates/spektrafilm-studio/tests/v03_pipeline_and_tiling.rs`)
  - `test_full_frame_vs_tiled_parity_with_all_v03_fx_and_auto_exposure`: renders a `160×120` synthetic gradient+highlight image with `auto_exposure = true`, `grain.active = false`, `vintage_bokeh.active = true` (`HeliosSwirl`, `blur_strength = 0.025`), `chromatic_aberration.active = true` (`lateral = 0.6`, `axial = 0.4`), `light_leaks.active = true` (`intensity = 0.8`), and `scratches.active = true` (`scratch_density = 0.6`, `dust_density = 0.5`) via both `render_image` and `render_image_tiled(..., tile_size=64, overlap=32)` and asserts `max_abs_diff < 2e-3` across all pixels (including tile seams!) and that light leak brightens the leak side even with `auto_exposure = true`.
  - `test_lumix_lut_bake_strips_all_v03_spatial_fx`: bakes two `9³` Lumix `.cube` LUTs from identical film recipe — one with all v0.3 FX off, one with Bokeh + CA + Light Leaks + Scratches all enabled at high intensity — and asserts the two LUT tables are bit-identical (`max_diff < 1e-6`).
  - `test_mode3_lut_plus_analog_optics_applies_v03_fx`: verifies Mode 3 runs Bokeh, CA, Light Leaks, and Scratches cleanly.
- [ ] **Step 2: Run test to verify it fails**
  - Run: `cargo test -p spektrafilm-studio --test v03_pipeline_and_tiling`
  - Expected: FAIL (stages not wired / parity fails).
- [ ] **Step 3: Implement pipeline wiring in `engine.rs`, `tiled.rs`, `lut_bake.rs`, and `--depth-map` in `spektrafilm-cli`**
  - Wire pre-film Stages 2–4 & post-film Stage 7 in `engine.rs`, plus AE hoisting and film-type (`is_positive`, `is_bw`) resolution for `apply_scratches_and_dust`.
  - Update `tiled.rs` with `required_spatial_overlap`, dynamic `effective_tile` up to 2560, pre-conditioned full-frame AE measurement, and `FullFrameCoord` + `depth_map` forwarding.
  - Disable all 4 v0.3 spatial flags in `lut_bake.rs`.
  - Add `--depth-map` to `spektrafilm-cli` `Render` subcommand and `depth_map` to MCP `render_preview`/`render_full` (with `enforce_allowed_existing`).
- [ ] **Step 4: Run workspace tests to verify everything passes**
  - Run: `cargo test --workspace`
  - Expected: PASS (all existing 99 tests + all new v0.3 tests pass).
- [ ] **Step 5: Commit**
  - `git add crates/spektrafilm-studio/ crates/spektrafilm-cli/`
  - `git commit -m "feat(engine,cli): wire v0.3 vintage optics & analog defects into 3-mode pipeline, tiled export, LUT bake, and CLI/MCP"`

---

### Task 6: Windows Studio UI (`crates/spektrafilm-gui`)

**Files:**
- Create: `crates/spektrafilm-gui/src/tabs/defects.rs`
- Modify: `crates/spektrafilm-gui/src/state.rs`
- Modify: `crates/spektrafilm-gui/src/panels.rs`
- Modify: `crates/spektrafilm-gui/src/tabs/mod.rs`
- Modify: `crates/spektrafilm-gui/src/tabs/optics.rs`
- Modify: `crates/spektrafilm-gui/src/canvas.rs`
- Modify: `crates/spektrafilm-gui/src/main.rs`

**Interfaces:**
- Consumes: Task 1–5 APIs (`bokeh_presets`, `ca_presets`, `light_leak_presets`, `scratch_presets`, `DepthMapBuf`, `render_image_tiled_with_depth`, `render_image_with_context`).
- Produces in `spektrafilm-gui`:
  - `InspectorTab::Defects` ("Defekte") placed between `Scanner` and `Lut`, enabled in all 3 workflow modes.
  - `StudioAppState` gains `focus_pick_mode: bool`, `show_focus_overlay: bool`, `depth_map_name: Option<String>`, `export_progress: Option<f32>`.
  - `PanelAction` gains `LoadDepthMapDialog`, `ClearDepthMap`.
  - `WorkerMsg` gains `ExportProgress(f32)`.
  - `canvas::show_canvas` handles Shift+Click or `focus_pick_mode` click to update `(focus_x, focus_y)` (and sample `depth_map` in `ExternalMap` mode) + renders subtle amber crosshair & dashed focus ellipse when `show_focus_overlay && vintage_bokeh.active`.
  - `main.rs` holds `depth_map: Option<(PathBuf, Arc<DepthMapBuf>)>` (auto-cleared in `ImageLoaded`), passes it to preview, tiled Windows export (`max(w, h) > 2560`, `tile_size = 2048`), and `--depth-map` on `spektrafilm-f64.exe`, plus renders compact status-bar export progress + Cancel button.

- [ ] **Step 1: Add unit test for new GUI tab & state helpers** in `crates/spektrafilm-gui/src/state.rs` (or `tests/`)
  - Verify `InspectorTab::ALL.len() == 8`, `InspectorTab::Defects.label() == "Defekte"`, and switching to `WorkflowMode::LutPlusAnalogOptics` keeps `InspectorTab::Defects` active (does not redirect away).
- [ ] **Step 2: Implement `tabs/defects.rs`, `tabs/optics.rs` additions, `state.rs`, `panels.rs`, `canvas.rs`, and `main.rs` wiring**
  - Match existing darkroom card styling (`section_card`, `pill_button`, `studio_slider_f32`), German labels, tooltips, and double-click/↺ reset affordances.
  - Include 🎲 **Neu würfeln** buttons on Light Leaks and Scratches cards (using deterministic wrapping step or timestamp seed mix).
- [ ] **Step 3: Build & test workspace + package Windows smoke check**
  - Run: `cargo test --workspace`
  - Expected: PASS (Exit 0).
- [ ] **Step 4: Commit**
  - `git add crates/spektrafilm-gui/`
  - `git commit -m "feat(gui): add Defekte tab, Vintage Bokeh & CA controls, focus picker, and tiled export progress"`

---

### Task 7: Android JNI Bridge & Jetpack Compose UI (`crates/spektrafilm-ffi`, `android/`) + Full Release Verification

**Files:**
- Modify: `crates/spektrafilm-ffi/src/lib.rs`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/NativeBridge.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/data/Models.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/StudioViewModel.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/components/StudioComponents.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/tabs/OpticsTab.kt`
- Create: `android/app/src/main/java/de/spektrafilm/studio/ui/tabs/DefectsTab.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/MainActivity.kt`

**Interfaces:**
- Consumes: Task 1–5 Rust core (`bokeh_presets`, `ca_presets`, `light_leak_presets`, `scratch_presets`, `DepthMapBuf`, `render_image_with_context`, `render_image_tiled_with_depth`).
- Produces in `spektrafilm-ffi` & `NativeBridge.kt`:
  - Catalog JSON gains `bokeh_presets`, `ca_presets`, `light_leak_presets`, `scratch_presets`.
  - Pure-Rust & JNI functions:
    - `load_depth_map_into_session(path: &Path) -> Result<Value>` / `nativeLoadDepthMap(path: String): String`
    - `clear_depth_map_in_session() -> Result<Value>` / `nativeClearDepthMap(): String`
    - `sample_depth_map_in_session(u: f32, v: f32) -> f32` / `nativeSampleDepthMap(u: Float, v: Float): Float`
  - `load_image_into_session` clears `sess.depth_map = None`.

- [ ] **Step 1: Add FFI unit test in `crates/spektrafilm-ffi/src/lib.rs`**
  - `test_ffi_v03_depth_map_and_analog_defects_full_res_export`: verifies catalog contains all 4 new preset arrays, loads a synthetic image + synthetic grayscale depth map, samples depth at `(0.2, 0.5)` and `(0.8, 0.5)`, renders preview & tiled 100% full-res export with Bokeh (`ExternalMap`), CA, Light Leaks, and Scratches active, and confirms loading a second image clears `depth_map` (`sample_depth_map_in_session` returns `-1.0`).
- [ ] **Step 2: Implement FFI updates (`crates/spektrafilm-ffi/src/lib.rs`) and verify `cargo test --workspace`**
  - Run: `cargo test --workspace`
  - Expected: PASS (Exit 0).
- [ ] **Step 3: Implement Android Compose updates** (`NativeBridge.kt`, `Models.kt`, `StudioViewModel.kt`, `StudioComponents.kt`, `OpticsTab.kt`, `DefectsTab.kt`, `MainActivity.kt`)
  - Add `AndroidStudioTab.Defects("Defekte")` between `Scanner` and `Lut`.
  - Add Vintage Bokeh & CA cards in `OpticsTab.kt` (matching Windows controls + SAF depth-map picker + `focus_depth` & `invert_depth`).
  - Create `DefectsTab.kt` with Light Leaks & Scratches/Dust cards + 🎲 Neu würfeln buttons.
  - Enhance `ZoomableCompareCanvas` with tap-to-focus when `focusPickMode` is active + subtle amber crosshair/focus ellipse overlay while keeping pinch-zoom and press-and-hold Original compare intact.
- [ ] **Step 4: Build & verify BOTH Windows portable bundle and Android `arm64-v8a` APK**
  - Run: `cargo test --workspace` (confirm 100% pass).
  - Run: `powershell.exe -ExecutionPolicy Bypass -File .\scripts\package_windows.ps1` and verify `dist\SpektrafilmStudio-win64\SpektrafilmStudio.exe` launches cleanly (`GUI_ALIVE`).
  - Run: `powershell.exe -ExecutionPolicy Bypass -File .\scripts\build_android.ps1` and verify `dist\SpektrafilmStudio-android-arm64.apk` contains updated `lib/arm64-v8a/libspektrafilm_ffi.so`, `assets/spektrafilm_data/profiles/*.json`, and `AdobeCompat-v4.icc`.
- [ ] **Step 5: Commit & Tag**
  - `git add crates/spektrafilm-ffi/ android/`
  - `git commit -m "feat(android): add Defekte tab, Vintage Bokeh & CA UI, tap-to-focus, and depth-map JNI bridge"`
  - `git tag v0.3.0-vintage-optics-defects`
