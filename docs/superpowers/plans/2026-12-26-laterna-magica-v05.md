# Laterna Magica v0.5 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix the 53-profile `log_sensitivity` null-deserialization bug, add per-image randomized scratch/dust/light-leak seeds, build a physical photo-paper frame engine with Polaroid & Instax formats/looks, and rebrand both Windows (`egui`) and Android (Jetpack Compose) apps to **Laterna Magica** with a unified Tactile Analog Hardware UI, toggleable card shadows, and an ASCII lantern logo.

**Architecture:** Extend `spektrafilm-core` (`profile.rs`) for faithful `NaN` spectral sensitivity handling, add `paper_frame.rs` + seed-randomization helpers in `spektrafilm-studio` (integrated post-stitch in `tiled.rs` and isolated in `lut_bake.rs`), and restyle both `spektrafilm-gui` and `android/` around shared neutral-charcoal tactile hardware tokens with synchronized 9-tab navigation.

**Tech Stack:** Rust (`spektrafilm-core`, `spektrafilm-studio`, `spektrafilm-gui`/`egui`, `spektrafilm-ffi`, `spektrafilm-cli`), Android Kotlin + Jetpack Compose (`arm64-v8a` NDK 27.3, JDK 17, Gradle 8.11.1), PowerShell packaging scripts.

**Spec:** `docs/superpowers/specs/2026-12-26-laterna-magica-v05-design.md`

## Global Constraints

- Keep `RECIPE_SCHEMA_VERSION = 1` with `#[serde(default)]` on all new recipe fields (`auto_randomize_seed`, `paper_frame`).
- Never downscale photo pixels on export; frame borders either expand around 100% native pixels (`Contain`) or crop at 1:1 native pixels (`Cover`) with a peak-RAM canvas expansion safety guard (`<= 2.25x` source pixels / `<= 85 MP`).
- Exported framed files remain pure 3-channel linear RGB (`Adobe RGB (1998)` default or `sRGB` with embedded ICC) with square outer print corners; inner bevel renders onto opaque paper and UI card drop shadow is toggleable via a dedicated button.
- Disable `paper_frame` in `lut_bake.rs` alongside all other spatial/stochastic stages.
- Keep `applicationId = "de.spektrafilm.studio"`, JNI symbol names (`de.spektrafilm.studio.NativeBridge`), internal Rust crate names, OpenBLAS guard, and all 4 license files intact.
- Windows portable output: `dist/LaternaMagica-win64/LaternaMagica.exe`; Android APK output: `dist/LaternaMagica-android-arm64.apk`.

## Review Focus

- `log_sensitivity` containing `null` on both color slides (`fujifilm_provia_400x`, `fujifilm_sensia_100`) and B&W stocks (`kodak_doublex`, `ilford_hp5_plus`) must never yield `NaN` output pixels or inverted colors.
- Applying the same scratched preset or running a batch export on two photos with `auto_randomize_seed == true` must produce distinct defect patterns while preview and full-res export of the same photo remain bit-identical.
- Framing an extreme `21:9` panorama in `Contain` `4:5` or `Polaroid600` mode must never downscale photo pixels and must stay within the memory expansion cap.
- Tiled full-resolution export with active `VintageBokeh` + `Scratches` + `PaperFrame` must apply the paper frame exactly once after stitching with zero seams.
- Toggling `tactile_shadows` off must cleanly disable card/button/canvas drop shadows on both Windows and Android without losing control legibility or breaking persisted `ui_theme.json`.

---

### Task 1: Fix `log_sensitivity` `null → NaN` Bug & 75-Film Regression Test

**Files:**
- Modify: `crates/spektrafilm-core/src/profile.rs`
- Verify/Audit: `crates/spektrafilm-core/src/{pipeline.rs,enlarger.rs,color_reference.rs,mallett.rs,stages/printing.rs}`
- Test: `crates/spektrafilm-studio/tests/v05_laterna_magica.rs`

**Interfaces:**
- Produces: `Profile::log_sensitivity_f64(&self) -> Vec<[f64; 3]>` preserving `f64::NAN` for JSON `null` entries so `10^NaN -> 0.0`.

- [ ] **Step 1:** Write failing test `test_all_75_films_positive_luminance_and_color_channel_fidelity` in `crates/spektrafilm-studio/tests/v05_laterna_magica.rs` checking all 75 bundled films on a 4-patch image (dark gray, bright gray, saturated red, saturated blue) for finite pixels, `luma(bright) > luma(dark)`, and primary fidelity (`R > B` on red, `B > R` on blue for standard color stocks).
- [ ] **Step 2:** Run `cargo test -p spektrafilm-studio --test v05_laterna_magica test_all_75_films` — expected FAIL on `fujifilm_provia_400x` / `fujifilm_sensia_100` / new Negs stocks.
- [ ] **Step 3:** Update `crates/spektrafilm-core/src/profile.rs`: change `log_sensitivity` to `deser_nullable_matrix`, change `unwrap_or(0.0)` to `unwrap_or(f64::NAN)` / `unwrap_or(f32::NAN)` in `log_sensitivity_f64`, `log_sensitivity_f32`, and B&W `resolve_for_render`, and update NaN-safe equality in `profile.rs` unit test. Audit all `log_sensitivity_f64` consumers for NaN→0 handling.
- [ ] **Step 4:** Run `cargo test --workspace` — expected 0 failures across all existing parity tests + new 75-film regression test.
- [ ] **Step 5:** Commit `fix(core): deserialize null log_sensitivity entries as NaN to prevent color inversion`.

---

### Task 2: Per-Image Randomized Scratches, Dust & Light Leaks

**Files:**
- Modify: `crates/spektrafilm-studio/src/recipe.rs`
- Modify: `crates/spektrafilm-studio/src/catalog.rs`
- Modify: `crates/spektrafilm-studio/src/lib.rs`
- Modify: `crates/spektrafilm-cli/src/mcp.rs`
- Modify: `crates/spektrafilm-ffi/src/lib.rs`
- Test: `crates/spektrafilm-studio/tests/v05_laterna_magica.rs`

**Interfaces:**
- Produces:
  - `ScratchDustParams::auto_randomize_seed: bool` (default `true`)
  - `LightLeakParams::auto_randomize_seed: bool` (default `true`)
  - `pub fn fresh_random_seed() -> u64`
  - `pub fn derive_batch_seed(base_seed: u64, file_key: &str) -> u64`
  - `StudioRecipe::randomize_defect_seeds(&mut self)`
  - `StudioRecipe::with_batch_file_seed(&self, file_key: &str) -> Self`
  - JNI `nativeFreshRandomSeed() -> jlong`

- [ ] **Step 1:** Write failing test `test_defect_seed_auto_randomization_presets_and_batch_determinism` verifying: two `ScratchPreset::apply_to_recipe` calls with `auto_randomize_seed=true` yield distinct seeds and different rendered pixels; `auto_randomize_seed=false` preserves seed; `with_batch_file_seed("a.jpg")` != `with_batch_file_seed("b.jpg")` while repeated `"a.jpg"` calls match; legacy v1 JSON without `auto_randomize_seed` defaults to `true`.
- [ ] **Step 2:** Run test — expected FAIL (missing field/methods).
- [ ] **Step 3:** Implement `auto_randomize_seed`, `fresh_random_seed`, `derive_batch_seed`, `randomize_defect_seeds`, `with_batch_file_seed`, preset preservation in `catalog.rs`, batch per-file seed in `crates/spektrafilm-cli/src/mcp.rs`, and `nativeFreshRandomSeed` in `spektrafilm-ffi`.
- [ ] **Step 4:** Run `cargo test -p spektrafilm-studio -p spektrafilm-ffi -p spektrafilm-cli` — expected PASS.
- [ ] **Step 5:** Commit `feat(defects): auto-randomize scratch, dust, and light-leak seeds per image and batch file`.

---

### Task 3: Physical Photo Paper Frame / Border Engine + Polaroid & Instax

**Files:**
- Create: `crates/spektrafilm-studio/src/paper_frame.rs`
- Modify: `crates/spektrafilm-studio/src/recipe.rs`
- Modify: `crates/spektrafilm-studio/src/catalog.rs`
- Modify: `crates/spektrafilm-studio/src/engine.rs`
- Modify: `crates/spektrafilm-studio/src/tiled.rs`
- Modify: `crates/spektrafilm-studio/src/lut_bake.rs`
- Modify: `crates/spektrafilm-studio/src/lib.rs`
- Test: `crates/spektrafilm-studio/tests/v05_laterna_magica.rs`

**Interfaces:**
- Produces:
  - `FrameAspectRatio`, `FrameFitMode`, `FrameColorMode`, `PaperSurfaceFinish`, `PaperFrameParams` (in `recipe.rs`, re-exported in `lib.rs`)
  - `PaperFramePreset`, `frame_presets() -> Vec<PaperFramePreset>` (in `catalog.rs`, re-exported in `lib.rs`)
  - `paper_frame::compute_paper_base_rec2020(profile: &Profile) -> [f64; 3]`
  - `paper_frame::apply_paper_frame(img: &ImageBuf, params: &PaperFrameParams, paper_base_rec2020: Option<[f64; 3]>) -> ImageBuf`
  - 5 new instant-film entries in `starter_looks()` (Polaroid 600, Polaroid SX-70 Warm, Instax Mini, Instax Square, Instax Wide)

- [ ] **Step 1:** Write failing tests in `v05_laterna_magica.rs`:
  - `test_paper_frame_spectral_paper_base_polaroid_instax_and_tiled_parity` (verifies distinct spectral paper tints between Ilford vs Fuji paper, exact Polaroid 600 & Instax Mini/Square/Wide output aspect ratios, 100% native pixels preserved in `Contain` & `Cover`, tiled export parity with full-frame, and `lut_bake` isolation).
  - `test_paper_frame_contain_extreme_aspect_respects_ram_guard` (verifies extreme `21:9` panorama in `Contain` `4:5` keeps 100% native photo width without exceeding the `2.25×` pixel expansion guard).
- [ ] **Step 2:** Run tests — expected FAIL (module/types do not exist).
- [ ] **Step 3:** Implement `PaperFrameParams` + enums in `recipe.rs` (incl. `is_pure_passthrough` checking `!self.paper_frame.active`), implement `paper_frame.rs` (spectral `base_density` integration, Cover/Contain layout + RAM guard, 4 procedural paper surface finishes, recessed inner bevel), wire into `engine.rs` (when `coord.is_none()`), `tiled.rs` (once post-stitch), and `lut_bake.rs` (`paper_frame.active = false`), add `frame_presets()` and 5 Polaroid/Instax starter looks in `catalog.rs`.
- [ ] **Step 4:** Run `cargo test -p spektrafilm-studio` — expected PASS.
- [ ] **Step 5:** Commit `feat(frame): add physical photo-paper border engine with Polaroid and Instax formats`.

---

### Task 4: Windows UI — Rebrand to *Laterna Magica*, Tactile Analog Hardware UI, ASCII Logo, Toggleable Shadows & Frame Tab

**Files:**
- Modify: `crates/spektrafilm-gui/Cargo.toml`
- Modify: `crates/spektrafilm-gui/src/theme.rs`
- Modify: `crates/spektrafilm-gui/src/components.rs`
- Modify: `crates/spektrafilm-gui/src/histogram.rs`
- Modify: `crates/spektrafilm-gui/src/state.rs`
- Create: `crates/spektrafilm-gui/src/tabs/frame.rs`
- Modify: `crates/spektrafilm-gui/src/tabs/mod.rs`
- Modify: `crates/spektrafilm-gui/src/tabs/defects.rs`
- Modify: `crates/spektrafilm-gui/src/tabs/setup.rs`
- Modify: `crates/spektrafilm-gui/src/panels.rs`
- Modify: `crates/spektrafilm-gui/src/canvas.rs`
- Modify: `crates/spektrafilm-gui/src/main.rs`
- Test: `crates/spektrafilm-gui/tests/v03_gui_state.rs`

**Interfaces:**
- Consumes: `PaperFrameParams`, `frame_presets`, `StudioRecipe::randomize_defect_seeds`, `StudioRecipe::with_batch_file_seed`.
- Produces: `StudioThemeConfig::{tactile_shadows, canvas_card_shadow}`, `InspectorTab::Frame`, `LaternaMagica` binary target, ASCII logo render helpers.

- [ ] **Step 1:** Add failing GUI state tests in `crates/spektrafilm-gui/tests/v03_gui_state.rs` checking `StudioThemeConfig::default()` has `tactile_shadows == true` & `canvas_card_shadow == true`, `reset_to_original_for_import` randomizes defect seeds, `load_preset_by_id` rolls fresh seeds when `auto_randomize_seed == true` and keeps seed when `false`, and `InspectorTab::Frame` is available.
- [ ] **Step 2:** Run `cargo test -p spektrafilm-gui` — expected FAIL.
- [ ] **Step 3:** Implement tactile themes (`laterna_tactile`, `studio_mint`, `leica_graphite`) + `tactile_shadows` & `canvas_card_shadow` toggles in `theme.rs`; tactile dual-shadow/bevel cards, hardware keys, glowing CTA, custom recessed slider, and ASCII *Laterna Magica* logo helpers in `components.rs`; sleek thin-line glowing RGB curves in `histogram.rs`; `tabs/frame.rs`; `Auto-Seed` toggle in `tabs/defects.rs`; theme & shadow toggles in `tabs/setup.rs` & topbar; ASCII empty state + toggleable print-card shadow in `canvas.rs`; rebranded title/About/batch per-file seeds in `main.rs`; add `[[bin]] name = "LaternaMagica"` in `crates/spektrafilm-gui/Cargo.toml`.
- [ ] **Step 4:** Run `cargo test -p spektrafilm-gui` — expected PASS.
- [ ] **Step 5:** Commit `feat(gui): rebrand to Laterna Magica with tactile hardware UI, ASCII logo, and Frame tab`.

---

### Task 5: Android UI — Rebrand to *Laterna Magica*, Unified Tactile Hardware UI, ASCII Logo, Frame Tab & Parity Polish

**Files:**
- Modify: `android/app/src/main/res/values/strings.xml`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/nativebridge/NativeBridge.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/data/Models.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/theme/DarkroomTheme.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/components/StudioComponents.kt`
- Create: `android/app/src/main/java/de/spektrafilm/studio/ui/tabs/FrameTab.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/tabs/FilmTab.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/tabs/OpticsTab.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/tabs/DefectsTab.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/tabs/SetupTab.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/StudioViewModel.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/MainActivity.kt`

- [ ] **Step 1:** Update `strings.xml` (`Laterna Magica`), `NativeBridge.kt` (`nativeFreshRandomSeed`), `Models.kt` (Frame presets/aspect/color/finish helpers + `RecipeEditor` paper_frame & auto_randomize_seed accessors + `InspectorTab.Frame`).
- [ ] **Step 2:** Upgrade `DarkroomTheme.kt` & `StudioComponents.kt` with matching *Laterna Magica* tactile neutral-charcoal palettes (`LaternaTactile`, `StudioMint`, `LeicaGraphite`), toggleable `tactileShadows` + `canvasCardShadow`, custom `drawBehind` dual-shadow tactile cards/buttons/recessed sliders, ASCII *Laterna Magica* header & empty-state logo, and letterbox-clamped focus-pick taps.
- [ ] **Step 3:** Create `FrameTab.kt`, update `FilmTab.kt` (`[APPROX]` toggle), `OpticsTab.kt` (collapsible `Optisches Zentrum`), `DefectsTab.kt` (`Auto-Seed` + `Neu würfeln`), `SetupTab.kt` (shadow toggles + tactile themes + Polaroid/Instax starter looks), `StudioViewModel.kt` (per-image & preset seed randomization + shadow toggle persistence), and `MainActivity.kt` (9 tabs, `OpenDocument` for depth maps, quick shadow toggle button, Laterna Magica ASCII brand header).
- [ ] **Step 4:** Verify Kotlin compilation with portable JDK 17 + Gradle 8.11.1 (`:app:compileDebugKotlin --no-daemon`) — expected `BUILD SUCCESSFUL`.
- [ ] **Step 5:** Commit `feat(android): rebrand to Laterna Magica with unified tactile UI, ASCII logo, and Frame tab`.

---

### Task 6: Packaging Scripts, Release Verification (Windows + Android APK) & Whole-Branch Final Review

**Files:**
- Modify: `scripts/package_windows.ps1`
- Modify: `scripts/build_android.ps1`

- [ ] **Step 1:** Update `scripts/package_windows.ps1` to build `LaternaMagica` and package `dist\LaternaMagica-win64\LaternaMagica.exe` (with CLI tools, 90 profiles, presets, ICC, licenses, MinGW DLLs) and update `scripts/build_android.ps1` to sync `data\presets` as well and output `dist\LaternaMagica-android-arm64.apk`.
- [ ] **Step 2:** Run full workspace test suite (`cargo test --workspace`) — expected 0 failures.
- [ ] **Step 3:** Build & verify Windows Portable Release (`scripts/package_windows.ps1`) + smoke-launch `dist\LaternaMagica-win64\LaternaMagica.exe` (confirm alive >2 s, 90 profiles).
- [ ] **Step 4:** Build & verify Android `arm64-v8a` APK (`scripts/build_android.ps1`) + inspect APK ZIP (`lib/arm64-v8a/libspektrafilm_ffi.so`, 90 profiles, ICC, licenses).
- [ ] **Step 5:** Dispatch fresh whole-branch code reviewer (`research` subagent, `Model: "pro"`), apply any Critical/Important fixes via TDD, re-verify full test suite + release artifacts, and commit cleanly.
