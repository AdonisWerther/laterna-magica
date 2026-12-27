# Hybrid Analog Reference Look Match Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add 100 % offline Hybrid Analog Reference Look Match (color/tonal curve + noise-compensated optical softness/blur + film grain + halation + Top-3 Spektrafilm matching + portable OKLab residual color grade + Lumix S9 `.cube` export) to Laterna Magica across shared Rust core, Windows `egui 0.31`, Android Jetpack Compose + JNI, CLI, MCP, and 5-language i18n.

**Architecture:** A new `crates/spektrafilm-studio/src/reference_match/` module decomposes a single reference photograph into OKLab color/tonal, noise-compensated FFT/edge-spread softness, flat-patch grain, and edge-halation signatures, matches them in two stages against a cached scene-neutral `16×16` probe bank of all bundled+overlay Spektrafilm profiles (strictly honoring positive direct-scan vs. negative print-paper physics), and fits a strictly pointwise, portable `ReferenceGradeParams` stage embedded in `StudioRecipe` (Stage 5b, right after film/LUT and before scanner noise/scratches/paper frame). Windows, Android (via JSON-enveloped JNI), CLI, and MCP all invoke the exact same shared Rust engine and recomposition logic.

**Tech Stack:** Rust 1.85 / edition 2024 (`rayon`, `rustfft`, `serde`, `egui 0.31`, `jni`), Kotlin / Jetpack Compose (JDK 17, Gradle 8.11.1, Android SDK 35, NDK 27.3), 5-language JSON i18n (`DE`/`EN`/`FR`/`ES`/`IT`).

**Spec:** `docs/superpowers/specs/2026-12-27-analog-reference-match-design.md`

## Global Constraints

- Keep `RECIPE_SCHEMA_VERSION = 1`; new `StudioRecipe::reference_grade: ReferenceGradeParams` MUST use `#[serde(default)]` with `active: false` so all v1.0 recipes/presets deserialize identically.
- Restrict `scan_film = true` strictly to `is_positive` stocks (21 bundled stocks); all 47 color negatives and 7 B&W negatives MUST use `scan_film = false` paired with a valid print paper profile.
- For printed negatives (`scan_film == false`), keep `enlarger.print_exposure_compensation = true` and optimize `enlarger.print_exposure` (`camera.exposure_compensation_ev = 0.0`); optimize `camera.exposure_compensation_ev` only for positive slides (`scan_film == true`). Enable `scanner.black_correction = true` whenever setting `scanner.black_level`.
- Fit darkroom knobs and `ReferenceGradeParams` strictly against the scene-neutral `16×16` probe chart (never against the open target photo's pixel colors), so presets and Lumix S9 `.cube` LUTs stay 100 % portable and target-invariant.
- `ReferenceGradeParams` runs at Stage 5b (after Stage 5 core film/LUT, before Stage 6 `scanner_fx`, Stage 7 `scratches`, Stage 8 `paper_frame`), is strictly pixel-pointwise (`0 px` tile overlap in `tiled.rs`), and stays enabled in `lut_bake.rs`.
- Downscale reference photos immediately (`<= 1200 px` softness/grain, `<= 512 px` color/halation; untagged fallback `WorkingColorSpace::Srgb`) and discard full-res buffers right after analysis (keep only `<= 320 px` UI thumbnail).
- Sanitize every float in `ReferenceGradeParams` with `.is_finite()` before clamping; zero `NaN`/panics on degenerate inputs.
- Keep `blas-src`/`cblas` excluded on Windows and Android; keep all 4 license files untouched; keep smoked-glass shadow-free defaults (`glass_ui = true`, `tactile_shadows = false`); keep all 5 `data/i18n/*.json` files sorted UTF-8 (no BOM) with identical keys and `{placeholder}` tokens; pass `layout_scaling` at `0 px` overflow across all 10 tabs × 5 languages × 3 viewports.
- On Windows PowerShell 5.1, prepend Rust + WinLibs MinGW-w64 to `$env:PATH`, set `$ErrorActionPreference = 'Continue'`, never use `&&`, and run packaging scripts with `powershell.exe -ExecutionPolicy Bypass -File ...`.

## Review Focus

1. **Cross-motif color bleed (warm orange/urban reference → pure green foliage target):** Applying a warm-tinted reference with 0 % green coverage to a pure green target must keep foliage in the green OKLab hue quadrant (`a < 0`, `b > 0`) with zero solarization, channel inversion, or negative/NaN RGB → pinned in Task 3 (`test_cross_motif_green_foliage_stays_green`).
2. **Grain-fools-sharpness inversion (grainy soft vintage scan):** A blurred reference with heavy additive/film grain must still score softer (`sharpness_score` strictly lower) than a clean sharp digital reference → pinned in Task 2 (`test_grainy_blurred_reference_still_scores_softer_than_clean_sharp`).
3. **Degenerate / hostile inputs (1×1, solid black/white/gray, NaN/Inf JSON fields, non-monotonic knots):** Neither analysis nor `apply_reference_grade` may panic, divide by zero, invert tones, or emit non-finite pixels → pinned in Task 1 (`test_grade_sanitizes_nan_and_non_monotonic_knots`) and Task 2 (`test_analyze_degenerate_inputs_never_panic_and_stay_finite`).
4. **Ghost B&W / stock-specific grade after manual film switch or `"Original"`:** Selecting `"none"` (`Original`) or another film stock in the `Film` tab must automatically clear `reference_grade.active = false` so `"Original"` returns to `is_pure_passthrough() == true` and Portra 400 is never silently desaturated → pinned in Task 5 (`test_manual_film_change_and_original_clear_reference_grade`).
5. **Target-dependent `.cube` LUT drift & tiled export seam mismatch:** Baking a Lumix S9 `.cube` LUT from a matched reference must yield identical entries regardless of the open target photo, and tiled rendering (`render_image_tiled`) with active `reference_grade` must match full-frame rendering within `1e-4` → pinned in Task 1 (`test_reference_grade_tiled_matches_full_frame_and_bakes_into_lut`) and Task 3 (`test_matched_lut_is_invariant_to_open_target_photo`).

---

### Task 1: OKLab Color Science & Pointwise `ReferenceGradeParams` Pipeline Integration

**Files:**
- Create: `crates/spektrafilm-studio/src/reference_match/mod.rs`
- Create: `crates/spektrafilm-studio/src/reference_match/oklab.rs`
- Create: `crates/spektrafilm-studio/src/reference_match/grade.rs`
- Modify: `crates/spektrafilm-studio/src/recipe.rs` (add `ReferenceGradeParams`, wire into `StudioRecipe`, `neutral_original()`, `is_pure_passthrough()`)
- Modify: `crates/spektrafilm-studio/src/engine.rs` (add Stage 5b `reference_match::apply_reference_grade`)
- Modify: `crates/spektrafilm-studio/src/lut_bake.rs` (verify `reference_grade` remains active while spatial stages stay off)
- Modify: `crates/spektrafilm-studio/src/lib.rs` (export `reference_match`, `ReferenceGradeParams`, `apply_reference_grade`)
- Test: `crates/spektrafilm-studio/src/reference_match/grade.rs` (`#[cfg(test)]`) and `crates/spektrafilm-studio/src/reference_match/oklab.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `spektrafilm_math::colorspace::{REC2020_TO_XYZ_F64, XYZ_TO_SRGB_F64, SRGB_TO_XYZ_F64, XYZ_TO_REC2020_F64, convert_rgb_linear}`, `spektrafilm_math::image::ImageBuf`, `spektrafilm_math::precision::{from_f64, to_f64}`.
- Produces:
  - `ReferenceGradeParams` (with `Default` identity, `#[serde(default)]`, `is_effective(&self) -> bool`, `sanitized(&self) -> Self`)
  - `oklab::linear_rec2020_to_oklab(rgb: [f64; 3]) -> [f64; 3]`
  - `oklab::oklab_to_linear_rec2020_gamut_safe(lab: [f64; 3]) -> [f64; 3]`
  - `grade::apply_reference_grade(img: &ImageBuf, params: &ReferenceGradeParams) -> ImageBuf`
  - `grade::eval_reference_grade_pixel(rgb_2020: [f64; 3], params: &ReferenceGradeParams) -> [f64; 3]`

- [ ] **Step 1: Write failing unit & integration tests for OKLab round-trip, `ReferenceGradeParams` sanitization, tiled parity, and LUT baking**

In `crates/spektrafilm-studio/src/reference_match/oklab.rs` and `grade.rs`:
- `test_oklab_rec2020_roundtrip_and_gamut_clip`: Verify `linear_rec2020_to_oklab` → `oklab_to_linear_rec2020_gamut_safe` max abs error `< 1e-5` on an 8×8×8 sRGB-in-Rec.2020 grid, and extreme out-of-gamut OKLab `[0.5, 0.45, -0.45]` maps to finite, non-negative Rec.2020 RGB.
- `test_grade_identity_and_zero_strength_passthrough`: Active identity `ReferenceGradeParams` at `strength = 1.0` matches input within `1e-5`; arbitrary non-identity grade at `strength = 0.0` or `active = false` returns bit-identical buffer; v1.0 JSON without `"reference_grade"` deserializes with `active == false` and `StudioRecipe::neutral_original().is_pure_passthrough() == true`.
- `test_grade_sanitizes_nan_and_non_monotonic_knots`: Passing `NaN`/`Inf` in `strength`, `luma_knots`, `shadow_tint`, `chroma_matrix`, `hue_shift_rad`, and reversed `luma_knots` produces strictly finite, non-negative, monotonically non-decreasing gray ramp output.
- `test_reference_grade_tiled_matches_full_frame_and_bakes_into_lut`: Render a 96×64 gradient image with a warm split-tone + lifted-black `ReferenceGradeParams` through `render_image` vs. `render_image_tiled(..., tile_size = 32, overlap = 8)` and assert `max_abs_diff < 1e-4`; bake a 17³ `.cube` LUT via `bake_lumix_lut` and assert the LUT output at midgray reflects the `ReferenceGradeParams` shift (differs from identity LUT by `> 0.02`).

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p spektrafilm-studio reference_match`
Expected: FAIL (module/types do not exist yet).

- [ ] **Step 3: Implement `oklab.rs`, `ReferenceGradeParams` in `recipe.rs`, `grade.rs`, Stage 5b in `engine.rs`, and exports in `lib.rs`**

- `oklab.rs`: Implement Björn Ottosson's exact linear-sRGB ↔ OKLab cube-root matrices chained with `REC2020_TO_XYZ_F64`/`XYZ_TO_SRGB_F64` (with smooth highlight compression above `1.0` and inverse expansion so HDR highlights stay smooth, and binary-search chroma pullback into non-negative Rec.2020 gamut).
- `recipe.rs`: Add `ReferenceGradeParams` with all exact spec fields (`active`, `strength = 0.45`, `reference_name`, `luma_knots = [0.0, 0.125, ..., 1.0]`, `shadow_tint`, `midtone_tint`, `highlight_tint`, `chroma_matrix = [[1,0],[0,1]]`, `sat_shadow/mid/highlight = 1.0`, `hue_shift_rad = [0; 6]`, `hue_sat_gain = [1; 6]`). Add `pub reference_grade: ReferenceGradeParams` to `StudioRecipe`, disable in `neutral_original()`, and gate `is_pure_passthrough()` on `!self.reference_grade.is_effective()`.
- `grade.rs`: Implement `ReferenceGradeParams::sanitized()` enforcing finite checks, monotonic `luma_knots` (`>= prev + 0.015`, clamped `[0.0, 1.0]`), tint clamps `[-0.045, 0.045]`, `chroma_matrix` clamps, `sat_*` clamps `[0.0, 1.55]`, `hue_shift_rad` clamps `[-0.24, 0.24]`, `hue_sat_gain` clamps `[0.75, 1.32]`. Implement `apply_reference_grade` parallelized with `rayon` using smooth 3-zone weights (`shadow`/`mid`/`highlight`), 2×2 chroma matrix, zone saturation, cosine-blended 6-sector hue shift/gain, zone split-tint, and linear OKLab blend by `strength`.
- `engine.rs`: Call `result_img = reference_match::apply_reference_grade(&result_img, &effective_recipe.reference_grade);` right after Stage 5 and before Stage 6 (`scanner_fx`), leaving `lut_bake.rs` keeping `reference_grade` intact.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p spektrafilm-studio`
Expected: PASS (all existing + new Task 1 tests pass).

- [ ] **Step 5: Commit**

```powershell
git add crates/spektrafilm-studio/src/reference_match crates/spektrafilm-studio/src/recipe.rs crates/spektrafilm-studio/src/engine.rs crates/spektrafilm-studio/src/lib.rs
git commit -m "feat(studio): add OKLab color science and pointwise ReferenceGradeParams stage"
```

---

### Task 2: Blind Single-Image Reference Analyzer (`analyze.rs`)

**Files:**
- Create: `crates/spektrafilm-studio/src/reference_match/analyze.rs`
- Modify: `crates/spektrafilm-studio/src/reference_match/mod.rs`
- Modify: `crates/spektrafilm-studio/src/lib.rs` (re-export `ReferenceSignature`, `ColorSignature`, `SharpnessSignature`, `GrainSignature`, `HalationSignature`, `analyze_reference_image`, `measure_sharpness_score`)
- Test: `crates/spektrafilm-studio/src/reference_match/analyze.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `oklab::linear_rec2020_to_oklab`, `rustfft::FftPlanner`, `spektrafilm_math::image::ImageBuf`, `engine::resize_max_dim`.
- Produces:
  - `ColorSignature` (`is_monochrome`, `luma_quantiles: [f32; 9]`, `shadow_tint: [f32; 2]`, `midtone_tint: [f32; 2]`, `highlight_tint: [f32; 2]`, `chroma_zones: [f32; 3]`, `chroma_cov: [[f32; 2]; 2]`, `hue_coverage: [f32; 6]`, `hue_mean_offset_rad: [f32; 6]`, `hue_median_chroma: [f32; 6]`)
  - `SharpnessSignature` (`median_edge_width_norm: f32`, `hf_mf_ratio: f32`, `sharpness_score: f32`, `bloom_strength: f32`)
  - `GrainSignature` (`grain_rms_luma: f32`, `grain_chroma_ratio: f32`, `grain_clump_scale: f32`, `flat_block_count: usize`)
  - `HalationSignature` (`red_orange_excess: f32`, `halation_detected: bool`, `halation_strength: f32`)
  - `ReferenceSignature` (all 4 signatures + `reference_name: String`, `source_width: u32`, `source_height: u32`)
  - `analyze_reference_image(ref_linear_rec2020: &ImageBuf, ref_name: &str) -> ReferenceSignature`
  - `analyze_color_signature(img_linear_rec2020: &ImageBuf) -> ColorSignature` (reused by `profile_bank.rs` & `matcher.rs`!)
  - `measure_sharpness_score(img_linear_rec2020: &ImageBuf) -> f32`

- [ ] **Step 1: Write failing analyzer tests covering softness, grain-fools-sharpness, grain chroma/scale, B&W+sepia, halation, and degenerate inputs**

In `crates/spektrafilm-studio/src/reference_match/analyze.rs`:
- `test_sharp_vs_blurred_edge_spread_and_mtf`: Synthesize a 256×256 checkerboard/step-edge test pattern and a Gaussian-blurred copy (`sigma = 2.5 px`); assert `blurred.sharpness.median_edge_width_norm > sharp.sharpness.median_edge_width_norm * 1.4` and `blurred.sharpness.sharpness_score < sharp.sharpness.sharpness_score - 0.15`.
- `test_grainy_blurred_reference_still_scores_softer_than_clean_sharp`: Add deterministic midtone Gaussian grain (`sigma = 0.045`) onto the `sigma = 2.5 px` blurred pattern; assert its `sharpness.sharpness_score` remains strictly lower than the clean sharp pattern (`grainy_blurred < clean_sharp - 0.10`) while `grain.grain_rms_luma > 0.025`.
- `test_grain_chroma_vs_monochrome_and_clump_scale`: Compare clean midgray, monochrome grain, color grain, and 2×-clumped coarse grain; assert `color.grain_chroma_ratio > mono.grain_chroma_ratio * 1.5` and `coarse.grain_clump_scale > fine.grain_clump_scale`.
- `test_monochrome_sepia_and_color_detection`: Pure neutral B&W and sepia-toned B&W (`R > G > B` uniform tint) both yield `color.is_monochrome == true`; colorful RGB gradient yields `color.is_monochrome == false`.
- `test_halation_red_orange_fringe_detection`: Bright white square on dark gray background with a red-orange 6 px halo yields `halation.halation_detected == true && halation.halation_strength > 0.25`; identical image without red halo yields `halation.halation_detected == false`.
- `test_analyze_degenerate_inputs_never_panic_and_stay_finite`: Run `analyze_reference_image` on `1×1`, `8×8` solid black, `16×16` solid white, and `32×32` solid 50 % gray; assert every numeric field in `ReferenceSignature` is finite (`is_finite()`).

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p spektrafilm-studio reference_match::analyze`
Expected: FAIL (`analyze` module missing).

- [ ] **Step 3: Implement `analyze.rs`**

Implement all 4 analyzers strictly per Spec Section 5.3:
- Downscale color/halation working buffer to `<= 512 px`; downscale softness/grain working buffer to `1200 px` only if `long_edge > 1400` (keeping native pixels when `<= 1400` and normalizing spatial metrics by `analysis_long_edge`).
- Estimate flat-block (`16×16` bilinear-plane-detrended bottom 15 % midtone blocks) grain MAD + flat-patch radial noise PSD $P_{\text{noise}}(f)$ via `rustfft` FIRST, then subtract $P_{\text{noise}}(f)$ when computing textured `32×32` Hann-windowed radial MTF ratio (`hf_mf_ratio`), and combine with 13-tap perpendicular 10%→90% ESF rise width (`median_edge_width_norm`) into `sharpness_score` (`0..1`).
- Implement highlight diffusion bloom (`bloom_strength`), 3-zone trimmed OKLab split-toning, 2×2 chroma covariance, 6-sector cosine-blended hue histogram, sepia-aware monochrome detector, and highlight-adjacent red-orange excess halation detector.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p spektrafilm-studio reference_match::analyze`
Expected: PASS (all 6 tests green).

- [ ] **Step 5: Commit**

```powershell
git add crates/spektrafilm-studio/src/reference_match crates/spektrafilm-studio/src/lib.rs
git commit -m "feat(studio): implement blind analog reference analyzer (color, MTF/blur, grain, halation)"
```

---

### Task 3: Cached `ProfileColorBank`, Two-Stage Inverse Matcher & Recipe Composition

**Files:**
- Create: `crates/spektrafilm-studio/src/reference_match/profile_bank.rs`
- Create: `crates/spektrafilm-studio/src/reference_match/matcher.rs`
- Modify: `crates/spektrafilm-studio/src/reference_match/mod.rs`
- Modify: `crates/spektrafilm-studio/src/lib.rs` (re-export `ReferenceTransferControls`, `ReferenceMatchCandidate`, `ReferenceMatchOptions`, `ReferenceMatchReport`, `match_reference_look`, `compose_matched_recipe`)
- Test: `crates/spektrafilm-studio/src/reference_match/matcher.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `StudioEngine`, `UserStore`, `catalog::{apply_stock_physical_defaults, stock_rms_granularity}`, `analyze::{analyze_color_signature, measure_sharpness_score, ReferenceSignature, ColorSignature}`, `grade::{ReferenceGradeParams, apply_reference_grade}`, `lut_bake::bake_lumix_lut`.
- Produces:
  - `ReferenceTransferControls` (`color_fidelity: f32`, `apply_softness: bool`, `softness_amount: f32`, `apply_grain_halation: bool`, `grain_halation_amount: f32`; `Default`: `0.45`, `true`, `1.0`, `true`, `1.0`)
  - `ReferenceMatchOptions` (`max_candidates: usize` default `3`, `include_approximate: bool` default `true`, `use_disk_cache: bool` default `true`)
  - `ReferenceMatchCandidate` (`rank: usize`, `film_id: String`, `film_name: String`, `print_profile: Option<String>`, `print_name: Option<String>`, `scan_film: bool`, `score_pct: f32`, `is_bw: bool`, `is_positive: bool`, `darkroom_recipe: StudioRecipe`, `softness_delta: f32`, `bloom_strength: f32`, `estimated_grain_rms: f32`, `estimated_grain_chroma: f32`, `estimated_grain_clump: f32`, `estimated_halation_strength: f32`, `reference_grade: ReferenceGradeParams`)
  - `ReferenceMatchReport` (`signature: ReferenceSignature`, `target_sharpness_score: Option<f32>`, `candidates: Vec<ReferenceMatchCandidate>`, `elapsed_ms: u64`)
  - `profile_bank::build_neutral_probe_chart() -> ImageBuf` (`16×16` neutral 256-patch probe)
  - `match_reference_look(engine: &StudioEngine, store: &UserStore, ref_sig: &ReferenceSignature, target_img: Option<&ImageBuf>, options: &ReferenceMatchOptions) -> Result<ReferenceMatchReport>`
  - `compose_matched_recipe(candidate: &ReferenceMatchCandidate, controls: &ReferenceTransferControls, current_recipe: &StudioRecipe) -> StudioRecipe`

- [ ] **Step 1: Write failing matcher tests (negative/positive physics, Reala 100 & HP5 round-trip, cross-motif green safety, LUT target-invariance, live recomposition)**

In `crates/spektrafilm-studio/src/reference_match/matcher.rs` (loading real repo `../../data` directory):
- `test_negative_positive_physics_and_darkroom_knobs`: Run `match_reference_look` on both a color image and a B&W image; assert every returned negative candidate has `scan_film == false`, `print_profile.is_some()`, `darkroom_recipe.runtime.enlarger.print_exposure_compensation == true`, and `darkroom_recipe.runtime.camera.exposure_compensation_ev == 0.0`, while every positive slide candidate has `scan_film == true`.
- `test_self_recognition_reala_100_and_ilford_hp5`: Render a synthetic colorful 256×256 scene through `fujifilm_reala_100` (with `lens_blur_um = 10.0`, grain active) and through `ilford_hp5_plus`; run `analyze_reference_image` + `match_reference_look` → assert color reference yields 3 color candidates (`is_bw == false`) and applying candidate #1 reduces OKLab color+tonal distance to the reference by `> 40 %` vs. raw ungraded target; assert HP5 reference yields 3 B&W candidates (`is_bw == true`) with monochrome output (`C95 < 0.03`).
- `test_cross_motif_green_foliage_stays_green`: Build a purely warm orange/skin reference image (0 % green pixels) and a purely green foliage target image (`R=0.12, G=0.45, B=0.10`); match and compose with default `controls` (`color_fidelity = 0.45`) and render the green target → assert mean OKLab of rendered foliage stays firmly green (`a < -0.025`, `b > 0.02`) with zero NaN or negative RGB channels.
- `test_matched_lut_is_invariant_to_open_target_photo`: Run `match_reference_look` on the same reference image twice — once with `target_img = None`, once with a dark blue target image — compose candidate #1 with `color_fidelity = 0.6` and bake two 17³ `.cube` LUTs via `bake_lumix_lut`; assert both LUT files have identical table values (`max_diff < 1e-5`).
- `test_compose_matched_recipe_controls_and_mode3_switch`: Verify `color_fidelity = 0.0` sets `reference_grade.active == false`, `apply_softness = false` zeroes `preconditioning.softening_sigma` and `camera.lens_blur_um`, `apply_grain_halation = false` disables grain/halation overrides, and composing from `WorkflowMode::LutPlusAnalogOptics` switches cleanly to `Spektrafilm` (or `SpektrafilmPlusLut` when `current_recipe.lut.lut_id.is_some()`), preserving `export` settings and unrelated FX (`paper_frame`, `vintage_bokeh`).

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p spektrafilm-studio reference_match::matcher`
Expected: FAIL (`profile_bank`/`matcher` modules missing).

- [ ] **Step 3: Implement `profile_bank.rs` and `matcher.rs`**

- `profile_bank.rs`: Construct the deterministic `16×16` scene-neutral probe chart (16 gray ramp patches `-3.5..+3.0 EV`, 24 balanced color patches, 216 6×6×6 cube vertices). Evaluate every bundled+overlay film profile in parallel via `rayon` (`scan_film = true` only when `is_positive`; for negatives evaluate `target_print` plus deduplicated representative papers: `fujifilm_crystal_archive_typeii`, `kodak_portra_endura`, `kodak_2383` for color negatives; `ilford_mgrc_deluxe_grade2`, `kodak_2302` for B&W negatives). Cache in process-wide `LazyLock<Mutex<HashMap<String, Arc<ProfileColorBank>>>>` keyed by `(data_dir, overlay_fingerprint)` and optionally read/write `store.root().join("cache").join("profile_bank_v1.json")`.
- `matcher.rs`:
  - Stage 1: Monochrome-filtered screening of `ProfileColorBank` → Top-12 distinct films.
  - Stage 2: Optimize each Top-12 candidate on the **scene-neutral `16×16` probe** (parallel via `rayon`): `enlarger.print_exposure` (`[0.55, 1.80]`) for negatives / `camera.exposure_compensation_ev` (`[-1.2, 1.2]`) for positives, `density_curve_gamma` (`[0.78, 1.32]`), `enlarger.y_filter_shift` & `m_filter_shift` (`[-25, 25]`, negatives only), `enlarger.preflash_exposure` (`[0.0, 0.08]`, lifted negatives) or `scanner.black_correction = true` + `black_level` (crushed slides).
  - Score Top-12 using OKLab tonal curve, 3-zone split-tone, chroma, hue sectors (with optional gentle target shared-hue weighting when `target_img` is provided), and physical grain/halation prior → Top-3 distinct stocks.
  - Fit residual `ReferenceGradeParams` strictly against the neutral-probe render of each Top-3 candidate (2×2 regularized Linear Monge-Kantorovich closed-form SPD matrix blended 50 % toward identity, `±15°` rotation & `[0.60, 1.40]` eigenvalue clamp, 6-sector hue gating `cov_ref >= 0.03`, monochrome zeroing of `chroma_matrix` + `sat_*`).
  - Implement `compose_matched_recipe` scaling softness (`softness_delta * softness_amount` → `softening_sigma`, `lens_blur_um`, `scanner.lens_blur`, `scanner.unsharp_mask`, `diffusion_filter`), grain/halation (`grain_halation_amount`), and `reference_grade.strength = color_fidelity`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p spektrafilm-studio reference_match`
Expected: PASS (all Task 1, 2, 3 tests green; note total runtime to confirm fast bank build).

- [ ] **Step 5: Commit**

```powershell
git add crates/spektrafilm-studio/src/reference_match crates/spektrafilm-studio/src/lib.rs
git commit -m "feat(studio): implement cached ProfileColorBank, inverse film matcher, and motif-safe ReferenceGrade fitter"
```

---

### Task 4: 5-Language i18n Catalogs, CLI `match-reference`, & MCP `match_analog_reference`

**Files:**
- Modify: `data/i18n/de.json`, `data/i18n/en.json`, `data/i18n/fr.json`, `data/i18n/es.json`, `data/i18n/it.json`
- Modify: `crates/spektrafilm-cli/src/main.rs` (add `Commands::MatchReference` + handler)
- Modify: `crates/spektrafilm-cli/src/mcp.rs` (add `match_analog_reference` tool definition + `dispatch_tool` handler)
- Test: `crates/spektrafilm-studio/src/i18n.rs` (existing parity tests) and `crates/spektrafilm-cli/src/main.rs` / `mcp.rs` unit/integration tests

**Interfaces:**
- Consumes: `spektrafilm_studio::{analyze_reference_image, match_reference_look, compose_matched_recipe, ReferenceMatchOptions, ReferenceTransferControls, load_image, WorkingColorSpace}`.
- Produces:
  - Sorted, placeholder-aligned i18n keys across all 5 languages: `tab.match`, `film.ref_grade_active_banner`, `film.ref_grade_disable_btn`, `match.*` (reference picker, analyze/re-match, summary badges, Top-3 cards, transfer sliders, quick preset/LUT actions, status/errors), and `lut.export_dialog_*` (for Android S9 `.cube` export dialog).
  - CLI command `spektrafilm match-reference --reference <PATH> [--input <PATH>] [--color-fidelity 0.45] [--softness 1.0] [--grain-halation 1.0] [--candidate 1] [--out-recipe <PATH>] [--out-lut <PATH>] [--render-out <PATH>] [--json]`.
  - MCP tool `match_analog_reference` (respecting `allowed_dirs` path sandboxing!).

- [ ] **Step 1: Write failing CLI & MCP tests for `match-reference` / `match_analog_reference`**

Add tests in `crates/spektrafilm-cli`:
- `test_cli_match_reference_writes_recipe_lut_and_render`: Generate a small temp reference PNG + target PNG, execute the `match-reference` handler producing `--out-recipe`, `--out-lut`, and `--render-out`, assert all 3 files exist, recipe parses via `StudioRecipe::from_json_str`, LUT parses via `Lut3D::from_file` with `size == 33`, and rendered output dimensions equal target dimensions.
- `test_mcp_lists_and_dispatches_match_analog_reference`: Verify `tool_definitions()` includes `"match_analog_reference"` and `dispatch_tool("match_analog_reference", ...)` enforces `allowed_dirs` and returns `candidates` (length 3) + `signature` JSON.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p spektrafilm-cli match_reference`
Expected: FAIL (`MatchReference` / `match_analog_reference` not defined).

- [ ] **Step 3: Add all 5-language i18n keys and implement CLI + MCP handlers**

- Update all 5 `data/i18n/{de,en,fr,es,it}.json` files cleanly (sorted keys, UTF-8 without BOM, authentic photography translations in DE/EN/FR/ES/IT, matching `{placeholders}`).
- Implement `Commands::MatchReference` in `crates/spektrafilm-cli/src/main.rs` loading `--reference` with `WorkingColorSpace::Srgb` fallback (and optional `--input` with `AdobeRgb` fallback), running `analyze_reference_image` → `match_reference_look` → `compose_matched_recipe`, and writing requested `--out-recipe`, `--out-lut` (`bake_lumix_lut`), `--render-out` (full-res tiled when `> 2560`), and `--json` summary.
- Implement `match_analog_reference` in `crates/spektrafilm-cli/src/mcp.rs` validating every input/output path via existing `ensure_allowed_path`.

- [ ] **Step 4: Run i18n & CLI/MCP tests to verify they pass**

Run: `cargo test -p spektrafilm-studio i18n; cargo test -p spektrafilm-cli`
Expected: PASS (0 missing/extra keys, 0 placeholder mismatches, CLI & MCP tests green).

- [ ] **Step 5: Commit**

```powershell
git add data/i18n crates/spektrafilm-cli/src/main.rs crates/spektrafilm-cli/src/mcp.rs
git commit -m "feat(cli,mcp,i18n): add 5-language Match/S9-LUT keys, match-reference CLI, and MCP tool"
```

---

### Task 5: Windows `egui 0.31` `Match` Tab, Lifecycle Rules & 10-Tab Layout Regression

**Files:**
- Create: `crates/spektrafilm-gui/src/tabs/reference_match.rs`
- Modify: `crates/spektrafilm-gui/src/state.rs` (add `InspectorTab::Match` right after `Film`, `ReferenceMatchUiState`, lifecycle clearing of `reference_grade.active` in `select_film_profile`, `apply_matched_candidate`, `recompose_active_match`, `clear_reference_grade`)
- Modify: `crates/spektrafilm-gui/src/panels.rs` (add `PanelAction::LoadReferenceImageDialog`, `PanelAction::RerunReferenceMatch`, `PanelAction::SaveMatchPreset`)
- Modify: `crates/spektrafilm-gui/src/tabs/mod.rs` (register `pub mod reference_match`, dispatch `InspectorTab::Match`, keep `Match` enabled in Mode 3)
- Modify: `crates/spektrafilm-gui/src/tabs/film.rs` (add compact active `reference_grade` banner with 1-click disable pill)
- Modify: `crates/spektrafilm-gui/src/main.rs` (background worker `WorkerMsg::ReferenceMatchDone`, reference file dialog, aspect-preserved `<= 220×140` thumbnail texture, auto-run on load, re-run action)
- Modify: `crates/spektrafilm-gui/tests/v03_gui_state.rs` (lifecycle tests)
- Modify: `crates/spektrafilm-gui/tests/layout_scaling.rs` (populate mock `ReferenceMatchReport` in `make_all_active_test_state()` so all 10 tabs × 5 languages × 3 viewports × Classic+Glass are verified at `0 px` overflow)
- Modify: `crates/spektrafilm-gui/tests/f64_subprocess.rs` (verify `spektrafilm-f64` subprocess export succeeds with active `reference_grade`)

**Interfaces:**
- Consumes: `spektrafilm_studio::{analyze_reference_image, match_reference_look, compose_matched_recipe, ReferenceMatchReport, ReferenceTransferControls, ReferenceGradeParams}`.
- Produces: `InspectorTab::Match`, `StudioAppState::apply_matched_candidate(index: usize)`, `StudioAppState::recompose_active_match()`, `StudioAppState::clear_reference_grade()`.

- [ ] **Step 1: Write failing GUI state lifecycle & 10-tab layout tests**

- In `crates/spektrafilm-gui/tests/v03_gui_state.rs`:
  - `test_manual_film_change_and_original_clear_reference_grade`: Apply a matched candidate (with `reference_grade.active == true`), assert `state.recipe.reference_grade.active == true`, call `state.select_film_profile("none")` → assert `state.recipe.reference_grade.active == false` and `state.recipe.is_pure_passthrough() == true`. Re-apply candidate, call `state.select_film_profile("kodak_portra_400")` → assert `state.recipe.reference_grade.active == false` and Undo restores the matched state.
  - `test_mode3_apply_matched_candidate_switches_workflow_mode`: Set `state.recipe.mode = WorkflowMode::LutPlusAnalogOptics`, apply matched candidate without LUT → switches to `WorkflowMode::Spektrafilm`; with `lut_id = Some(...)` → switches to `WorkflowMode::SpektrafilmPlusLut`.
- In `crates/spektrafilm-gui/tests/layout_scaling.rs`: Populate `state.reference_match_report` with a 3-candidate mock report + `state.recipe.reference_grade.active = true` so `InspectorTab::Match` and the active banner in `InspectorTab::Film` are rendered across all 5 languages × 3 viewports × Classic & Glass.

- [ ] **Step 2: Run GUI tests to verify they fail**

Run: `cargo test -p spektrafilm-gui --test v03_gui_state; cargo test -p spektrafilm-gui --test layout_scaling`
Expected: FAIL (missing `InspectorTab::Match` and methods).

- [ ] **Step 3: Implement `tabs/reference_match.rs`, state lifecycle, `tabs/film.rs` banner, and `main.rs` async reference worker**

- Follow all `egui 0.31` layout invariants: no `add_enabled_ui` inside `horizontal_wrapped` (use `pill_button_enabled`), wrap action rows with `horizontal_wrapped`, clamp thumbnail rect to `(ui.available_width().min(220.0), 140.0)`, truncate long reference/film names cleanly.
- In `main.rs`: Load reference photo on a background `std::thread`, downscale thumbnail `<= 320 px` for `egui::TextureHandle` (discarding full-res `ImageBuf` right after `match_reference_look`), send `WorkerMsg::ReferenceMatchDone`, auto-select & apply Candidate #1 (committing Undo first), and surface errors via `state.error_message`.
- Preserve cached `reference_match_report` across target photo changes in `reset_to_original_for_import()` so the user can re-apply the same reference look to multiple photos in 1 click.

- [ ] **Step 4: Run all GUI tests (`layout_scaling`, `v03_gui_state`, `f64_subprocess`)**

Run: `cargo test -p spektrafilm-gui`
Expected: PASS (`0 px` overflow across all 10 tabs × 5 languages × 3 viewports × Classic+Glass; lifecycle & f64 subprocess tests green).

- [ ] **Step 5: Commit**

```powershell
git add crates/spektrafilm-gui
git commit -m "feat(gui): add Windows Match tab, reference grade lifecycle, and 10-tab layout verification"
```

---

### Task 6: Android JNI Bridge (`spektrafilm-ffi`) & Jetpack Compose `MatchTab` + S9 `.cube` Export Dialog

**Files:**
- Modify: `crates/spektrafilm-ffi/src/lib.rs` (add `analyze_reference_in_session`, `compose_matched_recipe_json`, JNI `nativeAnalyzeReference`, `nativeComposeMatchedRecipe`, plus unit tests guarded by `TEST_LOCK`)
- Modify: `android/app/src/main/java/de/spektrafilm/studio/NativeBridge.kt` (declare `nativeAnalyzeReference`, `nativeComposeMatchedRecipe`)
- Modify: `android/app/src/main/java/de/spektrafilm/studio/data/Models.kt` (add `ReferenceMatchCandidateDto`, `ReferenceSignatureDto`, `ReferenceMatchReportDto`, `ReferenceTransferControlsDto`, JSON parser)
- Modify: `android/app/src/main/java/de/spektrafilm/studio/data/MediaExporter.kt` (add `copyTempFileToUri(context, srcFile, destUri)` for Android SAF `CreateDocument` `.cube` export)
- Create: `android/app/src/main/java/de/spektrafilm/studio/ui/components/S9LutExportDialog.kt` (modal dialog: `V-Log`/`sRGB`/`Adobe RGB`, cube size `17³`/`33³`, triggers SAF `CreateDocument`)
- Create: `android/app/src/main/java/de/spektrafilm/studio/ui/tabs/MatchTab.kt` (glass cards: pick reference, thumbnail `<= 320 px`, detected traits, Top-3 cards, 3 transfer controls, Save Preset, Export S9 LUT, Disable Grade)
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/StudioViewModel.kt` (add `AndroidStudioTab.Match` right after `Film`, reference match state, `analyzeReferenceUri`, `applyMatchCandidate`, `updateMatchControls`, `clearReferenceGrade`, `exportLumixS9LutToUri`, lifecycle clearing in `selectFilmStock`)
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/tabs/FilmTab.kt` (compact active `reference_grade` banner with 1-click disable pill)
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/tabs/LutTab.kt` (wire "Export Lumix S9 LUT" button to the shared S9 LUT export dialog)
- Modify: `android/app/src/main/java/de/spektrafilm/studio/MainActivity.kt` (add `referencePicker`, `s9LutCreateLauncher`, render `MatchTab` & `S9LutExportDialog`, keep `Match` enabled in Mode 3)
- Test: `crates/spektrafilm-ffi/src/lib.rs` (`#[cfg(test)]`) and `android/app/src/test/java/de/spektrafilm/studio/ui/i18n/StudioI18nTest.kt` + new `ReferenceMatchParserTest.kt`

**Interfaces:**
- Consumes: `spektrafilm_studio::{analyze_reference_image, match_reference_look, compose_matched_recipe, ReferenceMatchCandidate, ReferenceTransferControls}`, existing `NativeBridge.nativeExportLumixS9Lut`.
- Produces:
  - `Java_de_spektrafilm_studio_NativeBridge_nativeAnalyzeReference(referencePath: String, useLoadedTarget: Boolean): String`
  - `Java_de_spektrafilm_studio_NativeBridge_nativeComposeMatchedRecipe(candidateJson: String, controlsJson: String, currentRecipeJson: String): String`
  - `MatchTab`, `S9LutExportDialog`, `AndroidStudioTab.Match`.

- [ ] **Step 1: Write failing Rust FFI & Android JVM unit tests**

- In `crates/spektrafilm-ffi/src/lib.rs` (under `TEST_LOCK`):
  - `test_ffi_analyze_reference_and_compose_recipe`: Init session with repo `data/`, analyze a temp reference PNG via `analyze_reference_in_session(&ref_path, false)`, assert JSON returns 3 candidates with valid `film_id` and `score_pct`, then pass candidate #1 JSON + controls JSON into `compose_matched_recipe_json(...)`, assert resulting recipe parses cleanly via `StudioRecipe::from_json_str` with `reference_grade.active == true`, and verify `bake_lumix_lut` succeeds on it.
- In `android/app/src/test/java/de/spektrafilm/studio/data/ReferenceMatchParserTest.kt`: Verify JSON parsing of `nativeAnalyzeReference` payload into `ReferenceMatchReportDto` (signature traits + 3 candidates + raw `candidateJson` round-trip).

- [ ] **Step 2: Run FFI & Android unit tests to verify they fail**

Run: `cargo test -p spektrafilm-ffi reference`
Expected: FAIL (`analyze_reference_in_session` not defined).

- [ ] **Step 3: Implement Rust FFI exports, Kotlin models/ViewModel, `MatchTab.kt`, `S9LutExportDialog.kt`, `FilmTab.kt` banner, `LutTab.kt` button, and `MainActivity.kt` wiring**

- Keep JNI memory lean: decode Android reference preview thumbnail with `BitmapFactory.Options.inSampleSize` capped at `<= 320 px`; pass the cached reference file path to `nativeAnalyzeReference` on `Dispatchers.IO` and delete the temp cache file right after analysis completes!
- In `StudioViewModel.selectFilmStock`: clear `reference_grade.active = false` whenever the user manually switches film stock or chooses `"none"` (`Original`), matching Windows lifecycle rules identically.
- Ensure Android `assets/spektrafilm_data/i18n/` receives the updated 5-language JSON catalogs (check `scripts/build_android.ps1` sync step and update Android bundled assets if needed so `StudioI18nTest` sees all new keys!).

- [ ] **Step 4: Run Rust FFI tests and Android JVM unit tests**

Run: `cargo test -p spektrafilm-ffi` and (with portable JDK 17 + Gradle 8.11.1) `gradle testDebugUnitTest --no-daemon` in `android/`
Expected: PASS (all Rust FFI tests and Android JVM unit tests green).

- [ ] **Step 5: Commit**

```powershell
git add crates/spektrafilm-ffi android
git commit -m "feat(android,ffi): add JNI reference match API, Compose MatchTab, and Android Lumix S9 LUT export dialog"
```

---

### Task 7: Full Workspace Verification, Windows Portable ZIP & Signed Android Release APK

**Files:**
- Verify/sync: `scripts/package_windows.ps1`, `scripts/build_android.ps1` (ensure updated `data/i18n/*.json` are bundled into both Windows ZIP and Android APK; no version bump unless user asks for a GitHub release — build testable `1.1.0-rc1` or `1.1.0` artifacts cleanly without pushing tags).

- [ ] **Step 1: Run complete Rust workspace test suite**

Run:
```powershell
$ErrorActionPreference = 'Continue'
$env:PATH = "$env:USERPROFILE\.cargo\bin;C:\Users\LarsJ\AppData\Local\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\bin;$env:PATH"
cargo test --workspace
```
Expected: Exit code `0`, zero failures across all 9 crates.

- [ ] **Step 2: Build Windows portable package & smoke-test GUI launch**

Run: `powershell.exe -ExecutionPolicy Bypass -File .\scripts\package_windows.ps1`
Verify `dist\LaternaMagica-win64\LaternaMagica.exe` launches cleanly (`Start-Process`, alive >2 s), `data\i18n\*.json` = 5, `data\profiles\*.json` = 90, all 4 license files present.

- [ ] **Step 3: Build signed Android APK & run Android JVM tests + `aapt2` + `apksigner` verification**

Run: `powershell.exe -ExecutionPolicy Bypass -File .\scripts\build_android.ps1`
Verify `apksigner.bat verify --print-certs`, `aapt2.exe dump badging`, and `gradle testDebugUnitTest --no-daemon` all exit `0`.

- [ ] **Step 4: Commit any build/asset sync tweaks & prepare for Whole-Branch Code Review**

Run `git status` and `git log --oneline -n 8` to confirm clean working tree before invoking `requesting-code-review`.
