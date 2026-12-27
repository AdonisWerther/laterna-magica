# Design Specification: Hybrid Analog Reference Look Match (`Laterna Magica v1.1`)

**Date:** 2026-12-27  
**Repository:** `C:\Users\LarsJ\.gemini\antigravity\scratch\spektrafilm-studio` (`AdonisWerther/laterna-magica`)  
**Selected Approach:** Approach 1 — Hybrid Physical Spektrafilm Matching + Controllable Residual Color Transfer (100 % Offline in Shared Rust Core)

---

## 1. Intent & Why

Photographers frequently find an inspiring analog photograph online (e.g., an old Fujicolor Reala 100 scan) whose **colors, tonal roll-off, optical softness/blur, grain, and halation** they want to transfer onto their own digital photographs — specifically Lumix S9 RAW/JPG shots (Windows) or Samsung S24 smartphone JPGs (Android).

The user's primary success criterion is **visual fidelity of the transferred analog look** (both color mood *and* analog softness/blur + texture) on a real digital photo — even when the reference photo shows a completely different subject (e.g., a street/portrait reference transferred onto a nature photograph). Forensic accuracy of the exact film stock name does not matter as long as the visual result looks genuinely analog, remains non-destructively editable via all Laterna Magica sliders, and can be saved as a portable reusable preset or exported as a Lumix S9 `.cube` 3D LUT.

---

## 2. Goals, Non-Goals & Anti-Goals

### Goals
1. **Single-Reference Offline Analysis:** Load any analog reference photograph (JPG, PNG, TIFF, or RAW) on Windows, Android, CLI, or MCP and analyze it 100 % offline in pure Rust within ~1–2 seconds on desktop (~2–4 seconds on mobile).
2. **Joint Style Decomposition (Color + Softness + Grain + Halation):**
   - Measure tonal curve (black lift, midtone contrast, highlight roll-off), OKLab 3-zone split-toning, chroma/saturation roll-off, 6-sector hue profile, and monochrome vs. color (including sepia/split-toned B&W).
   - Measure **optical softness / MTF / edge spread** (noise-floor-compensated so grainy film is not misread as sharp) and highlight diffusion bloom, and compute target-relative softness parameters (`preconditioning.softening_sigma`, `camera.lens_blur_um`, `scanner.lens_blur`, `scanner.unsharp_mask`, `camera.diffusion_filter`).
   - Measure **signal-dependent film grain** (RMS amplitude, spatial clump size, chroma-vs-luma ratio) in flat midtone patches and **red-orange highlight halation fringes**.
3. **Inverse Matching Against All Bundled (+ Overlay) Spektrafilm Profiles:** Rank and return the **Top-3** most compatible Laterna Magica film recipes (respecting Spektrafilm physics: direct scan only for positive/slide stocks; print-paper pairing for all color and B&W negatives, evaluating `target_print` plus representative bundled papers, with tuned darkroom exposure/gamma/Y-M filters/preflash).
4. **Portable, Motif-Safe Residual Color Grade (`ReferenceGradeParams`):** Close the remaining subtle color gap between the matched physical film stock and the reference scan via a self-contained, pointwise OKLab color-transfer stage fitted against the **scene-neutral 256-patch probe chart** (never overfitting the open target photo's subject colors!), with a continuous `strength` slider (`0.0..=1.0`, default `0.45`) and coverage-gated hue shifts so colors absent from the reference stay 100 % governed by real film physics.
5. **Full Editability, Undo, Portable Presets & Lumix S9 `.cube` Export:** Every matched parameter populates the standard `StudioRecipe` so all existing tabs reflect the result and remain tweakable. Applying a match pushes to Undo history. Baking a Lumix S9 `.cube` LUT via `bake_lumix_lut` automatically includes the matched film + darkroom filters + active `ReferenceGradeParams`, and is **invariant** to which target photo happens to be open.
6. **Cross-Platform Parity & 5-Language Localization:** Available on Windows (`egui 0.31`), Android (Jetpack Compose via JNI `libspektrafilm_ffi.so`, including an Android S9 `.cube` export dialog via SAF `CreateDocument`), CLI (`spektrafilm match-reference`), and MCP (`match_analog_reference`), fully localized in `DE`/`EN`/`FR`/`ES`/`IT`.

### Non-Goals
- No cloud APIs, internet requirement, or large neural/ONNX model weights (>10 MB).
- No semantic object segmentation (e.g., sky replacement or face-specific grading) in v1.1.
- No standalone vignette render stage (`VignetteSignature` omitted in v1.1 to keep scope focused and avoid unsolicited spatial stages).
- No automatic detection/synthesis of vintage swirly bokeh masks, chromatic aberration, scratches/dust, light leaks, or photo-paper frames from the reference image (those remain manual controls in their existing tabs).
- No new negative-to-positive inversion stage in `spektrafilm-core` (all negative stocks continue to render through physical print paper profiles as designed in Spektrafilm).
- No multi-reference batch averaging in v1.1 (single reference photo per analysis).
- No separate standalone application — this ships as an integrated feature inside **Laterna Magica**.

### Anti-Goals (Failure Modes to Prevent)
- **Destructive Motif Bleed:** Transferring a warm urban/portrait reference onto a green nature shot must NOT turn green foliage brown/gray or introduce solarization/hue inversions.
- **Target-Corrupted Presets/LUTs:** Exporting a Lumix S9 `.cube` LUT or saving a preset from a matched reference MUST NOT depend on whichever target photo happens to be open in the canvas.
- **Grain-Fools-Sharpness Inversion:** Heavy film grain in a soft vintage scan must NOT be misclassified as high edge sharpness (which would suppress softness transfer or boost USM).
- **Double-Blurring / Unnatural Digital Blur:** Softness transfer prioritizes pre-film optical blur (`camera.lens_blur_um` + gentle `preconditioning.softening_sigma`) so film grain rendered afterward stays crisp and organic rather than mushy.
- **Hidden Desaturation / Ghost Grade:** Manually choosing `"No Film (Original)"` or picking a different film stock in the `Film` tab must NOT leave a previous B&W or stock-specific `ReferenceGradeParams` silently altering the new look.
- **Breaking Existing Invariants:** Never downscale exported images, introduce tile seams, bump `RECIPE_SCHEMA_VERSION`, break v1.0 saved recipes, bloat Android RAM/OOM on large reference files, or overflow any UI viewport/language.

---

## 3. Approaches Considered

| Approach | Summary | Trade-offs | Decision |
|---|---|---|---|
| **1. Hybrid Physics Match + Controllable Residual Grade (Rust, Offline)** | Blind signal analysis (OKLab color/tone, FFT MTF/blur, flat-patch grain, edge halation) → inverse match against 90 Spektrafilm profiles + darkroom knobs → portable, motif-safe pointwise OKLab residual color grade (`0..100 %`). | Offline on Windows & Android, transfers colors **and** softness/grain/halation, `0 %` strength = pure physics, bakes into portable Lumix `.cube` LUTs. Lacks semantic scene understanding (mitigated by physical film anchor + neutral-probe fitting + hue-coverage gating + strength slider). | **Selected by user** |
| **2. Pure Spektrafilm Physics Matcher Only** | Same analysis & film/darkroom search, but zero residual color grade stage. | Ultra-clean & leaves LUT slot untouched, but cannot closely match heavily graded/custom-scanned internet photos outside the 90 stocks + Y/M filters. | Subsumed by Approach 1 (`color_fidelity = 0 %`) |
| **3. Vision-AI / Neural Style Analysis** | Send reference (+ target) to a Vision LLM API or ship a local ONNX style model. | Better semantic separation of scene lighting vs. film look, but requires internet/API keys/uploads or adds 200–600 MB weights & slow mobile inference. | Rejected for core offline app (compatible later via MCP) |
| *(Dropped)* Naive Histogram / Raw IDT Color Transfer | Direct pixel distribution matching without film physics. | Breaks cross-motif photos (street → forest) and completely misses analog blur, grain, and halation. | Dropped |

---

## 4. Constraints & Preserved Invariants

All existing Laterna Magica invariants MUST hold without exception:
1. **Recipe Compatibility:** Keep `RECIPE_SCHEMA_VERSION = 1`. Add `#[serde(default)] pub reference_grade: ReferenceGradeParams` to `StudioRecipe`, defaulting to `active: false`. Existing v1.0 `.sfrecipe.json` and `.sfpreset.zip` files deserialize identically. `StudioRecipe::is_pure_passthrough()` returns `false` whenever `reference_grade.active && reference_grade.strength > 0.001`.
2. **Spektrafilm Positive vs. Negative Physics:** `scan_film = true` in `spektrafilm-core` transmits directly through film density without negative inversion. Therefore `scan_film = true` is restricted strictly to `is_positive` stocks (21 bundled stocks: 20 color slides + `kodak_trix` B&W reversal). All 47 color negative and 7 B&W negative stocks ALWAYS run with `scan_film = false` paired with a print paper profile.
3. **100 % Resolution & Zero Tile Seams:** `ReferenceGradeParams` is strictly pixel-pointwise (`[f32; 3] -> [f32; 3]`), requiring `0 px` extra tile padding in `tiled.rs`. Both full-frame and tiled paths (GPU f32, CPU f32, CPU f64 `spektrafilm-f64`, Android tiled export) produce identical pixels.
4. **Pipeline Order in `engine.rs` (`render_image_internal`):**
   - Stage 1: `preconditioning` + hoisted auto-exposure
   - Stage 2–4: `vintage_bokeh` → `chromatic_aberration` → `light_leaks`
   - Stage 5: Core workflow branch (`Spektrafilm` / `SpektrafilmPlusLut` / `LutPlusAnalogOptics`)
   - **Stage 5b (NEW): `reference_match::apply_reference_grade`** — applied right after Stage 5 and *before* Stage 6 (`scanner_fx`), Stage 7 (`scratches`), and Stage 8 (`paper_frame`), so scanner noise, scratches, and photographic paper borders are never color-shifted.
5. **Lumix S9 `.cube` LUT Baking (`lut_bake.rs`):** Keep `reference_grade` **enabled** during `bake_lumix_lut` (while continuing to disable all spatial/stochastic stages: `grain`, `halation`, `bokeh`, `ca`, `softening`, `blur`, `scanner_fx`, `scratches`, `paper_frame`), because `reference_grade` is pure color science.
6. **Memory & Android Safety:** Immediately downscale loaded reference images during analysis (`<= 1200 px` long edge for blur/grain, `<= 512 px` for color/halation) and drop the full-resolution reference `ImageBuf` right after analysis; retain only a small UI thumbnail (`<= 320 px`) in memory. Keep `blas-src`/`cblas` excluded on Windows and Android.
7. **UI Layout & i18n:** Maintain smoked-glass shadow-free defaults (`glass_ui = true`, `tactile_shadows = false`), 5-language sorted JSON key alignment (`data/i18n/{de,en,fr,es,it}.json`), and `0 px` overflow across all 10 tabs × 5 languages × 3 viewports (`1280×760`, `780×560`, `680×480`) in `crates/spektrafilm-gui/tests/layout_scaling.rs`.
8. **Numerical Safety:** Sanitize all `f32`/`f64` fields in `ReferenceGradeParams` with `.is_finite()` before clamping; handle degenerate inputs (1×1, solid-color, pure black/white, clipped, extreme aspect ratio) without `NaN` or panics.

---

## 5. System Architecture & Algorithm Specification

### 5.1 New Shared Module: `crates/spektrafilm-studio/src/reference_match/`

Split cleanly into cohesive submodules inside `spektrafilm-studio` (re-exported from `lib.rs`):
- `oklab.rs` — Fast, exact `linear Rec.2020 ↔ linear sRGB ↔ OKLab (L, a, b)` conversions (Björn Ottosson's standard M1/M2 matrices), gamut-safe soft chroma clipping back into linear Rec.2020.
- `analyze.rs` — Blind single-image analyzer producing `ReferenceSignature` (`ColorSignature`, `SharpnessSignature`, `GrainSignature`, `HalationSignature`) plus fast `measure_sharpness_score(img: &ImageBuf) -> f32` for target-relative softness calculation.
- `profile_bank.rs` — Precomputed color-response fingerprint bank over all film profiles paired with valid output paths (`scan_film = true` for `is_positive`; `scan_film = false` with `target_print` + representative print papers for negatives), cached in memory on a `LazyLock<Mutex<...>>` keyed by `(data_dir, overlay_fingerprint)` with optional JSON disk cache in `user/cache/profile_bank_v1.json`.
- `matcher.rs` — Two-stage inverse solver (Stage 1: screen full `ProfileColorBank` → Top-12; Stage 2: scene-neutral `16×16` probe darkroom optimization + dual-criterion scoring with optional target shared-hue weighting → Top-3 `ReferenceMatchCandidate`s + neutral-probe-fitted residual `ReferenceGradeParams`).
- `grade.rs` — Pointwise `ReferenceGradeParams` evaluation (`apply_reference_grade`) with strict monotonicity, eigenvalue/rotation bounds, and `strength` blending.
- `mod.rs` — Public API:
  - `analyze_reference_image(ref_img: &ImageBuf, ref_name: &str) -> ReferenceSignature`
  - `match_reference_look(engine: &StudioEngine, store: &UserStore, ref_sig: &ReferenceSignature, target_img: Option<&ImageBuf>, options: &ReferenceMatchOptions) -> Result<ReferenceMatchReport>`
  - `compose_matched_recipe(base_candidate: &ReferenceMatchCandidate, controls: &ReferenceTransferControls, current_recipe: &StudioRecipe) -> StudioRecipe`

### 5.2 Data Structures

#### `ReferenceGradeParams` (persisted inside `StudioRecipe`, `#[serde(default)]`)
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferenceGradeParams {
    pub active: bool,
    /// Master blend strength in `0.0..=1.0` (`0.0` = pure Spektrafilm physics, default `0.45`).
    pub strength: f32,
    /// Display name of the analyzed reference photo (metadata only; never read from disk on render).
    pub reference_name: String,
    /// Monotonic 9-knot OKLab L tone-curve output values for input knots L = 0.0, 0.125, ..., 1.0.
    /// Identity = [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0].
    pub luma_knots: [f32; 9],
    /// OKLab (a, b) residual chromaticity shifts per tonal zone, each component clamped to `[-0.045, 0.045]`.
    pub shadow_tint: [f32; 2],
    pub midtone_tint: [f32; 2],
    pub highlight_tint: [f32; 2],
    /// Regularized 2x2 Linear Monge-Kantorovich chroma transform in OKLab (a, b) around zone tint.
    /// Default = [[1.0, 0.0], [0.0, 1.0]]. Eigenvalues bounded to `[0.60, 1.40]`, rotation <= 15 deg.
    pub chroma_matrix: [[f32; 2]; 2],
    /// Per-zone chroma gain multipliers (`0.45..=1.55`), capturing film shadow/highlight desaturation roll-off.
    pub sat_shadow: f32,
    pub sat_mid: f32,
    pub sat_highlight: f32,
    /// Residual 6-sector hue shifts (radians, clamped `[-0.24, 0.24]`, i.e., +/-14 deg) & chroma gains
    /// (`[0.75, 1.32]`) at OKLab hue centers 0, 60, 120, 180, 240, 300 deg.
    /// Zero/1.0 for any sector with < 3% reference pixel coverage so unseen target hues stay pure film.
    pub hue_shift_rad: [f32; 6],
    pub hue_sat_gain: [f32; 6],
}
```

#### `ReferenceTransferControls` (live non-destructive UI controls without re-analyzing)
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceTransferControls {
    /// Residual color-grade strength (`0.0..=1.0`, default `0.45`).
    pub color_fidelity: f32,
    /// Apply measured optical softness, scanner blur, USM attenuation, and diffusion glow.
    pub apply_softness: bool,
    /// Softness multiplier (`0.0..=1.5`, default `1.0`).
    pub softness_amount: f32,
    /// Apply measured film grain and halation parameters.
    pub apply_grain_halation: bool,
    /// Grain & halation multiplier (`0.0..=1.5`, default `1.0`).
    pub grain_halation_amount: f32,
}
```
*Design call:* Changing any slider/toggle in `ReferenceTransferControls` immediately recomposes the `StudioRecipe` from the cached selected `ReferenceMatchCandidate` in `< 1 ms` without re-running image analysis or film search. `compose_matched_recipe` preserves the user's `export` settings, `input_color_space_override`, and unrelated spatial FX (bokeh, CA, leaks, scratches, paper frame), and preserves an active `WorkflowMode::SpektrafilmPlusLut` if the user already has a `lut_id` loaded (otherwise switches cleanly to `WorkflowMode::Spektrafilm`, including from Mode 3).

### 5.3 Blind Reference Analysis Details (`analyze.rs`)

Reference photos are loaded via existing `io::load_image` with **`WorkingColorSpace::Srgb` as the untagged fallback** (respecting any embedded ICC profile, since web analog scans are overwhelmingly sRGB).

1. **Resolution Handling:**
   - **Color / Halation buffer:** downscale to long edge `<= 512 px`.
   - **Softness / Grain buffer:** if `long_edge > 1400`, area-average downscale to `1200 px` long edge; if `long_edge <= 1400`, keep native pixels to avoid blurring native grain and record `analysis_long_edge` so all spatial scales are expressed in **frame-normalized units** (fraction of long edge).
2. **Color & Tonal Signature (`ColorSignature`):**
   - Convert display-referred pixels to OKLab $(L, a, b)$ (clamping linear input `[0, 1]` before conversion).
   - **B&W Detection:** Compute 95th-percentile chroma $C_{95}$ AND centered chroma spread $C_{\text{spread},95}$ around the median $(a, b)$ vector. Classify as `is_monochrome = true` if $C_{95} < 0.025$ OR ($C_{\text{spread},95} < 0.018$ and mean $C < 0.055$, catching sepia/split-toned B&W prints).
   - **9-Quantile Luma Curve:** $[p_1, p_5, p_{15}, p_{30}, p_{50}, p_{70}, p_{85}, p_{95}, p_{99}]$ of $L$.
   - **3-Zone Split-Toning:** Trimmed (middle 60 % by chroma) mean $(a, b)$ in Shadows ($L \in [0.04, 0.30]$), Midtones ($L \in [0.30, 0.70]$), Highlights ($L \in [0.70, 0.96]$), plus zone median chroma.
   - **2×2 Chroma Covariance:** Regularized covariance $\Sigma_r$ of $(a, b)$ over chromatic midtone pixels ($L \in [0.15, 0.85]$).
   - **6-Sector Hue Profile:** For pixels with $C > 0.03$, accumulate sector weight (fraction of chromatic pixels), circular mean hue offset within sector, and median chroma across 6 cosine-blended 60° OKLab hue sectors.
3. **Softness, MTF & Highlight Glow (`SharpnessSignature`):**
   - **Step 1 (Flat-patch noise floor first!):** Estimate grain/noise variance $\sigma_n^2$ and flat-patch noise PSD $P_{\text{noise}}(f)$ from flat midtone blocks first, so sharpness metrics subtract $\sigma_n^2$ and never confuse heavy film grain with sharpness.
   - **Step 2 (Edge Spread Width — ESF 10%→90%):** Compute 3×3 Scharr gradients on luminance $L$ (lightly pre-smoothed by $\sigma = 0.6$ only for orientation estimation). Select up to 400 well-separated edge pixels above the 85th gradient percentile (excluding clipped regions $L > 0.96$ or $L < 0.04$). Sample a 13-pixel profile perpendicular to each edge on the unsmoothed luminance, measure the 10%→90% rise width in pixels, and divide by `analysis_long_edge` → `median_edge_width_norm`.
   - **Step 3 (Noise-Compensated High-Frequency MTF Ratio via `rustfft`):** On the top-25% textured/edge `32×32` patches (Hann-windowed), compute radial 2D FFT power spectrum (separable 1D rows + cols via `rustfft`), subtract $P_{\text{noise}}(f)$ (floored at 0), and compute `hf_mf_ratio = energy(0.22..0.42 cyc/px) / energy(0.05..0.14 cyc/px)`.
   - **Step 4 (Highlight Diffusion Bloom):** Around strong highlight transitions ($L > 0.85$ bordering $L < 0.45$), measure neutral luminance spill at radial distance `0.5%..2.5%` of long edge → `bloom_strength` (`0.0..=1.0`).
   - **Target-Relative Softness Mapping:**
     - Combine `median_edge_width_norm` and `hf_mf_ratio` into `sharpness_score` in `[0.0, 1.0]` (`1.0` = razor-sharp modern digital sensor, `0.55` = classic 35mm vintage lens/scan like Reala 100, `0.20` = soft 16mm/8mm/vintage glass).
     - When a target digital photo is loaded, measure its `target_sharpness_score` (~15 ms) and compute `softness_delta = (target_sharpness_score - ref_sharpness_score).clamp(0.0, 0.85)` (if no target is loaded, assume `target_sharpness_score = 0.88`).
     - Map `softness_delta` cleanly into Laterna Magica's physical optics:
       - `preconditioning.softening_sigma`: `0.0..=0.95` (gentle digital edge de-harshing before film)
       - `runtime.camera.lens_blur_um`: `0.0..=18.0 µm` (scales physically with `film_format_mm`, applied *before* grain!)
       - `runtime.scanner.lens_blur`: `0.0..=0.9`
       - `runtime.scanner.unsharp_mask`: scaled smoothly from `[0.75, 0.70]` (crisp scan) down to `[0.15, 0.30]` (soft vintage scan)
       - `runtime.camera.diffusion_filter`: `active = bloom_strength > 0.18`, `filter_family = "black_pro_mist"`, `strength = (bloom_strength * 0.75).clamp(0.0, 0.65)`.
4. **Film Grain Signature (`GrainSignature`):**
   - Partition luminance + OKLab $(a, b)$ into `16×16` blocks; exclude blocks with mean $L < 0.12$ or $L > 0.88$ or clipped pixels. Fit a local bilinear plane per block to remove smooth illumination gradients (sky/wall shading) and compute the residual variance.
   - Select the flattest 15 % of eligible blocks (at least 8 blocks; if fewer exist, degrade gracefully to conservative stock defaults).
   - Measure:
     - `grain_rms_luma`: median `1.4826 * MAD(residual_L)` across selected flat blocks.
     - `grain_chroma_ratio`: `median_MAD(residual_ab) / grain_rms_luma.max(1e-4)` → mapped to `grain_style.color_saturation` (`0.0..=1.0`, forced `0.0` for monochrome).
     - `grain_clump_scale`: ratio of residual energy after 2× box downsample vs. full-res residual (higher ratio = coarser/clumpier grain, lower ratio = fine pixel-scale ISO 100 grain).
   - Map to `runtime.film_render.grain`:
     - `agx_particle_area_um2` scaled smoothly around the matched stock's baseline (`stock_rms_granularity`) within `[0.06, 1.40]`
     - `blur_dye_clouds_um` (`0.9..=3.2`) driven by `grain_clump_scale`
     - `camera.film_format_mm`: keep `35.0 mm` by default; only suggest `18.0 mm` (Half-Frame) or `10.26 mm` (16mm) if BOTH `grain_clump_scale` AND `softness` strongly indicate sub-35mm format.
5. **Halation Signature (`HalationSignature`):**
   - On the 512 px buffer, find dark pixels ($L < 0.35$) within `2..14 px` of saturated bright highlights ($L > 0.88$).
   - Compare mean red-orange excess $(R - 0.5(G + B))$ in those highlight-adjacent dark fringes vs. non-adjacent dark pixels of similar luminance.
   - If excess exceeds threshold (`> 0.035`), scale `halation.active = true`, `halation_amount` (`1.0..=2.2`), `boost_ev` (`0.4..=2.0`), and `protect_ev` (`1.6..=2.0`); otherwise retain the matched stock's physical `antihalation` default via `apply_stock_physical_defaults`.

### 5.4 Inverse Film Matching & Darkroom Optimization (`profile_bank.rs` + `matcher.rs`)

1. **Profile Color Bank (`ProfileColorBank`):**
   - Build a compact, **scene-neutral `16×16` (`256 px`) synthetic probe `ImageBuf`** containing:
     - 16 neutral gray ramp patches (spanning `-3.5 EV` to `+3.0 EV` around 18 % gray in linear Rec.2020),
     - 24 Macbeth-like balanced skin/foliage/sky/earth/primary reference patches,
     - 216 uniform 6×6×6 sRGB-in-Rec.2020 cube samples.
   - For every film profile in `engine.list_film_profile_summaries(overlay)` (excluding `is_paper_or_print`):
     - If **`is_positive == true`** (21 slide/reversal stocks): evaluate with `scan_film = true`, `print_profile = None`.
     - If **`is_positive == false`** (47 color negatives + 7 B&W negatives): ALWAYS keep `scan_film = false`, and evaluate against its paired `target_print` PLUS representative bundled papers (deduplicated):
       - Color negatives: `target_print`, `fujifilm_crystal_archive_typeii` (neutral/Fuji lab), `kodak_portra_endura` (soft portrait contrast), `kodak_2383` (cinema contrast).
       - B&W negatives: `target_print`, `ilford_mgrc_deluxe_grade2`, `kodak_2302`.
     - Evaluate with `grain.active = false`, `halation.active = false`, `auto_exposure = false`, `lens_blur_um = 0.0`, `unsharp_mask = [0.0, 0.0]` on CPU in parallel via `rayon`.
     - Extract a compact `ProfileFingerprint` (gray-ramp tonal curve, 3-zone OKLab tint, saturation profile, 2×2 chroma covariance, 6-sector hue vectors, `is_bw`, `is_positive`, `is_approximate`, stock physical RMS granularity, antihalation class).
   - Cache in memory (and persist under `user/cache/profile_bank_v1.json` keyed by profile count + filenames + mtimes/sizes so rebuilds only trigger when profiles change via the Spektrafilm updater).
2. **Stage 1 — Fast Whole-Catalog Screening (~5 ms):**
   - Strictly enforce monochrome parity (`ref.is_monochrome == cand.is_bw`).
   - Apply a gentle tie-breaker preference for non-`[APPROX]` measured stocks without excluding `[APPROX]` stocks (so stocks like CineStill 800T still win when halation + tungsten balance match).
   - Score every `(film, print_or_scan)` entry in `ProfileColorBank` against `ReferenceSignature` → pick **Top-12** distinct film stocks (keeping each stock's best paper pairing).
3. **Stage 2 — Neutral-Probe Darkroom Optimization & Dual-Criterion Ranking (~80–180 ms):**
   - **Critical Portability & Motif-Safety Invariant:** All darkroom knobs AND `ReferenceGradeParams` are optimized strictly against the **scene-neutral `16×16` probe chart** (NOT the target photo's pixels!), so:
     - Cross-motif photos (e.g. warm urban/portrait reference → green nature target) NEVER subtract the target photo's green foliage!
     - Saved presets and exported Lumix S9 `.cube` LUTs are **100 % portable and deterministic** for a given reference photo, completely invariant to whichever photo is open on the canvas!
   - When a target photo IS loaded, we extract only two lightweight target summaries (`target_sharpness_score` for `softness_delta`, and `target_hue_coverage[0..6]` to up-weight shared hue sectors during film ranking).
   - For each of the Top-12 candidates (in parallel via `rayon`), run a fast 2-iteration coordinate optimization on the **exact UI-exposed physical knobs** of `spektrafilm-core`:
     1. **Brightness (`p50` alignment):**
        - Printed negatives (`scan_film == false`): optimize **`enlarger.print_exposure`** in `[0.55, 1.80]` while keeping `enlarger.print_exposure_compensation = true` and `camera.exposure_compensation_ev = 0.0` (matches Darkroom UI directly, zero hidden flags!).
        - Positive slides (`scan_film == true`): optimize **`camera.exposure_compensation_ev`** in `[-1.2, +1.2]`.
     2. **Contrast (`p85 - p15` alignment):** optimize `film_render.density_curve_gamma` in `[0.78, 1.32]`.
     3. **Color Balance (midtone OKLab $(a, b)$ alignment, `scan_film == false` only):** optimize `enlarger.y_filter_shift` and `enlarger.m_filter_shift` in `[-25.0, +25.0]`.
     4. **Black Lift / Floor:**
        - Printed negatives (`scan_film == false`): optimize `enlarger.preflash_exposure` in `[0.0, 0.08]` when the reference shows lifted blacks (`p1 > 0.05`).
        - Positive slides (`scan_film == true`): leave `scanner.black_correction = false` for lifted shadows (handled cleanly by `ReferenceGradeParams.luma_knots[0]`), and only enable `scanner.black_correction = true` with `scanner.black_level` (`0.005..0.03`) if the reference has deeply crushed blacks (`p1 < 0.015`).
   - Score each optimized Top-12 candidate via weighted perceptual distance in OKLab between its neutral-probe render and `ReferenceSignature`:
     $$E = w_L \cdot d_{\text{curve}}(L) + w_{\text{split}} \cdot d_{\text{split}}(a, b) + w_{\text{sat}} \cdot d_{\text{chroma}} + w_{\text{hue}} \cdot d_{\text{hue}} + w_{\text{phys}} \cdot d_{\text{grain+halation}}$$
     (when a target photo is loaded, $d_{\text{hue}}$ weights each of the 6 hue sectors by $\text{cov}_{\text{ref},k} \cdot (0.5 + 0.5 \cdot \text{cov}_{\text{target},k})$, gently preferring films that match best on shared scene hues without ever corrupting the color calibration!).
   - Return the **Top-3** distinct film stocks, convert loss to a readable match percentage (`0..100 %`), and fit each candidate's residual `ReferenceGradeParams`.
4. **Portable, Motif-Safe Residual `ReferenceGradeParams` Fitting:**
   - Fitted strictly as the residual delta between the Stage-2 candidate's **neutral-probe render** $P_{\text{cand}}$ and `ReferenceSignature`:
     - **`luma_knots[0..9]`:** Smooth quantile delta $L_{\text{cand}}(p_i) \to L_{\text{ref}}(p_i)$ mapped onto the 9 fixed knots, damped by `0.75`, per-knot delta clamped to `[-0.12, +0.12]`, strictly monotonic (`knot[i] >= knot[i-1] + 0.015`).
     - **`shadow_tint`, `midtone_tint`, `highlight_tint`:** Residual $(a_{\text{ref}} - a_{\text{cand}}, b_{\text{ref}} - b_{\text{cand}})$ per zone, damped and clamped to `[-0.045, +0.045]`.
     - **`chroma_matrix` (Regularized 2×2 Linear Monge-Kantorovich in OKLab $(a, b)$):** Closed-form 2×2 SPD optimal transport matrix $T = \Sigma_c^{-1/2}(\Sigma_c^{1/2}\Sigma_r\Sigma_c^{1/2})^{1/2}\Sigma_c^{-1/2}$ with Tikhonov regularization ($\Sigma + \lambda I$, $\lambda = 0.0005$), blended `50 %` toward identity (`0.5 * I + 0.5 * T`), singular values clamped to `[0.60, 1.40]` and polar rotation clamped to `[-15°, +15°]`. For monochrome references (`is_monochrome == true`), set `chroma_matrix = [[0, 0], [0, 0]]` and `sat_* = 0.0` (preserving any subtle warm/cool B&W paper tint strictly via `*_tint`!).
     - **`sat_shadow`, `sat_mid`, `sat_highlight`:** Ratio of reference vs. candidate median chroma per zone, clamped to `[0.45, 1.55]`.
     - **`hue_shift_rad[0..6]`, `hue_sat_gain[0..6]`:** Computed ONLY for sectors where `cov_ref >= 0.03`, weighted by confidence `min(1.0, cov_ref / 0.12)`, clamped to `±14°` (`±0.24 rad`) and `[0.75, 1.32]`. Unobserved sectors stay `0.0` / `1.0`.

### 5.5 Pointwise Runtime Application (`grade.rs`)

For each linear Rec.2020 pixel (parallelized via `rayon::par_chunks_mut`):
1. Fast path: if `!params.active || params.strength <= 1e-4`, return input unchanged.
2. Sanitize `s = params.strength` (`is_finite()` → clamp `[0.0, 1.0]`).
3. Convert linear Rec.2020 → linear sRGB (soft highlight shoulder above `1.0` to preserve HDR highlights cleanly) → OKLab $(L, a, b)$.
4. Evaluate transformed OKLab $(L', a', b')$:
   - $L' = \text{eval\_monotonic\_curve}(L, \text{luma\_knots})$
   - Smooth 3-zone weights $w_{\text{sh}}(L'), w_{\text{mid}}(L'), w_{\text{hi}}(L')$ summing to `1.0`
   - Apply `chroma_matrix` to $(a, b)$, scale by zone saturation gain, apply cosine-blended 6-sector hue rotation & sector saturation gain, then add weighted zone split-tint.
5. Blend in OKLab: $(L_{\text{out}}, a_{\text{out}}, b_{\text{out}}) = (1 - s)(L, a, b) + s(L', a', b')$.
6. Convert OKLab → linear sRGB → linear Rec.2020 with smooth chroma desaturation back into valid `[0, ∞)` Rec.2020 gamut so zero channel inversions or negative/NaN pixels occur.

---

## 6. Lifecycle, UI, FFI, CLI & MCP Integration

### 6.1 Lifecycle Rules (Both Windows & Android)
1. **Manual Film Change or `"No Film (Original)"`:** Whenever the user manually picks a different film stock OR selects `"No Film (Original)"` (`film_active = false`) in the `Film` tab, automatically set `recipe.reference_grade.active = false` so a stock-specific or B&W residual grade never silently alters another stock or `"Original"`.
2. **Active Indicator in `Film` Tab:** While `recipe.reference_grade.active == true`, show a compact status row in the `Film` tab displaying `"Referenz-Farbanpassung aktiv (<ref_name>)"` with a 1-click **"Aus"** pill.
3. **Workflow Mode 3 (`LutPlusAnalogOptics`):** Keep the `Match` tab **enabled** in Mode 3; clicking a matched candidate pushes to Undo and automatically switches `recipe.mode` to `WorkflowMode::Spektrafilm` (or `WorkflowMode::SpektrafilmPlusLut` if the user already has a `lut_id` selected).
4. **Loading a New Target Photo:** Keeps the previously analyzed reference cached in UI memory so the user can transfer the same reference look to multiple photos in 1 click (recomputing only `softness_delta` when clicking **"Auf neues Foto anwenden"** / **"Neu abgleichen"**).

### 6.2 Windows `egui 0.31` GUI (`crates/spektrafilm-gui`)
- Add 10th `InspectorTab::Match` right after `Film`.
- New tab module `crates/spektrafilm-gui/src/tabs/reference_match.rs`:
  - **Reference Photo Card:** Button **"Referenzfoto laden…"** (`PanelAction::LoadReferenceImageDialog`) + **"Neu abgleichen"** (when both reference and target are loaded) + compact aspect-preserved thumbnail (`<= 220×140 px`) + clear button.
  - **Detected Analog Profile Summary:** Compact pills (Color vs. B&W, Softness level, Grain level, Halation detected, Black Lift/Contrast).
  - **Top-3 Matched Films:** 3 clickable cards showing rank, film display name, print paper / direct-scan badge, and match percentage (`%`). Clicking a card pushes to Undo and applies the composed recipe.
  - **Transfer Controls Card:**
    - Slider: **Farb-Treue** (`color_fidelity`, `0–100 %`, default `45 %`)
    - Checkbox + Slider: **Unschärfe & Optik** (`apply_softness`, `0–150 %`)
    - Checkbox + Slider: **Korn & Halation** (`apply_grain_halation`, `0–150 %`)
  - **Quick Actions Row:** **"Als Preset speichern"** + **"Lumix S9 LUT (.cube)"** (opens existing `OpenS9LutExportDialog`) + **"Farbanpassung aus"**.
- Background worker message `WorkerMsg::ReferenceMatchDone(Box<ReferenceMatchUiResult>)` in `main.rs` so analysis never blocks the 60 fps UI.
- Expand `crates/spektrafilm-gui/tests/layout_scaling.rs` to test all **10 tabs** (including populated `Match` results) × 5 languages × 3 viewports × Classic & Floating glass (`0 px` overflow).

### 6.3 Android JNI FFI & Jetpack Compose UI (`crates/spektrafilm-ffi` & `android/`)
- **Rust FFI (`crates/spektrafilm-ffi/src/lib.rs`):**
  - `analyze_reference_in_session(ref_path: &Path, use_loaded_target: bool) -> Result<serde_json::Value>` exposed as `nativeAnalyzeReference(referencePath: String, useLoadedTarget: Boolean): String`.
  - `compose_matched_recipe_json(candidate_json: &str, controls_json: &str, current_recipe_json: &str) -> Result<String>` exposed as `nativeComposeMatchedRecipe(...)` so Kotlin never duplicates recipe composition logic.
- **Android Match Tab (`android/.../ui/tabs/MatchTab.kt`):**
  - Add `AndroidStudioTab.Match("tab.match")` right after `Film`.
  - Uses Android `OpenDocument` (`image/*`) → `MediaExporter.copyUriToCache` → `NativeBridge.nativeAnalyzeReference` on `Dispatchers.IO`, displaying thumbnail, detected traits, Top-3 clickable cards, the 3 transfer controls, Save Preset, and Export S9 LUT using existing `tactileSurface` / `StudioSlider` glass components and Undo/Redo.
- **Android Lumix S9 `.cube` Export Dialog (reusing existing `NativeBridge.nativeExportLumixS9Lut`):**
  - Lightweight Compose modal dialog triggered from **both** `MatchTab.kt` and `LutTab.kt`: lets the user choose input color space (`V-Log` / `sRGB` / `Adobe RGB`) and cube size (`17³` / `33³`, default `33³`), bakes via `NativeBridge.nativeExportLumixS9Lut` to a temp file, and writes it cleanly via Android SAF `ActivityResultContracts.CreateDocument("application/octet-stream")` (zero extra permissions, works directly into Downloads / Drive / LUMIX Lab).

### 6.4 CLI & MCP (`crates/spektrafilm-cli`)
- New subcommand `spektrafilm match-reference --reference <PATH> [--input <PATH>] [--color-fidelity 0.45] [--softness 1.0] [--grain-halation 1.0] [--candidate 1|2|3] [--out-recipe <PATH>] [--out-lut <PATH>] [--render-out <PATH>] [--json]`.
- New MCP tool `match_analog_reference` exposing the exact same Rust solver to AI agents.

### 6.5 5-Language Localization (`data/i18n/{de,en,fr,es,it}.json`)
- Add all new `tab.match`, `match.*`, `lut.export_*` (for Android S9 dialog), and `status.*` keys in sorted order across all 5 JSON catalogs with verified key & placeholder parity.

---

## 7. Verification Strategy

1. **Unit & Mathematical Invariant Tests (`crates/spektrafilm-studio`):**
   - `oklab.rs`: Round-trip accuracy `Rec.2020 → OKLab → Rec.2020` `< 1e-5` across full color cube; out-of-gamut soft clipping produces zero NaN/negative values.
   - `grade.rs`: Identity `ReferenceGradeParams` = passthrough (`< 1e-5`); `strength = 0.0` = exact passthrough; monotonic curve invariant; NaN/Inf sanitization; **tiled vs. full-frame seam parity** (`max_abs_diff < 1e-4`); `bake_lumix_lut` includes `reference_grade` color transform and stays invariant to open target photo.
   - `analyze.rs`:
     - Synthetic sharp vs. blurred image → blurred yields strictly larger `edge_width_norm` & lower `sharpness_score`.
     - **Grain-fools-sharpness regression:** Blurred + heavy Gaussian grain image still scores softer than clean sharp image.
     - Synthetic grainy vs. clean image → higher `grain_rms_luma` and distinguishes monochrome vs. chroma grain.
     - Synthetic B&W & sepia-toned B&W images → `is_monochrome == true`; color image → `is_monochrome == false`.
     - Synthetic bright edge with red halo → `halation_detected == true`.
     - Degenerate inputs (1×1, solid black/white/gray) → zero panics, finite signature.
   - `matcher.rs`:
     - **Negative/positive physics guard:** Every returned negative candidate has `scan_film == false` and a valid `print_profile`; every positive slide candidate has `scan_film == true`.
     - **Self-recognition round-trip test:** Render a colorful test chart through `fujifilm_reala_100` (and B&W through `ilford_hp5_plus`) with known blur + grain → verify color matches color, B&W matches B&W, matched recipe dramatically reduces OKLab color/tonal distance, and exported `.cube` LUT is identical regardless of which target photo is passed!
     - **Cross-motif safety test:** Purely warm orange/skin reference matched against a purely green foliage target → verify rendered foliage stays firmly in the green hue quadrant with zero inversion/clipping!
2. **GUI, FFI & Platform Verification:**
   - `cargo test --workspace` (including 10-tab × 5-language × 3-viewport `layout_scaling`, `f64_subprocess`, `v03_gui_state` incl. `reference_grade` lifecycle, and `spektrafilm-ffi` tests).
   - Android JVM unit tests (`gradle testDebugUnitTest --no-daemon`), Windows portable ZIP build, and release-signed Android APK build (`aapt2` + `apksigner verify`).

---

## 8. Explicit Decisions & What Is Left to the Builder

### Decided by User
- Hybrid Approach 1 (offline Rust physics matcher + controllable residual color grade) integrated directly into **Laterna Magica** (Windows + Android).
- Joint transfer of **colors + optical softness/blur** (plus grain & halation), prioritizing visual result fidelity over forensic film-name accuracy.

### Engineering & UX Calls Made in This Spec (for User Check)
1. **Neutral-probe fitting for colors & LUTs (instead of fitting to the open photo):** Ensures green forests stay green even when matching a warm street/portrait reference, and makes saved presets & Lumix S9 `.cube` LUTs 100 % portable and independent of whichever photo is currently open. The open photo is still used for **target-relative softness (`softness_delta`)** (so sharp S24 JPEGs get more softening than soft vintage lenses) and shared-hue ranking preference.
2. **Spektrafilm negative/positive fidelity:** All color & B&W negatives always pair with physical print papers (`target_print` + representative lab/cinema papers) rather than inverted direct scans; positive slides scan directly.
3. **Darkroom knob alignment:** Optimizes `enlarger.print_exposure` for printed negatives (keeping `print_exposure_compensation = true` so the Darkroom UI matches 1:1) and `camera.exposure_compensation_ev` for positive slides.
4. **Clean `ReferenceGradeParams` lifecycle:** Embedded inside `StudioRecipe` (`RECIPE_SCHEMA_VERSION = 1`, leaves the normal LUT slot free for Lumix LUTs); automatically switches off if you manually pick `"No Film (Original)"` or another film in the `Film` tab, with a visible status badge when active.
5. **Android Lumix S9 `.cube` export dialog:** Wires the already-existing JNI LUT baker to a compact Android dialog (`V-Log` / `sRGB` / `Adobe RGB`, `17³`/`33³`, saved via Android `CreateDocument`), accessible from both the new `Match` tab and the `LUT` tab.
6. **Focused v1.1 scope:** Vignette detection/rendering is omitted cleanly in v1.1 (focus stays on Colors, Softness/MTF/Glow, Grain, and Halation).

### Left to the Builder
- Exact internal scoring weights $(w_L, w_{\text{split}}, w_{\text{sat}}, w_{\text{hue}}, w_{\text{phys}})$ and coordinate-search step sizes, tuned empirically against the self-recognition and cross-motif test suite.
- Exact UI spacing/icons inside `tabs/reference_match.rs` and `MatchTab.kt` (subject to `0 px` overflow in `layout_scaling`).
- Exact `ProfileColorBank` cache hashing implementation and `rustfft` buffer reuse.
