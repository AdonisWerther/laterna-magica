# Laterna Magica v0.5 — Design Specification

**Date:** 2026-12-26  
**Project:** `spektrafilm-studio` → branded as **Laterna Magica** (Windows `egui` + Android Jetpack Compose + shared Rust core)  
**Target Release:** `v0.5.0` (Windows Portable Bundle + Android `arm64-v8a` APK)

---

## 1. Intent & Why

With all core analog physics in place (90 spectral film/paper profiles, Halation + SDR highlight boost, authentic 8mm/16mm emulsion scatter & dye-cloud grain, Swirly/Vintage Bokeh, spectral CA, Light Leaks, Scratches/Dust, and neutral Original import), the user wants to:

1. **Fix a critical profile-loading bug** causing `Fujifilm Provia 400X`, `Fujifilm Sensia 100`, and ~50 newly imported profiles to render with inverted/swapped negative-like colors.
2. **Eliminate identical scratches & dust** across different photos by automatically randomizing defect seeds per loaded image while keeping preview and full-resolution export bit-identical.
3. **Add a physical Photo Paper Frame / Border engine** where the frame derives its base color and texture from the currently selected simulated photographic paper (with custom color override, border thickness, aspect ratio, fit/crop mode), including authentic **Polaroid (600 / SX-70)** and **Instax (Mini / Square / Wide)** instant-film formats and paper looks.
4. **Rebrand to _Laterna Magica_** with a refined, unified **Tactile Analog Hardware UI (Dark Neumorphism)** across Windows and Android — featuring tactile shadow/light-bevel controls, recessed sliders, generous typographic breathing room, sleek curve histograms, and a handcrafted **ASCII Laterna Magica lantern logo**.

---

## 2. Goals, Non-Goals & Anti-Goals

### Goals
- **Correct positive/color rendering across all 90 profiles** (`21` slide/positive films, `54` color/B&W negative films, `15` print papers & cine print stocks).
- **Per-image randomized defect seeds** (scratches, dust, hair, light leaks) with deterministic preview-to-export parity and optional seed-lock.
- **Physical Photo Paper Frame & Instant Film engine** integrated into both full-frame and tiled full-resolution exports without ever downscaling the underlying photograph.
- **Unified Laterna Magica visual identity** across Windows (`egui`) and Android (Jetpack Compose) using the Tactile Analog Hardware (Dark Neumorphism) design language + ASCII lantern logo.
- **Verified deliverables:** Passing `cargo test --workspace`, packaged Windows portable bundle (`dist/LaternaMagica-win64/LaternaMagica.exe`), and verified Android `arm64-v8a` APK (`dist/LaternaMagica-android-arm64.apk`).

### Non-Goals
- Changing internal Rust crate names (`spektrafilm-*`), Android JNI package (`de.spektrafilm.studio`), or breaking `RECIPE_SCHEMA_VERSION = 1` JSON compatibility.
- Full-screen ASCII-rendered UI (explicitly narrowed by user: ASCII art is exclusively for the **Laterna Magica** logo/emblem).
- Android batch processing (remains deferred to v2) or `lensfun` lens profiles (user handles lenses manually).
- AI depth estimation (Variant B ONNX) or GPU bokeh porting (separate future milestones).

### Anti-Goals (What Would Make This a Failure)
- Blue/tinted UI surround biasing Adobe RGB color grading decisions.
- Downscaling exported photos when applying a frame/border.
- Tile seams when combining Bokeh/CA/Scratches with Photo Paper Frames on 24–50 MP images.
- Breaking any of the 136 existing workspace tests or upstream Spektrafilm parity tests.
- Different scratch/dust patterns between live preview and exported full-resolution file.

---

## 3. Hard Constraints & Invariants

1. **100% Original Resolution:** `save_image` and tiled full-res export must never downscale photo content. Adding a paper border either expands the canvas around the original pixel dimensions (`Contain` / `Original`) or crops at 1:1 native pixel density (`Cover` for e.g. `1:1` Polaroid square) and adds the physical paper margin around it.
2. **Color Space & ICC:** Internal working space remains linear `ITU-R BT.2020`. Output encodes to `Adobe RGB (1998)` (default) or `sRGB` with embedded `AdobeCompat-v4.icc` / `sRGB-v4.icc`.
3. **Recipe Schema Backwards Compatibility:** Keep `RECIPE_SCHEMA_VERSION = 1`. Every new field (`auto_randomize_seed`, `paper_frame`) MUST use `#[serde(default)]` so existing v1 `.sfrecipe.json` presets deserialize cleanly.
4. **LUT Bake Isolation:** `lut_bake.rs` MUST set `paper_frame.active = false` alongside all other spatial/stochastic stages so 33³ Lumix `.cube` LUTs remain purely pointwise color transforms.
5. **License Preservation:** Keep `LICENSE`, `SPEKTRAFILM_LICENSE.txt`, `FOTUFILM_LICENSE.txt`, and `NEGS_PROFILES_CHANGELOG.txt` intact in both Windows and Android packages.
6. **Android ABI & OpenBLAS Guard:** Keep JNI package `de.spektrafilm.studio.NativeBridge`, JSON-enveloped FFI, and `not(any(target_os = "windows", target_os = "android"))` OpenBLAS guard intact.

---

## 4. Approaches Considered & Selection

| Approach | Summary | Trade-offs | Decision |
|---|---|---|---|
| **Approach 1 (Selected)** | **Tactile Analog Hardware UI (Dark Neumorphism)** with neutral matte charcoal surfaces, dual top-left specular bevel + soft bottom-right shadow, recessed sliders, generous minimal spacing, glowing thin-line histograms, and ASCII *Laterna Magica* logo — unified on Windows & Android. | Completely color-neutral surround (zero chromatic adaptation bias for Adobe RGB); matches analog darkroom hardware metaphor; 100% native via `egui::Painter` and Compose `Modifier.drawBehind`. | **Approved by user** |
| Approach 2 | Indigo/Blue Minimalist Glass UI | Visually futuristic, but saturated blue chrome induces simultaneous contrast bias (makes neutral photos look yellow/warm) and glass blur is inconsistent across `egui`/Compose. | Rejected |
| Approach 3 | Hybrid (Tactile Hardware default + toggleable Indigo theme) | Adds extra theme maintenance outside user's preference for a focused tactile look. | Rejected |

---

## 5. Detailed Technical Design

### 5.1 Root-Cause Bug Fix: `log_sensitivity` `null → NaN` (`spektrafilm-core`)

**Verified Root Cause:**  
In `crates/spektrafilm-core/src/profile.rs:97`, `ProfileData::log_sensitivity` is annotated with `deser_zero_matrix` (`null → 0.0`). However, 53 of the 90 bundled profiles (including `fujifilm_provia_400x`, `fujifilm_sensia_100`, `agfa_agfachrome_*`, `fujifilm_eterna_*`, `kodak_portra_400nc/vc`, `cinestill_800t/400d`, `ilford_hp5_plus`) store `null` outside their measured datasheet spectral sensitivity range. Every consumer (`pipeline.rs`, `printing.rs`, `enlarger.rs`, `color_reference.rs`, `mallett.rs`) executes `10.0_f64.powf(v)` with `if v.is_nan() { 0.0 } else { v }` (mirroring Python `np.nan_to_num(10 ** log_sensitivity)`). Turning `null` into `0.0` yielded $10^{0.0} = 1.0$ (100% sensitivity) across unmeasured channels, swapping/inverting colors on both positive slides and negative films.

**Required Changes:**
1. In `crates/spektrafilm-core/src/profile.rs`:
   - Change `ProfileData::log_sensitivity` deserializer from `deser_zero_matrix` to `deser_nullable_matrix` (`null → f64::NAN`).
   - Update `Profile::log_sensitivity_f32()` and `Profile::log_sensitivity_f64()` fallback from `unwrap_or(0.0)` to `unwrap_or(f64::NAN)` / `unwrap_or(f32::NAN)` so missing columns never synthesize `10^0 = 1.0`.
   - Update `resolve_for_render` B&W broadcast for `log_sensitivity` to use `unwrap_or(f64::NAN)` instead of `0.0`.
   - Update any `assert!` in `profile.rs` unit tests that checks `row[0] == row[1]` on `log_sensitivity` to handle `NaN` equality (`a.to_bits() == b.to_bits()` or `(a.is_nan() && b.is_nan()) || a == b`).
2. Audit all consumers of `log_sensitivity_f64()` (`pipeline.rs`, `printing.rs`, `enlarger.rs`, `color_reference.rs`, `mallett.rs`) to verify every single one converts `NaN` via `if v.is_nan() { 0.0 } else { v }` after `10.0_f64.powf(...)`.
3. **Regression Test (`v05_laterna_magica.rs`):** Render a synthetic 4-patch test image (dark gray `0.04`, bright gray `0.75`, saturated red `(0.8, 0.04, 0.04)`, saturated blue `(0.04, 0.04, 0.8)`) across **all 75 film profiles** (using `apply_stock_physical_defaults` + `grain.active = false`):
   - Assert every pixel is finite and non-NaN.
   - Assert `luma(bright_gray) > luma(dark_gray)` for **all 75 films** (proving zero unintended negative inversions!).
   - Assert for standard color films (excluding infrared/creative false-color stocks `kodak_aerochrome_1443`, `fotufilm_infrared_color`, `lomography_lomochrome_turquoise`, `lomography_lomochrome_metropolis`): on the red patch `R > B`, and on the blue patch `B > R` (proving zero channel-swap inversions on `fujifilm_provia_400x`, `fujifilm_sensia_100`, etc.!).

---

### 5.2 Per-Image Randomized Scratches, Dust & Light Leaks

**Recipe Additions (`crates/spektrafilm-studio/src/recipe.rs`):**
- Add `#[serde(default = "default_true")] pub auto_randomize_seed: bool` to both `ScratchDustParams` and `LightLeakParams`.
- Provide entropy-mixed seed generator `pub fn fresh_random_seed() -> u64` using `SystemTime::now()` nanos XOR a monotonic `AtomicU64` counter mixed through `splitmix64` (guaranteed non-zero and distinct even on rapid consecutive calls).
- Provide `StudioRecipe::randomize_defect_seeds(&mut self)` (updates `scratches.seed` if `scratches.auto_randomize_seed`, `light_leaks.seed` if `light_leaks.auto_randomize_seed`, and `scanner_fx.seed`).

**Preset, Import & Batch Lifecycle Rules:**
1. **`ScratchPreset::apply_to_recipe` & `LightLeakPreset::apply_to_recipe` (`catalog.rs`):** Preserve the user's current `auto_randomize_seed` setting; when `auto_randomize_seed` is `true`, roll a fresh seed via `fresh_random_seed()` rather than stamping the static constant seed (`9183`, `31415`, etc.).
2. **Saved `.sfrecipe.json` Presets & `StarterLook`s (Windows `state.rs` / `tabs/setup.rs`, Android `StudioViewModel.kt`):** When applying a saved preset or starter look whose `auto_randomize_seed` is `true`, roll fresh seeds so applying the same preset to Photo A and Photo B always produces unique scratches/dust/leaks. When `auto_randomize_seed` is `false` (Seed-Lock), keep the exact seed stored in the recipe.
3. **Image Import:**
   - Windows (`StudioAppState::reset_to_original_for_import` & `WorkerMsg::ImageLoaded` in `main.rs`): calls `self.recipe.randomize_defect_seeds()` on every newly loaded image.
   - Android (`StudioViewModel.loadPhoto`): rolls fresh seeds via `NativeBridge.freshRandomSeed()` (or Kotlin `Random.nextLong()`) on every newly loaded photo.
4. **Windows GUI Batch Export (`main.rs`) & CLI/MCP `batch` (`crates/spektrafilm-cli/src/mcp.rs`):** When `auto_randomize_seed == true`, derive a unique, deterministic per-file seed `splitmix64(base_seed ^ fnv1a_64(file_name))` per input file. Every image in a batch gets distinct scratches/dust while keeping repeated CLI/MCP batch runs reproducible; when `auto_randomize_seed == false`, keep `base_seed` untouched.
5. **UI Controls (`DefectsTab` on Windows & Android):**
   - Toggle `Zufällig je Bild (Auto-Seed)` (`auto_randomize_seed`) alongside the `Neu würfeln` tactile button.
   - Because the concrete `seed: u64` is stored in `StudioRecipe`, preview, full-res tiled export, Undo/Redo, and locked presets remain 100% deterministic for that image.

---

### 5.3 Simulated Photo Paper Frame / Border + Polaroid & Instax

**New Module:** `crates/spektrafilm-studio/src/paper_frame.rs`

#### Data Model (`crates/spektrafilm-studio/src/recipe.rs`)
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FrameAspectRatio {
    #[default]
    Original,
    Ratio1x1,
    Ratio4x5,
    Ratio5x4,
    Ratio3x2,
    Ratio2x3,
    Ratio4x3,
    Ratio16x9,
    Polaroid600,   // 3.5 x 4.2 in (square 79x79mm window, thick bottom chin)
    InstaxMini,    // 54 x 86 mm (46x62mm portrait window)
    InstaxSquare,  // 72 x 86 mm (62x62mm square window)
    InstaxWide,    // 108 x 86 mm (99x62mm landscape window)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FrameFitMode {
    #[default]
    Contain, // Full photo uncropped inside window (default for gallery prints)
    Cover,   // Center-crop photo to fill target window aspect (default for Polaroid/Instax)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FrameColorMode {
    #[default]
    SelectedPaper, // Physical base_density white of active photo paper profile
    CustomColor,   // User-chosen RGB border color
    PaperTinted,   // 60% physical paper base + 40% user tint
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PaperSurfaceFinish {
    #[default]
    BarytaFiber,   // Subtle organic fine cotton/baryta paper tooth
    RcPearl,       // Fine resin-coated pearl micro-stipple
    InstantGloss,  // Smooth Polaroid/Instax polymer-gloss sheen + subtle corner vignette
    MatteCotton,   // Coarser museum rag paper fiber texture
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperFrameParams {
    pub active: bool,
    pub preset_id: String,
    pub aspect_ratio: FrameAspectRatio,
    pub fit_mode: FrameFitMode,
    pub border_thickness: f32,      // 0.0..=0.35 (uniform side/top margin fraction of photo short edge)
    pub bottom_chin_extra: f32,     // 0.0..=0.35 (extra bottom margin fraction, pre-populated on Polaroid/Instax)
    pub color_mode: FrameColorMode,
    pub custom_color_srgb: [u8; 3], // default [246, 243, 236]
    pub paper_texture: f32,         // 0.0..=1.0 (surface grain/fiber relief)
    pub inner_bevel: f32,           // 0.0..=1.0 (recessed window shadow + subtle edge lip)
    pub surface_finish: PaperSurfaceFinish,
    pub seed: u64,
}
```

#### Physical Paper Base Color Derivation
- When `color_mode` is `SelectedPaper` or `PaperTinted`, resolve the active print profile (`recipe.print_profile` or `film.info.target_print` or default `kodak_portra_endura` / `ilford_mgrc_deluxe_grade2` for B&W) via `StudioEngine::load_profile_with_overlay`.
- Compute the unexposed paper's true linear `ITU-R BT.2020` reflectance directly from `paper.data.base_density` (`T(λ) = 10^(-base_density(λ))`) integrated against `viewing_illuminant` and CIE 1931 CMFs (`CMF_X_F64`, `CMF_Y_F64`, `CMF_Z_F64`), chromatically adapted to D65 and transformed via `XYZ_TO_REC2020_F64` (using the exact same spectral math as `scanning.rs`, normalized cleanly to paper white reflectance ~`0.90–0.96` so it never clips or looks muddy grey).
- Distinct papers visibly yield their authentic physical paper tint: e.g., `ilford_mgrc_deluxe_grade2` (subtle warm archival cream), `kodak_portra_endura` (clean neutral-warm lab paper), `fujifilm_crystal_archive_typeii` (crisp optical-brightener cool white).
- For `CustomColor`, decode `custom_color_srgb` via `srgb_decode_f64` → `SRGB_TO_XYZ_F64` → `XYZ_TO_REC2020_F64`.

#### Geometry, 100% Resolution, Opaque RGB Export & RAM Safety
- **Opaque 3-Channel RGB Export:** Exported files stay pure 3-channel RGB (no alpha channel changes to `ImageBuf`/`io.rs`/`FFI`) with **clean square outer print corners** (never baking unwanted black/white corner triangles into JPEG/PNG prints). The delicate inner emulsion-well corner softening (`0.4%`) and recessed shadow/highlight bevel render directly onto the opaque paper surface, while the UI canvas renders a subtle tactile drop shadow around the finished print card.
- **Unified Slider Semantics Across All Presets:** `border_thickness` (`0.0..=0.35`) and `bottom_chin_extra` (`0.0..=0.35`) always mean side/top margin and additional bottom-chin margin as a fraction of the photo's short edge. Selecting an Instant preset pre-populates authentic physical values while keeping both sliders freely adjustable:
  - `Polaroid600` (`88.9 × 106.7 mm`, inner `79 × 79 mm` `1:1`): `border_thickness = 0.063`, `bottom_chin_extra = 0.190`.
  - `InstaxMini` (`54 × 86 mm`, inner `46 × 62 mm` `0.742:1`): `border_thickness = 0.087`, `bottom_chin_extra = 0.260`.
  - `InstaxSquare` (`72 × 86 mm`, inner `62 × 62 mm` `1:1`): `border_thickness = 0.081`, `bottom_chin_extra = 0.210`.
  - `InstaxWide` (`108 × 86 mm`, inner `99 × 62 mm` `1.597:1`): `border_thickness = 0.072`, `bottom_chin_extra = 0.210`.
- **`Cover` vs `Contain` Semantics (Standard & Instant):**
  - `Cover` (default for Polaroid/Instax): center-crops the photo at **100% native pixels** (zero downscaling!) to match the target inner window aspect ratio, then surrounds it with the `(left, right, top, bottom)` paper margins.
  - `Contain` (default for Classic/Gallery prints): keeps **100% of original photo pixels** uncropped inside a photo-fitted recessed well and expands the outer paper margins symmetrically (plus `bottom_chin_extra`) to satisfy the selected outer aspect ratio (no nested double-letterbox frames).
- **Peak-RAM Safety Guard (24–50 MP Android Exports):** In `Contain` mode, if an extreme aspect mismatch (e.g., `21:9` panorama framed as `4:5` portrait at 50 MP) would expand the outer canvas beyond `2.25×` the source pixel count (or `> 85 MP`), clamp only the extra empty aspect-padding margin to stay within memory budget while preserving **100% native photo pixels** (never downscaling the photo and never risking Android OOM).
- **Procedural Paper Texture & Inner Bevel:**
  - Seamless deterministic 2D multi-frequency fiber/stipple noise (resolution-scaled to `outer_long` so preview and 40 MP export match visually!) + subtle directional sheen for `InstantGloss` + realistic 2-layer recessed inner border bevel (top/left soft shadow cast by the paper frame onto the emulsion edge, bottom/right delicate highlight lip).
- **Pipeline Integration:**
  - Applied **once** at the very end of `StudioEngine::render_image_internal` (only when `coord.is_none()`, i.e. full-frame render, NOT per tile!) AND **once** on the stitched full-resolution buffer at the end of `render_image_tiled_with_depth`!
  - Explicitly bypassed (`paper_frame.active = false`) in `lut_bake.rs`.
  - Compare Split Mode: When `paper_frame.active` is true and output aspect differs from raw original, `canvas.rs` and `ZoomablePreviewCanvas` display the framed processed output cleanly (showing the unframed original inside the compare toggle without warping aspect ratios).

#### Curated Frame Presets & Instant Film Starter Looks (`catalog.rs`)
- **Frame Presets (`frame_presets()`):**
  1. `off` — Aus
  2. `classic_paper` — Klassisch Fotopapier (Original-Format, `SelectedPaper`, 5.5% Rand, `BarytaFiber`)
  3. `gallery_baryta` — Galerie Baryt 4:5 (breiter Ausstellungsrand + leichter unterer Signature-Rand, `BarytaFiber`)
  4. `polaroid_600` — Polaroid 600 / SX-70 (`Polaroid600`, `Cover`, `PaperTinted` warm cream `[248, 245, 238]`, `InstantGloss`, markanter Innen-Bevel)
  5. `instax_mini` — Instax Mini (`InstaxMini`, `Cover`, `CustomColor` `[250, 250, 248]`, `InstantGloss`)
  6. `instax_square` — Instax Square (`InstaxSquare`, `Cover`, `CustomColor` `[250, 250, 248]`, `InstantGloss`)
  7. `instax_wide` — Instax Wide (`InstaxWide`, `Cover`, `CustomColor` `[250, 250, 248]`, `InstantGloss`)
  8. `museum_black` — Museum Schwarz (`Original`, `CustomColor` `[20, 20, 22]`, `MatteCotton`)
- **New Instant Film Starter Looks (added to `starter_looks()`):**
  1. `polaroid_600_classic` — **Polaroid 600 Sofortbild**: soft instant-film tonal curve (slightly lifted cyan-green shadows via `print_render.density_curves_morph` + `preflash_exposure` + gentle `lens_blur_um = 4.5` + `black_pro_mist` + `Polaroid600` paper frame).
  2. `polaroid_sx70_warm` — **Polaroid SX-70 Warm**: warm creamy highlights, golden-amber print shift, tactile vintage softness + `Polaroid600` frame.
  3. `instax_mini_gloss` — **Instax Mini Glossy**: punchy crisp Fujifilm colors (`fujifilm_superia_200` / `fujifilm_c200` on `fujifilm_crystal_archive_typeii`), bright whites + `InstaxMini` frame.
  4. `instax_square_pastel` — **Instax Square Pastel**: airy lifted pastel aesthetic + `InstaxSquare` frame.
  5. `instax_wide_travel` — **Instax Wide**: landscape instant print + `InstaxWide` frame.

---

### 5.4 Rebrand to **Laterna Magica** + Tactile Analog Hardware UI + ASCII Logo

#### Branding & Packaging
- **Display Name:** `Laterna Magica` (tagline: *Analoges Filmlabor · Powered by Spektrafilm*).
- **Windows:**
  - Window title: `Laterna Magica` (with active file name: `Laterna Magica — photo.rw2`).
  - Portable bundle output (`scripts/package_windows.ps1`): `dist/LaternaMagica-win64/LaternaMagica.exe` (keeping `spektrafilm-cli.exe` & `spektrafilm-f64.exe` inside the bundle for MCP/CLI automation).
- **Android:**
  - `res/values/strings.xml`: `<string name="app_name">Laterna Magica</string>`.
  - `scripts/build_android.ps1`: copies `data/presets` too (and all 90 profiles), outputs `dist/LaternaMagica-android-arm64.apk`.
  - Keep `applicationId = "de.spektrafilm.studio"` so JNI exports and Android upgrades remain 100% compatible.

#### ASCII Laterna Magica Logo
Handcrafted crisp monospace lantern-projector emblem (with warm lantern-amber glow on the lens/beam lines and subtle charcoal/silver body):
- **Hero Logo (Empty Canvas & About Dialog — Windows & Android):**
```text
        .---.
       |=====|
     .-'-----'-.      .  ·  .
    |  LATERNA  |====(o)──────▶ [ ░▒▓ ]
    |  MAGICA   |====( )──────▶ [ ▓▒░ ]
     '-._____.-'      '  ·  '
       /|   |\
```
- **Compact Header Emblem (Top Bar — Windows & Android):**
  `[=|=(o)▶]` + **`LATERNA MAGICA`** (clean geometric wordmark with generous letter-spacing, matching the calm header typography in Screenshot 1 & 2).

#### Unified Tactile Analog Hardware Design System (Ansatz 1)
Shared exact design tokens across Windows (`crates/spektrafilm-gui/src/theme.rs`) and Android (`DarkroomTheme.kt`):

| Token | Hex | Purpose |
|---|---|---|
| `bg_canvas` | `#141517` | Matte obsidian photo viewing canvas (neutral for Adobe RGB) |
| `bg_surface` (topbar / panel) | `#1E2023` | Machined matte dark charcoal chassis |
| `bg_card` | `#24272B` | Elevated tactile control card |
| `bg_elevated` (button face) | `#2B2E33` | Tactile hardware key top surface |
| `bg_recessed` (slider groove) | `#15171A` | Inset slider channel & histogram well |
| `bevel_light` | `rgba(255,255,255,0.08)` | Top-left light point / rim highlight |
| `shadow_dark` | `rgba(0,0,0,0.58)` | Bottom-right soft cast shadow |
| `border_subtle` | `#34383F` | Fine hardware hairline |
| `accent` (Default: Lantern Amber) | `#E6A94A` | Warm projector-lamp glow on active controls & primary CTA |
| `accent_secondary` | `#6EB2D4` | Slide/Dia & technical status indicator |
| `text_primary` | `#ECEAE4` | Crisp soft ivory primary text |
| `text_muted` | `#8F949C` | Calm technical metadata & units |

Optional accent/chassis presets kept in Setup:
1. **Laterna Tactile (Standard)** — Matte Charcoal + Warm Lantern Amber `#E6A94A`
2. **Tactile Studio Mint** *(homage to Screenshot 1)* — Matte Charcoal + Muted Studio Green `#5BB875`
3. **Leica Graphit** — Cool Graphite + Copper Red `#DE5C4A`

#### Tactile Custom Widgets (Windows `components.rs` & Android `StudioComponents.kt`)
1. **Tactile Card (`section_card` / `StudioCard`):** Soft bottom-right drop shadow + subtle 1px top-left inner light bevel, `12px` radius, generous inner padding (`14px`), engraved groove separator (`1px` dark + `1px` faint highlight) beneath the header. **User-approved addition:** Tactile card/button shadows AND canvas print-card drop shadow are toggleable via a dedicated one-click button/toggle (`tactile_shadows: bool`, default `true`, persisted in `ui_theme.json` on Windows and DataStore/SharedPreferences on Android).
2. **Tactile Hardware Key (`pill_button` / `PillChip` & `tactile_icon_button`):**
   - Inactive: raised matte charcoal cap with soft bottom-right shadow (`dx=2, dy=3`) and delicate top-left specular rim highlight (`rgba(255,255,255,0.09)`).
   - Active/Pressed: recessed inset feel with soft glowing accent rim + subtle accent dot/tint.
3. **Primary Glowing CTA (`accent_button` / `TactileAccentButton`):** Rounded pill/circle with warm radial gradient top-left sheen and soft ambient accent glow underneath (inspired by the hero green button in Screenshot 1).
4. **Recessed Analog Slider (`studio_slider_f32/f64` / `StudioSlider`):**
   - Custom-painted recessed dark channel (`5px` tall) with top inner shadow & bottom light lip.
   - Glowing accent active progress bar.
   - Tactile machined circular thumb (`14px` Windows / `18dp` Android) with top-left specular light point and soft drop shadow!
5. **Sleek Live RGB Histogram (`histogram.rs`):** Smooth thin glowing RGB curves with subtle translucent under-fill inside a recessed obsidian instrument well (borrowing the clean curve aesthetic from Screenshot 2).
6. **Navigation Structure (9 clean tabs on both Windows & Android):**
   `Film` · `Optik` · `Korn` · `Dunkelkammer` · `Rahmen` · `Scanner` · `Defekte` · `LUT` · `Setup`
7. **Android Parity Cleanup (included in this pass):**
   - Add `[APPROX]` profile visibility toggle in `FilmTab.kt`.
   - Ignore focus-pick taps outside the rendered image rect (letterbox margins) in `StudioComponents.kt`.
   - Switch `depthMapPicker` in `MainActivity.kt` from `PickVisualMedia` to `OpenDocument` so 16-bit PNG/TIFF depth maps work cleanly.
   - Add collapsible `Optisches Zentrum` (`center_x`, `center_y`) in `OpticsTab.kt`.
   - Add `FrameTab.kt` (`Rahmen`) matching Windows `tabs/frame.rs`.

---

## 6. Left to the Builder

- Exact multi-layer shadow offsets/alphas for `egui::Painter` vs Android Compose `drawBehind` to achieve visually matched tactile depth at 96 DPI (Windows) and ~420 DPI (Samsung S24).
- Exact procedural FBM frequencies and amplitudes for `BarytaFiber`, `RcPearl`, `InstantGloss`, and `MatteCotton` paper surface textures (validated visually and via unit tests for determinism & zero NaNs).
- Refactoring existing Windows `tabs/setup.rs` and Android `SetupTab.kt` theme pickers to expose the 3 unified *Laterna Magica* tactile palettes and live-reloadable `user/ui_theme.json`.
