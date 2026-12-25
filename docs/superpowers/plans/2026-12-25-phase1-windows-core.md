# Spektrafilm Studio — Phase 1 Implementation Plan (Shared Core, Windows Standalone & AI-Agent Interface)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **Scope Note (Plan 1 of 2):** This plan delivers **Phase 1** — the shared Android-ready Rust+GPU core, Lumix LUT engine, Adobe RGB/sRGB ICC pipeline, standalone portable Windows app (`SpektrafilmStudio.exe`), and AI-Agent CLI + local `stdio` MCP server (`spektrafilm-cli.exe`). Once Phase 1 is running and verified on real Lumix S9, Samsung S24, and AI-art images, **Plan 2** will wrap this exact shared Rust core into the native Kotlin/Jetpack Compose Android APK (`arm64-v8a`).

**Goal:** Build a portable, bloat-free Windows standalone analog film studio and AI-agent interface (`Spektrafilm Studio`) on top of `spektrafilm-rs` with full Adobe RGB/sRGB color management, bidirectional Lumix `.cube`/`.vlt` LUT compatibility, and guaranteed 100% original-resolution export.

**Architecture:** Extend `turbasvin/spektrafilm-rs` (Rust + `wgpu` WGSL compute shaders + `rawler`) with two focused shared crates — `spektrafilm-lut` (`.cube`/`.vlt` parsing, tetrahedral interpolation, Lumix S9 export) and `spektrafilm-studio` (recipe schema, portable `./user/` preset/LUT store, ICC-aware RAW/JPG/PNG/TIFF I/O, 3-mode render engine) — consumed uniformly by the refactored `spektrafilm-gui` desktop app and the extended `spektrafilm-cli` (headless JSON-CLI + embedded `stdio` MCP server).

**Tech Stack:** Rust stable (≥ 1.85, edition 2024), `wgpu` 24 (DX12/Vulkan WGSL), `egui`/`eframe` 0.31, `rawler` 0.7, `image` 0.25, `img-parts` 0.3, `kamadak-exif` 0.5, `zip` 2, `serde`/`serde_json`, `clap` 4, `rayon` 1.10.

**Spec:** [design-spektrafilm-studio.md](file:///C:/Users/LarsJ/.gemini/antigravity/brain/b492e094-d50e-4ea7-9aea-363b711d1293/design-spektrafilm-studio.md) (copied into `docs/superpowers/specs/2026-12-25-spektrafilm-studio-design.md` in Task 1)

---

## Global Constraints

- Workspace path: `C:\Users\LarsJ\.gemini\antigravity\scratch\spektrafilm-studio` (git repository).
- Licensing: Code stays **GPL-3.0**; bundled Spektrafilm JSON profiles & spectral LUTs keep **CC BY-SA 4.0** with `SPEKTRAFILM_LICENSE.txt` unmodified and visible attribution ("film modeling powered by spektrafilm").
- Pure Rust decoding only: RAW (`.RW2`, `.DNG`, `.ARW`, `.CR2`/`.CR3`, `.NEF`, `.ORF` via `rawler`) + JPG, PNG, TIFF (`image`). No `lensfun`, no `libjxl`/`libheif`/`LibRaw` C++ codecs.
- Color spaces: **Adobe RGB (1998)** default + **sRGB** selectable, with embedded ICC profiles on exported JPG/PNG/TIFF and auto-detection on JPG/PNG load.
- Export resolution: `render_full` and GUI Export ALWAYS output **100% original pixel dimensions** (never silently downscale).
- Portable storage on Windows: `./user/presets/` and `./user/luts/` next to the `.exe` (overridable via `--user-dir`), shared across GUI, CLI, and MCP.
- Non-destructive AI-agent defaults: CLI/MCP never overwrite input files unless `overwrite: true` is explicitly passed; MCP supports `--allowed-dir` sandboxing.
- Android readiness: OpenBLAS `#[cfg]` gates in `spektrafilm-core` and `spektrafilm-gpu` must exclude `target_os = "android"` alongside Windows.

## Review Focus

1. **Portrait-rotated Samsung S24 / Lumix S9 JPGs (EXIF Orientation 6/8):** Must decode upright with swapped width/height and export upright with Orientation reset to 1 so photos never save sideways. *(Pinned in Task 5)*
2. **Adobe RGB exports missing embedded ICC profiles:** Exported Adobe RGB JPEGs/PNGs without ICC look washed-out in Windows/browsers; exported bytes must contain the verified ICC profile marker. *(Pinned in Task 5)*
3. **Real-world `.cube` / `.vlt` quirks & HDR pixels:** Lumix `.cube` files with UTF-8 BOM, CRLF line endings, `#LUMIXPHOTOSTYLE` comments, or linear input pixels outside `[0, 1]` must parse cleanly and clamp safely without NaN/panics. *(Pinned in Task 3)*
4. **Mode 3 (*LUT + Analog-Optik*) color drift:** Adding Spektrafilm grain over a user's Lumix LUT must preserve the LUT's mean RGB color (no unintended tint/contrast shift) and pass an identity LUT cleanly. *(Pinned in Task 6)*
5. **AI-agent path traversal & accidental overwrite:** MCP calls passing `../` outside `--allowed-dir` or targeting the input path without `overwrite: true` must fail cleanly before writing anything. *(Pinned in Task 7)*

---

## File Structure

- `Cargo.toml` — Workspace manifest adding `spektrafilm-lut` and `spektrafilm-studio` members and shared dependencies.
- `crates/spektrafilm-core/Cargo.toml`, `crates/spektrafilm-gpu/Cargo.toml` — Add `not(target_os = "android")` to OpenBLAS `cfg` gates.
- `crates/spektrafilm-math/src/colorspace.rs` — Adobe RGB (1998) & Panasonic V-Gamut matrices, Adobe RGB CCTF, Panasonic V-Log OETF/EOTF.
- `crates/spektrafilm-lut/src/` — `lib.rs`, `cube.rs`, `vlt.rs`, `interp.rs`, `lumix_export.rs`.
- `crates/spektrafilm-studio/src/` — `lib.rs`, `recipe.rs`, `store.rs`, `io.rs`, `inspect.rs`, `engine.rs`, `mode3.rs`, `lut_bake.rs`.
- `crates/spektrafilm-cli/src/` — `main.rs` (extended JSON-CLI), `mcp.rs` (local `stdio` JSON-RPC 2.0 MCP server).
- `crates/spektrafilm-gui/src/` — `main.rs` (entry + app state), `theme.rs` (darkroom palette), `panels.rs` (compact 4-section + collapsed Expert controls), `canvas.rs` (zoom/pan/split-wipe/drag-drop), `export_dialog.rs` (full-res & batch export UI).
- `data/icc/` — `AdobeCompat-v4.icc`, `sRGB-v4.icc` (from `andreavolpato/spektrafilm`).
- `data/license/` — `SPEKTRAFILM_LICENSE.txt` (from `andreavolpato/spektrafilm`).
- `scripts/package_windows.ps1` — Builds portable `dist/SpektrafilmStudio-win64/` bundle.

---

### Task 1: Toolchain Setup, Repository Bootstrap & Android Portability Gate

**Files:**
- Create: `C:\Users\LarsJ\.gemini\antigravity\scratch\spektrafilm-studio\` (cloned from `turbasvin/spektrafilm-rs`)
- Create: `docs/superpowers/specs/2026-12-25-spektrafilm-studio-design.md`
- Create: `docs/superpowers/plans/2026-12-25-phase1-windows-core.md`
- Create: `data/icc/AdobeCompat-v4.icc`, `data/icc/sRGB-v4.icc`, `data/license/SPEKTRAFILM_LICENSE.txt`
- Modify: `crates/spektrafilm-core/Cargo.toml`
- Modify: `crates/spektrafilm-gpu/Cargo.toml`

**Interfaces:**
- Consumes: upstream `turbasvin/spektrafilm-rs` workspace + ICC/license assets from `andreavolpato/spektrafilm`
- Produces: compiling Rust workspace on Windows with `cargo test --workspace` passing and Android-safe OpenBLAS `cfg` gates

- [ ] **Step 1: Install Git & Rust toolchain (if missing) via `winget` / `rustup`**

Run in PowerShell:
```powershell
winget install --id Git.Git -e --accept-source-agreements --accept-package-agreements
winget install --id Rustlang.Rustup -e --accept-source-agreements --accept-package-agreements
```
Verify: `git --version` and `rustc --version` (must be `>= 1.85.0`) and `cargo --version`. Ensure MSVC C++ build tools are present (`link.exe` / VS Build Tools) if needed by `cargo build`.

- [ ] **Step 2: Clone `turbasvin/spektrafilm-rs` and fetch ICC + license assets**

Clone into `C:\Users\LarsJ\.gemini\antigravity\scratch\spektrafilm-studio`, re-init clean branch `main` (preserving upstream attribution & GPL-3.0 `LICENSE`), download `AdobeCompat-v4.icc`, `sRGB-v4.icc`, and `SPEKTRAFILM_LICENSE.txt` from `https://raw.githubusercontent.com/andreavolpato/spektrafilm/main/src/spektrafilm/data/...` into `data/icc/` and `data/license/`, and copy the approved design doc and this plan into `docs/superpowers/`.

- [ ] **Step 3: Guard OpenBLAS for Android in `spektrafilm-core/Cargo.toml` and `spektrafilm-gpu/Cargo.toml`**

Change `[target.'cfg(all(not(target_os = "macos"), not(target_os = "windows")))'.dependencies]` in both files to:
`[target.'cfg(all(not(target_os = "macos"), not(target_os = "windows"), not(target_os = "android")))'.dependencies]`

- [ ] **Step 4: Run baseline workspace tests to confirm clean Windows build**

Run: `cargo test --workspace`
Expected: All existing `spektrafilm-math`, `spektrafilm-model`, `spektrafilm-core`, and `spektrafilm-gpu` tests compile and PASS.

- [ ] **Step 5: Commit**

```powershell
git add -A
git commit -m "chore: bootstrap spektrafilm-studio workspace with ICC assets and Android cfg guard"
```

---

### Task 2: Adobe RGB (1998) & Panasonic V-Log / V-Gamut Color Math

**Files:**
- Modify: `crates/spektrafilm-math/src/colorspace.rs`
- Modify: `crates/spektrafilm-core/src/input_gamut.rs` (register `"Adobe RGB"` primaries if matrix table lives here)
- Test: `crates/spektrafilm-math/src/colorspace.rs` (unit tests module)

**Interfaces:**
- Consumes: `spektrafilm_math::colorspace::{SRGB_TO_XYZ_F64, XYZ_TO_SRGB_F64, mat3_mul}`
- Produces:
  - `pub const ADOBE_RGB_TO_XYZ_F64: [[f64; 3]; 3]` and `pub const XYZ_TO_ADOBE_RGB_F64: [[f64; 3]; 3]`
  - `pub const VGAMUT_TO_XYZ_F64: [[f64; 3]; 3]` and `pub const XYZ_TO_VGAMUT_F64: [[f64; 3]; 3]`
  - `pub fn adobe_rgb_encode(linear: f64) -> f64` / `pub fn adobe_rgb_decode(encoded: f64) -> f64` (`gamma = 563.0 / 256.0`)
  - `pub fn vlog_encode(linear: f64) -> f64` / `pub fn vlog_decode(encoded: f64) -> f64` (Panasonic V-Log spec: `cut1 = 0.01`, `b = 0.00873`, `c = 0.241514`, `d = 0.598206`, `cut2 = 0.181`)
  - `pub fn srgb_encode(linear: f64) -> f64` / `pub fn srgb_decode(encoded: f64) -> f64`
  - `pub fn mat3_mul_f64(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3]`
  - `pub fn convert_rgb_linear(rgb: [f64; 3], src_to_xyz: &[[f64; 3]; 3], xyz_to_dst: &[[f64; 3]; 3]) -> [f64; 3]`

- [ ] **Step 1: Write failing color-math unit tests in `crates/spektrafilm-math/src/colorspace.rs`**

```rust
#[test]
fn test_adobe_rgb_cctf_and_matrix_roundtrip() {
    for &x in &[0.0, 0.01, 0.18, 0.5, 1.0] {
        let enc = adobe_rgb_encode(x);
        let dec = adobe_rgb_decode(enc);
        assert!((dec - x).abs() < 1e-12, "x={x} dec={dec}");
    }
    let rgb = [0.25, 0.55, 0.80];
    let back = convert_rgb_linear(
        convert_rgb_linear(rgb, &ADOBE_RGB_TO_XYZ_F64, &XYZ_TO_SRGB_F64),
        &SRGB_TO_XYZ_F64,
        &XYZ_TO_ADOBE_RGB_F64,
    );
    for c in 0..3 {
        assert!((back[c] - rgb[c]).abs() < 1e-4, "c={c}");
    }
}

#[test]
fn test_vlog_roundtrip_and_midgray_reference() {
    // Panasonic V-Log spec: 18% reflectance (0.18) maps to ~0.423311
    let mid = vlog_encode(0.18);
    assert!((mid - 0.423311).abs() < 1e-4, "mid={mid}");
    for &x in &[0.0, 0.005, 0.01, 0.18, 1.0, 10.0] {
        let dec = vlog_decode(vlog_encode(x));
        assert!((dec - x).abs() < 1e-6, "x={x} dec={dec}");
    }
    assert!(adobe_rgb_encode(-0.05).is_finite());
    assert!(vlog_encode(-0.05).is_finite());
}
```

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p spektrafilm-math test_adobe_rgb_cctf`
Expected: FAIL with unresolved functions/constants.

- [ ] **Step 3: Implement Adobe RGB, sRGB, and Panasonic V-Log/V-Gamut constants & functions in `crates/spektrafilm-math/src/colorspace.rs`**

Use standard Adobe RGB (1998) D65 primaries (`R(0.64,0.33)`, `G(0.21,0.71)`, `B(0.15,0.06)`), `gamma = 563.0 / 256.0`, and Panasonic V-Gamut D65 primaries (`R(0.730,0.280)`, `G(0.165,0.840)`, `B(0.100,-0.030)`) with exact Panasonic V-Log piecewise OETF/EOTF. Clamp negative inputs to `0.0` before fractional `powf`/`log10` so HDR/out-of-gamut pixels never produce `NaN`. Register `"Adobe RGB"` wherever `spektrafilm-core` maps named input/output color spaces.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p spektrafilm-math -p spektrafilm-core`
Expected: PASS.

- [ ] **Step 5: Commit**

```powershell
git add crates/spektrafilm-math crates/spektrafilm-core
git commit -m "feat(math): add Adobe RGB (1998) and Panasonic V-Log/V-Gamut color space conversions"
```

---

### Task 3: `spektrafilm-lut` Crate — `.cube` & `.vlt` Parser, Tetrahedral Interpolation & Lumix S9 Writer

**Files:**
- Modify: `Cargo.toml` (add `"crates/spektrafilm-lut"` to workspace members & `[workspace.dependencies]`)
- Create: `crates/spektrafilm-lut/Cargo.toml`
- Create: `crates/spektrafilm-lut/src/lib.rs`
- Create: `crates/spektrafilm-lut/src/cube.rs`
- Create: `crates/spektrafilm-lut/src/vlt.rs`
- Create: `crates/spektrafilm-lut/src/interp.rs`
- Create: `crates/spektrafilm-lut/src/lumix_export.rs`
- Test: `crates/spektrafilm-lut/tests/lut_tests.rs`

**Interfaces:**
- Consumes: `spektrafilm_math::image::ImageBuf`, `spektrafilm_math::colorspace::*`
- Produces:
  - `pub enum LutColorSpace { Srgb, AdobeRgb, VLog }`
  - `pub enum LumixPhotoStyle { VLog, Standard, Flat, Custom(String) }`
  - `pub struct Lut3D { pub title: Option<String>, pub size: usize, pub domain_min: [f32; 3], pub domain_max: [f32; 3], pub photostyle: Option<LumixPhotoStyle>, pub table: Vec<[f32; 3]> }`
  - `Lut3D::identity(size: usize) -> Self`
  - `Lut3D::from_cube_str(text: &str) -> Result<Self>` (handles 3D and 1D `.cube`, UTF-8 BOM, CRLF, `#LUMIXPHOTOSTYLE`)
  - `Lut3D::from_vlt_str(text: &str) -> Result<Self>` (handles Panasonic 17-point `.vlt` 3D LUT)
  - `Lut3D::from_file(path: &Path) -> Result<Self>`
  - `Lut3D::sample_tetrahedral(&self, rgb: [f32; 3]) -> [f32; 3]`
  - `Lut3D::apply_encoded_image(&self, img: &ImageBuf, strength: f32) -> ImageBuf`
  - `pub fn write_lumix_cube(lut: &Lut3D, photostyle: Option<&str>, path: &Path) -> Result<()>` (emits `TITLE`, `#LUMIXPHOTOSTYLE`, `LUT_3D_SIZE`, `DOMAIN_MIN`, `DOMAIN_MAX`, blank line, 6-decimal RGB rows matching upstream `formats/lumix.py`)
  - `pub fn sanitize_lumix_filename(raw: &str) -> String` (half-width ASCII alphanumeric + `_-`, max 95 chars)

- [ ] **Step 1: Scaffold `crates/spektrafilm-lut` and write failing integration tests (including Review Focus #3)**

In `crates/spektrafilm-lut/tests/lut_tests.rs`:
```rust
#[test]
fn test_cube_bom_crlf_lumix_header_and_tetrahedral_identity() {
    let cube = "\u{feff}TITLE \"S9 Portra\"\r\n#LUMIXPHOTOSTYLE VLOG\r\nLUT_3D_SIZE 2\r\nDOMAIN_MIN 0 0 0\r\nDOMAIN_MAX 1 1 1\r\n\r\n0 0 0\r\n1 0 0\r\n0 1 0\r\n1 1 0\r\n0 0 1\r\n1 0 1\r\n0 1 1\r\n1 1 1\r\n";
    let lut = Lut3D::from_cube_str(cube).unwrap();
    assert_eq!(lut.size, 2);
    assert_eq!(lut.photostyle, Some(LumixPhotoStyle::VLog));
    let out = lut.sample_tetrahedral([0.3, 0.6, 0.9]);
    for c in 0..3 { assert!((out[c] - [0.3, 0.6, 0.9][c]).abs() < 1e-5); }
    // HDR out-of-range pixel clamps cleanly without NaN
    let hdr = lut.sample_tetrahedral([-0.5, 2.5, 0.5]);
    assert_eq!(hdr, [0.0, 1.0, 0.5]);
}

#[test]
fn test_vlt_17_point_parse_and_sample() {
    // Build synthetic 17^3 .vlt with VLT header and verify round-trip sample at (0.5, 0.25, 0.75)
}

#[test]
fn test_lumix_filename_sanitization_and_export_format() {
    let long_unicode = format!("ÄÖÜ_Kodak Portra 400 ✨ {}", "x".repeat(120));
    let clean = sanitize_lumix_filename(&long_unicode);
    assert!(clean.is_ascii());
    assert!(clean.len() <= 95);
    assert!(!clean.contains(' '));
}
```

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p spektrafilm-lut`
Expected: FAIL (unimplemented items).

- [ ] **Step 3: Implement `cube.rs`, `vlt.rs`, `interp.rs`, and `lumix_export.rs`**

Follow Adobe `.cube` red-fastest indexing (`index = r + size * (g + size * b)`), standard 6-tetrahedron tetrahedral interpolation (clamping normalized coordinates to `[0.0, 1.0]`), 1D `.cube` promotion to diagonal 3D LUT or direct 1D lookup, Panasonic `.vlt` parser (skipping `VLT` header / `LUT_3D_SIZE 17` / comments and scaling integer `[0, 4095]` or float `[0.0, 1.0]` entries automatically), and Lumix-strict `.cube` writer matching `andreavolpato/spektrafilm/src/spektrafilm_lut_creator/formats/lumix.py`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p spektrafilm-lut`
Expected: All tests PASS.

- [ ] **Step 5: Commit**

```powershell
git add Cargo.toml crates/spektrafilm-lut
git commit -m "feat(lut): add .cube/.vlt parser, tetrahedral 3D interpolation, and Lumix S9 writer"
```

---

### Task 4: `spektrafilm-studio` (Part 1) — Recipe Schema (`schema_version: 1`), Portable User Store & `.sfpreset.zip` Bundles

**Files:**
- Modify: `Cargo.toml` (add `"crates/spektrafilm-studio"`, plus `zip`, `img-parts`, `kamadak-exif`)
- Create: `crates/spektrafilm-studio/Cargo.toml`
- Create: `crates/spektrafilm-studio/src/lib.rs`
- Create: `crates/spektrafilm-studio/src/recipe.rs`
- Create: `crates/spektrafilm-studio/src/store.rs`
- Test: `crates/spektrafilm-studio/tests/recipe_store_tests.rs`

**Interfaces:**
- Consumes: `spektrafilm_core::params::RuntimeParams`, `spektrafilm_lut::{Lut3D, LutColorSpace}`
- Produces:
  - `pub const RECIPE_SCHEMA_VERSION: u32 = 1;`
  - `pub enum WorkflowMode { Spektrafilm, SpektrafilmPlusLut, LutPlusAnalogOptics }`
  - `pub enum WorkingColorSpace { AdobeRgb, Srgb }` (default: `AdobeRgb`)
  - `pub enum LutPlacement { PreFilm, PostFilm }` (default: `PostFilm`)
  - `pub enum ExportFormat { Jpeg, Png8, Png16, Tiff16 }`
  - `pub enum ExportBackend { GpuF32, CpuF64 }`
  - `pub struct PreConditioningParams { pub softening_sigma: f32, pub highlight_headroom: f32 }`
  - `pub struct LutStageParams { pub lut_id: Option<String>, pub lut_name: Option<String>, pub strength: f32, pub placement: LutPlacement, pub input_space: LutColorSpace }`
  - `pub struct ExportParams { pub format: ExportFormat, pub jpeg_quality: u8, pub output_color_space: WorkingColorSpace, pub backend: ExportBackend }`
  - `pub struct StudioRecipe { pub schema_version: u32, pub name: String, pub mode: WorkflowMode, pub input_color_space_override: Option<WorkingColorSpace>, pub film_profile: String, pub print_profile: Option<String>, pub scan_film: bool, pub runtime: RuntimeParams, pub preconditioning: PreConditioningParams, pub lut: LutStageParams, pub export: ExportParams }`
  - `StudioRecipe::from_json_str(s: &str) -> Result<Self>` (rejects unsupported `schema_version > 1`)
  - `pub struct UserStore { root: PathBuf }` (`default_portable_near_exe()`, `new(dir)`, `import_lut(path) -> Result<LutEntry>`, `list_luts() -> Result<Vec<LutEntry>>`, `resolve_lut(lut_id) -> Result<PathBuf>`, `save_preset(recipe) -> Result<PathBuf>`, `load_preset(id) -> Result<StudioRecipe>`, `list_presets() -> Result<Vec<PresetSummary>>`, `export_preset_bundle(recipe, out_zip) -> Result<()>`, `import_preset_bundle(zip_path) -> Result<StudioRecipe>`)

- [ ] **Step 1: Write failing tests for recipe serialization, validation, portable store & `.sfpreset.zip` round-trip**

In `crates/spektrafilm-studio/tests/recipe_store_tests.rs`:
- Verify default `StudioRecipe` has `schema_version == 1`, `export.output_color_space == WorkingColorSpace::AdobeRgb`, `export.jpeg_quality == 95`, `lut.placement == LutPlacement::PostFilm`.
- Verify `from_json_str` fails clearly on `schema_version: 99`, and tolerates unknown extra fields.
- Verify `UserStore` imports a `.cube` file into `<tmp>/user/luts/`, saves a preset referencing its `lut_id`, exports a `.sfpreset.zip`, and imports that `.sfpreset.zip` into a second empty `UserStore` where `resolve_lut` succeeds immediately!
- Verify `resolve_lut("nonexistent")` returns an explicit error naming the missing `lut_id`.

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p spektrafilm-studio --test recipe_store_tests`
Expected: FAIL.

- [ ] **Step 3: Implement `recipe.rs` and `store.rs`**

Use `serde` with `#[serde(default)]` on optional fields, deterministic slug IDs for imported LUTs/presets, and `zip::ZipWriter`/`ZipArchive` storing `recipe.sfrecipe.json` + optional `lut/<filename>` inside `.sfpreset.zip`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p spektrafilm-studio --test recipe_store_tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```powershell
git add Cargo.toml crates/spektrafilm-studio
git commit -m "feat(studio): add versioned StudioRecipe schema, portable UserStore, and .sfpreset.zip bundles"
```

---

### Task 5: `spektrafilm-studio` (Part 2) — ICC-Aware Image I/O (RAW/JPG/PNG/TIFF), EXIF Orientation & Inspection

**Files:**
- Create: `crates/spektrafilm-studio/src/io.rs`
- Create: `crates/spektrafilm-studio/src/inspect.rs`
- Modify: `crates/spektrafilm-studio/src/lib.rs`
- Test: `crates/spektrafilm-studio/tests/io_icc_tests.rs`

**Interfaces:**
- Consumes: `spektrafilm_math::{image::ImageBuf, colorspace::*}`, `crate::recipe::{WorkingColorSpace, ExportParams, ExportFormat}`, `rawler`, `image`, `img_parts`, `exif`
- Produces:
  - `pub struct SourceMetadata { pub original_width: u32, pub original_height: u32, pub format: String, pub detected_icc: Option<WorkingColorSpace>, pub camera_make: Option<String>, pub camera_model: Option<String>, pub raw_exif_bytes: Option<Vec<u8>> }`
  - `pub struct LoadedImage { pub linear_srgb_primaries: ImageBuf, pub metadata: SourceMetadata, pub is_raw: bool }` (Wait: store linear RGB in **wide Rec.2020 or Adobe RGB/ProPhoto primaries** so Adobe RGB wide-gamut colors are NEVER clipped to sRGB before Spektrafilm! Let's pin: `pub linear_rec2020: ImageBuf` — linear ITU-R BT.2020 encompasses both Adobe RGB and sRGB completely AND is natively supported by `spektrafilm-core`'s Hanatos spectral upsampling!)
  - `pub fn load_image(path: &Path, fallback_space: WorkingColorSpace) -> Result<LoadedImage>`
  - `pub fn save_image(path: &Path, linear_rec2020: &ImageBuf, export: &ExportParams, data_dir: &Path, source_meta: Option<&SourceMetadata>) -> Result<()>`
  - `pub struct ImageInspection { pub path: String, pub width: u32, pub height: u32, pub format: String, pub detected_icc: Option<WorkingColorSpace>, pub mean_luma: f32, pub shadow_clip_pct: f32, pub highlight_clip_pct: f32, pub camera_model: Option<String> }`
  - `pub fn inspect_image(path: &Path, fallback_space: WorkingColorSpace) -> Result<ImageInspection>`

- [ ] **Step 1: Write failing tests covering Review Focus #1 (EXIF rotation) & Review Focus #2 (Adobe RGB ICC embedding)**

In `crates/spektrafilm-studio/tests/io_icc_tests.rs`:
- `test_exif_orientation_6_loads_upright`: Write a 4×2 JPEG with an EXIF Orientation=6 tag via `img-parts`, call `load_image`, assert `loaded.linear_rec2020.width == 2 && loaded.linear_rec2020.height == 4`.
- `test_adobe_rgb_jpeg_embeds_icc_and_auto_detects`: Call `save_image` with `ExportFormat::Jpeg` and `WorkingColorSpace::AdobeRgb`, assert output file has `ICC_PROFILE\0` APP2 segment matching `data/icc/AdobeCompat-v4.icc`, then call `load_image` on it and assert `metadata.detected_icc == Some(WorkingColorSpace::AdobeRgb)` and pixel round-trip within 8-bit tolerance (`< 0.02`).
- `test_rgba_png_and_16bit_png_tiff_full_res`: Load a 10×8 RGBA PNG with alpha=0.5, verify clean compositing and 10×8 output for `Png8`, `Png16`, and `Tiff16` with embedded ICC.
- `test_inspect_image_clipping_metrics`: Verify `inspect_image` reports accurate dimensions and highlight/shadow clipping percentages on a synthetic test PNG.

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p spektrafilm-studio --test io_icc_tests`
Expected: FAIL.

- [ ] **Step 3: Implement `io.rs` and `inspect.rs`**

Key details:
- Working interchange buffer is **linear `ITU-R BT.2020`** (`linear_rec2020`), so wide-gamut Adobe RGB greens/cyans and RAW colors survive end-to-end without gamut clipping.
- On JPG/PNG load: parse EXIF Orientation (1..8) and apply exact rotation/flip before color conversion; detect ICC profile (`img-parts` for JPEG APP2 / PNG `iCCP` chunk, checking profile description for `"Adobe"` / `"ClayRGB"` vs `"sRGB"`). Decode with `adobe_rgb_decode` + `ADOBE_RGB_TO_XYZ_F64 → XYZ_TO_REC2020_F64` or `srgb_decode` + `SRGB_TO_XYZ_F64 → XYZ_TO_REC2020_F64`.
- On RAW load (`.rw2`, `.dng`, `.arw`, `.cr2`, `.cr3`, `.nef`, `.orf`): decode via `rawler` (reusing upstream `decode_raw_gui` demosaic/WB/camera-to-XYZ matrix logic) → linear Rec.2020.
- On save: convert `linear_rec2020` → target output primaries (`AdobeRgb` or `Srgb`), apply target CCTF (`adobe_rgb_encode` or `srgb_encode`), encode JPEG (quality `export.jpeg_quality`), PNG 8/16-bit, or TIFF 16-bit, and embed `data/icc/AdobeCompat-v4.icc` or `data/icc/sRGB-v4.icc` (plus sanitized EXIF with Orientation=1 on JPEG).

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p spektrafilm-studio --test io_icc_tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```powershell
git add crates/spektrafilm-studio
git commit -m "feat(studio): add ICC-aware RAW/JPG/PNG/TIFF I/O, EXIF orientation, and image inspection"
```

---

### Task 6: `spektrafilm-studio` (Part 3) — 3-Mode Render Engine, Mode-3 Color-Preserving Grain & Lumix S9 LUT Bake

**Files:**
- Create: `crates/spektrafilm-studio/src/engine.rs`
- Create: `crates/spektrafilm-studio/src/mode3.rs`
- Create: `crates/spektrafilm-studio/src/lut_bake.rs`
- Modify: `crates/spektrafilm-studio/src/lib.rs`
- Test: `crates/spektrafilm-studio/tests/engine_tests.rs`

**Interfaces:**
- Consumes: `spektrafilm_core::{pipeline::Pipeline, profile}`, `spektrafilm_gpu::{ComputeBackend, cpu_backend::CpuBackend, wgpu_backend::WgpuBackend}`, `spektrafilm_model::{grain, diffusion}`, `spektrafilm_lut::{Lut3D, LutColorSpace, write_lumix_cube}`, `crate::{recipe::*, store::UserStore, io::*}`
- Produces:
  - `pub struct RenderResult { pub linear_rec2020: ImageBuf, pub elapsed_ms: u64, pub backend_used: String }`
  - `pub struct StudioEngine { data_dir: PathBuf, ... }`
  - `StudioEngine::new(data_dir: PathBuf) -> Result<Self>`
  - `StudioEngine::list_film_profiles(&self) -> Result<Vec<String>>`
  - `StudioEngine::list_print_profiles(&self) -> Result<Vec<String>>`
  - `StudioEngine::render_image(&self, input_linear_rec2020: &ImageBuf, recipe: &StudioRecipe, store: &UserStore, max_dim: Option<u32>, force_backend: Option<ExportBackend>) -> Result<RenderResult>`
  - `StudioEngine::render_file_to_file(&self, input: &Path, output: &Path, recipe: &StudioRecipe, store: &UserStore, max_dim: Option<u32>, force_backend: Option<ExportBackend>, overwrite: bool) -> Result<RenderSummary>`
  - `StudioEngine::bake_lumix_lut(&self, recipe: &StudioRecipe, store: &UserStore, input_space: LutColorSpace, size: usize, output: &Path) -> Result<()>`

- [ ] **Step 1: Write failing tests covering all 3 modes, Review Focus #4 (Mode 3 color fidelity), 100% resolution guarantee & S9 `.cube` bake**

In `crates/spektrafilm-studio/tests/engine_tests.rs`:
- `test_mode3_identity_lut_and_color_preserving_grain`:
  - Run Mode 3 (`LutPlusAnalogOptics`) with identity 3D LUT + zero halation/diffusion/grain on a 32×32 color patch image → assert `max_abs_diff < 1e-3`.
  - Enable Spektrafilm grain (`particle_area` > 0) → assert pixel variance increases (grain present) AND mean RGB per channel stays within `< 0.015` of the clean LUT image (color preserved!).
- `test_mode1_and_mode2_full_resolution_preserved`:
  - Run `render_image` with `max_dim: None` on a 40×28 synthetic image in Mode 1 (`kodak_portra_400`) and Mode 2 (`SpektrafilmPlusLut` with a warm test LUT at 50% strength) → assert output is exactly 40×28 and finite.
- `test_preconditioning_softening_and_headroom`:
  - Verify `highlight_headroom > 0.0` smoothly compresses values near `1.0` monotonically without clipping artifacts, and `softening_sigma > 0.0` reduces high-frequency edge contrast.
- `test_bake_lumix_lut_s9_valid_cube`:
  - Bake a 17-point (fast test) `.cube` from `kodak_portra_400` for `LutColorSpace::VLog` → re-parse via `Lut3D::from_file` → assert `size == 17`, `photostyle == Some(LumixPhotoStyle::VLog)`, all table values finite in `[0.0, 1.0]`.

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p spektrafilm-studio --test engine_tests`
Expected: FAIL.

- [ ] **Step 3: Implement `engine.rs`, `mode3.rs`, and `lut_bake.rs`**

Key algorithms:
- **Pre-conditioning:** If `softening_sigma > 0`, apply separable Gaussian blur in linear space; if `highlight_headroom > 0`, apply smooth Reinhard-like shoulder roll-off `y = x / (1 + k * max(0, x - t))` on highlights before film exposure.
- **LUT color-space adapter:** Convert `linear_rec2020` ↔ LUT's `LutColorSpace` (`Srgb`, `AdobeRgb`, or `VLog`/V-Gamut), call `Lut3D::apply_encoded_image(&encoded, strength)`, convert back to `linear_rec2020`.
- **Mode 3 (`mode3.rs`):** (1) Linear optical passes before LUT: optional softening + physical halation scatter/blur (reusing `spektrafilm-model` halation kernel) + optional Black Pro Mist diffusion (`spektrafilm_model::diffusion`). (2) Apply imported Lumix LUT with strength. (3) Color-preserving Spektrafilm grain: map linear RGB `x` into synthetic neutral optical density `D = -log10(clamp(x, 1e-4, 1.0))` (so `D ∈ [0, 4]`), run `spektrafilm_model::grain::apply_grain_to_density`, invert `x' = 10^(-D')`, and match local channel mean — preserving exact Lumix LUT colors with authentic dye-cloud grain texture!
- **S9 LUT Bake (`lut_bake.rs`):** Construct a `size^3` 1D strip image (`size*size` × `size`) covering `[0, 1]^3` in `input_space`, decode to `linear_rec2020`, run the recipe with spatial effects force-disabled (`grain.active = false`, `halation.active = false`, `diffusion.active = false`, `lens_blur = 0`, `unsharp = 0`, `preconditioning.softening_sigma = 0`), encode output to display sRGB `[0, 1]`, write via `write_lumix_cube`.
- **Overwrite guard:** `render_file_to_file` refuses `input == output` (canonicalized) or existing `output` when `overwrite == false`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p spektrafilm-studio --test engine_tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```powershell
git add crates/spektrafilm-studio
git commit -m "feat(studio): implement 3-mode render engine, color-preserving Mode-3 grain, and Lumix S9 LUT bake"
```

---

### Task 7: `spektrafilm-cli` — Headless JSON-CLI & Built-In Local MCP Server (`spektrafilm-cli mcp`)

**Files:**
- Modify: `crates/spektrafilm-cli/Cargo.toml` (depend on `spektrafilm-studio` and `spektrafilm-lut`)
- Modify: `crates/spektrafilm-cli/src/main.rs`
- Create: `crates/spektrafilm-cli/src/mcp.rs`
- Test: `crates/spektrafilm-cli/tests/cli_mcp_tests.rs`

**Interfaces:**
- Consumes: `spektrafilm_studio::{StudioEngine, StudioRecipe, UserStore, inspect_image, WorkingColorSpace, ExportBackend}`, `spektrafilm_lut::LutColorSpace`
- Produces:
  - CLI subcommands (all accepting `--json` and `--user-dir <dir>` and `--data-dir <dir>`):
    - `list-profiles`
    - `inspect <input>`
    - `render --input <in> --output <out> --recipe <json> [--color-space adobe-rgb|srgb] [--backend gpu|cpu-f64] [--max-dim <px>] [--overwrite]`
    - `batch --input-dir <dir> --output-dir <dir> --recipe <json> [--overwrite]`
    - `export-lumix-lut --recipe <json> --input-space vlog|std|adobe-rgb --output <path> [--size 33]`
    - `mcp [--allowed-dir <dir>]...` (stdio JSON-RPC 2.0 MCP server)
  - MCP tools exposed: `list_profiles`, `inspect_image`, `render_preview`, `render_full`, `batch_render`, `save_preset`, `export_lumix_lut`

- [ ] **Step 1: Write failing integration tests covering CLI JSON output, MCP JSON-RPC round-trip & Review Focus #5 (path traversal + overwrite guard)**

In `crates/spektrafilm-cli/tests/cli_mcp_tests.rs`:
- `test_cli_inspect_and_render_json`: Spawn `spektrafilm` binary on a synthetic PNG with a JSON recipe → assert exit 0, valid JSON stdout, output file exists with 100% original dimensions.
- `test_mcp_stdio_initialize_list_and_call`: Pipe newline-delimited JSON-RPC 2.0 requests (`initialize`, `tools/list`, `tools/call` for `list_profiles` and `render_preview`) into `spektrafilm mcp --allowed-dir <tmp>` → assert all 7 tools are listed and `render_preview` writes a preview image and returns JSON metadata.
- `test_mcp_rejects_path_traversal_and_input_overwrite`:
  - Call `inspect_image` with `<tmp>/../outside.png` under `--allowed-dir <tmp>` → assert JSON-RPC tool error (`isError: true`) mentioning allowed directory.
  - Call `render_full` with `output == input` and `overwrite: false` → assert error and original file bytes unchanged!

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p spektrafilm-cli --test cli_mcp_tests`
Expected: FAIL.

- [ ] **Step 3: Implement extended CLI subcommands in `main.rs` and stdio MCP server in `mcp.rs`**

Keep `mcp.rs` self-contained (~250 lines using `std::io::BufRead` + `serde_json`, protocol version `2024-11-05`, zero network sockets, strict `Path::canonicalize` containment check against `--allowed-dir` for both existing input paths and parent directories of new output paths). Keep existing upstream `process` subcommand working for backwards compatibility.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p spektrafilm-cli --test cli_mcp_tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```powershell
git add crates/spektrafilm-cli
git commit -m "feat(cli): add JSON-CLI automation commands and built-in stdio MCP server"
```

---

### Task 8: `spektrafilm-gui` — Focused Darkroom Windows Standalone App (`SpektrafilmStudio.exe`)

**Files:**
- Modify: `crates/spektrafilm-gui/Cargo.toml` (depend on `spektrafilm-studio`, `spektrafilm-lut`; binary name `SpektrafilmStudio`)
- Create: `crates/spektrafilm-gui/src/theme.rs`
- Create: `crates/spektrafilm-gui/src/canvas.rs`
- Create: `crates/spektrafilm-gui/src/panels.rs`
- Create: `crates/spektrafilm-gui/src/export_dialog.rs`
- Modify: `crates/spektrafilm-gui/src/main.rs`
- Test: `crates/spektrafilm-gui/tests/state_tests.rs`

**Interfaces:**
- Consumes: `spektrafilm_studio::{StudioEngine, StudioRecipe, UserStore, WorkflowMode, WorkingColorSpace, ExportFormat, ExportBackend, load_image, save_image}`, `spektrafilm_lut::LutColorSpace`
- Produces:
  - Standalone Windows GUI binary `SpektrafilmStudio.exe` with:
    - Top bar: `[Öffnen]`, `[Batch]`, `[Vorher/Nachher | Split]`, `[Adobe RGB / sRGB]` selector, `[Zoom: Fit / 100%]`, `[Export]`
    - Interactive GPU preview canvas (`canvas.rs`): drag-and-drop for images (`.rw2`/`.dng`/`.jpg`/`.png`/`.tif`) AND LUTs (`.cube`/`.vlt`), cursor-anchored wheel zoom, drag pan, draggable vertical Split-Wipe & Spacebar hold-to-compare
    - Compact right panel (`panels.rs`): 3-mode radio selector (*Spektrafilm*, *Spektrafilm + LUT*, *LUT + Analog-Optik*) + 4 focused sections (*Preset/Look*, *Film & Papier*, *Lumix LUT + S9 `.cube` Export*, *Analog-Textur & KI-Entschärfung*) + collapsed *Experten-Parameter* drawer (DIR couplers, glare, preflash, scanner, gamut compression)
    - Non-blocking background worker thread for live preview debouncing + full-resolution single/batch export with progress indicator & Cancel button (`export_dialog.rs`)
    - Status bar: filename, original dimensions, active color space (`Adobe RGB` / `sRGB`), GPU render time in ms, `"Export: 100% Original"` badge, and subtle GPL/Spektrafilm credit in About dialog

- [ ] **Step 1: Write failing state & controller unit tests in `crates/spektrafilm-gui/tests/state_tests.rs`**

Test headless UI state transitions (switching workflow mode updates active sections cleanly, toggling Adobe RGB ↔ sRGB updates `recipe.export.output_color_space`, drag-and-drop path classifier distinguishes image vs. `.cube`/`.vlt` vs. `.sfrecipe.json`/`.sfpreset.zip`, preset save/load round-trips through `UserStore`).

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p spektrafilm-gui`
Expected: FAIL.

- [ ] **Step 3: Implement `theme.rs`, `canvas.rs`, `panels.rs`, `export_dialog.rs`, and wire `main.rs`**

Keep each file focused and modular (<350 lines each). Ensure preview display texture converts from the active output space (`AdobeRgb` or `sRGB`) cleanly into the `egui` sRGB display texture so wide-gamut Adobe RGB previews accurately on standard monitors without appearing desaturated. Auto-locate `./data` and `./user` next to the executable (with dev fallback to workspace root).

- [ ] **Step 4: Compile GUI & run GUI unit tests**

Run: `cargo test -p spektrafilm-gui` and `cargo build --release -p spektrafilm-gui`
Expected: Clean compile & PASS.

- [ ] **Step 5: Commit**

```powershell
git add crates/spektrafilm-gui
git commit -m "feat(gui): build focused darkroom SpektrafilmStudio Windows standalone app"
```

---

### Task 9: Portable Windows Release Bundle & End-to-End Verification

**Files:**
- Create: `scripts/package_windows.ps1`
- Create: `docs/MCP_AGENT_SETUP.md` (short copy-paste config for Antigravity / Claude Desktop + CLI examples)

**Interfaces:**
- Consumes: Release binaries `SpektrafilmStudio.exe`, `spektrafilm-cli.exe`, `spektrafilm-f64.exe`, `data/` (profiles, Hanatos LUTs, filters, ICC profiles, licenses)
- Produces: Self-contained portable folder `dist/SpektrafilmStudio-win64/` runnable by double-clicking `SpektrafilmStudio.exe` with zero external runtime dependencies

- [ ] **Step 1: Write `scripts/package_windows.ps1` and `docs/MCP_AGENT_SETUP.md`**

Script builds:
1. `cargo build --release -p spektrafilm-gui`
2. `cargo build --release -p spektrafilm-cli`
3. `cargo build --release --features precision-f64 -p spektrafilm-cli --bin spektrafilm-f64`
Copies binaries, `data/`, `LICENSE`, `data/license/SPEKTRAFILM_LICENSE.txt`, `docs/MCP_AGENT_SETUP.md`, and creates empty `user/presets/` and `user/luts/` into `dist/SpektrafilmStudio-win64/`.

- [ ] **Step 2: Run full workspace test suite**

Run: `cargo test --workspace`
Expected: 100% PASS with zero test failures.

- [ ] **Step 3: Run packaging script & end-to-end smoke verification on the packaged folder**

Run `powershell -ExecutionPolicy Bypass -File scripts/package_windows.ps1`, then verify directly from `dist/SpektrafilmStudio-win64/`:
1. `.\spektrafilm-cli.exe list-profiles --json` lists all 28+ film & paper profiles.
2. Render a test image to Adobe RGB JPG and sRGB PNG via `.\spektrafilm-cli.exe render ... --json` and verify output dimensions match input 100% and Adobe RGB JPG contains embedded ICC.
3. Export a 33-point Lumix S9 `.cube` LUT via `.\spektrafilm-cli.exe export-lumix-lut ...` and verify `#LUMIXPHOTOSTYLE VLOG` header and `33^3 = 35937` data rows.
4. Pipe an MCP `initialize` + `tools/list` JSON-RPC message into `.\spektrafilm-cli.exe mcp` and verify clean JSON response.
5. Launch `.\SpektrafilmStudio.exe` briefly and verify clean startup without missing DLL/data errors.

- [ ] **Step 4: Commit**

```powershell
git add scripts/package_windows.ps1 docs/MCP_AGENT_SETUP.md
git commit -m "chore: add Windows portable packager and MCP agent setup guide"
```
