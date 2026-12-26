# Laterna Magica v1.0.0 — Multilingual (DE/EN/FR/ES/IT), App Icons & GitHub Release Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Localize Laterna Magica (Windows & Android) into 5 languages (DE/EN/FR/ES/IT) with OS-language auto-detection, add stylized Laterna Magica app icons on both platforms, and build, sign, verify, and publish the `v1.0.0` release on `https://github.com/AdonisWerther/laterna-magica`.

**Architecture:** Five shared UTF-8 JSON catalogs under `data/i18n/{de,en,fr,es,it}.json` serve as the single source of truth, embedded at compile time into `crates/spektrafilm-studio/src/i18n.rs` for Windows (`egui 0.31`) and bundled into Android `assets/spektrafilm_data/i18n/` for Jetpack Compose (`StudioI18n.kt`). App icons derive from one stylized 1024×1024 master asset converted into a multi-res Windows `.ico` (embedded via `build.rs` + `windres`) and Android Adaptive + legacy mipmaps. Release `v1.0.0` is built, release-signed locally with an out-of-repo keystore, checksummed, and published to `AdonisWerther/laterna-magica` alongside non-clobbering CI workflows.

**Tech Stack:** Rust 2024 (`eframe`/`egui 0.31`, `serde_json`, `LazyLock`, Win32 `kernel32`), Kotlin + Jetpack Compose (Android SDK 35, Gradle 8.11.1, NDK 27.3), Python Pillow 5.2 (icon generation), `windres` (WinLibs MinGW-w64), `keytool`/`apksigner`, Git, Better Browser MCP (`Brave`).

**Spec:** `docs/superpowers/specs/2026-12-26-v1-i18n-and-github-release-design.md`

## Global Constraints

- Languages: `de`, `en`, `fr`, `es`, `it` + `auto` (OS default, fallback `en`); native autonyms (`Deutsch`, `English`, `Français`, `Español`, `Italiano`) on language selector controls.
- Keep internal crate names (`spektrafilm-*`), Android `applicationId = "de.spektrafilm.studio"`, `RECIPE_SCHEMA_VERSION = 1` with `#[serde(default)]`, and all 4 GPL-3.0 / CC BY-SA 4.0 license files unmodified.
- Keep default UI: Variante A smoked glass (`glass_ui = true`, `glass_opacity = 0.78`) without shadows (`tactile_shadows = false`, `canvas_card_shadow = false`); no toolbar clutter.
- Keep `egui 0.31` overflow discipline: `pill_button_enabled` (no `add_enabled_ui` inside `horizontal_wrapped`), label-above `ComboBox::from_id_salt(...).truncate().width(...)`, `0 px` overflow in all 5 languages at `1280×760`, `780×560`, `680×480`.
- Keep 100% original-resolution export, Adobe RGB (1998) default + sRGB ICC, and `Pictures/LaternaMagica` Android export folder.
- Version synchronized to `1.0.0` (`Cargo.toml` `1.0.0`, Android `versionName = "1.0.0"`, `versionCode = 100`).
- Never commit `.jks`/`.keystore`, keystore passwords, or access tokens to git. Local keystore lives strictly at `C:\Users\LarsJ\.android\laterna-magica-release.jks`.
- `.github/workflows/release.yml` targets Windows + Android only (remove stale `macos` job) and must not auto-overwrite locally signed `v1.0.0` release assets on tag push.

## Review Focus

1. **Long FR/ES/IT strings breaking narrow Windows UI or clipping ComboBoxes/headers:** French/Spanish/Italian translations are 15–30% longer than German/English; a user resizing the window to `680×480` in `fr`/`es`/`it` must still see `0 px` horizontal overflow and readable controls (pinned in Task 2 `layout_scaling.rs`).
2. **Legacy `user/ui_theme.json` and `SharedPreferences` upgrade compatibility:** Existing Windows/Android users without a saved `language` field must cleanly default to `AppLanguage::Auto` without deserialization errors or resetting their theme/glass settings (pinned in Task 1 & Task 2 tests).
3. **Unrecognized or malformed OS locale tags:** OS locales like `ja-JP`, `zh_CN.UTF-8`, `pt-BR`, `C.UTF-8`, or empty string must deterministically fall back to `ResolvedLanguage::En` rather than panicking or showing raw translation keys (pinned in Task 1 tests).
4. **Placeholder mismatch or missing key across 5 catalogs:** Any `{name}`/`{count}` placeholder typo or missing key in FR/ES/IT would show broken `{...}` literals or raw dot-keys at runtime (pinned in Task 1 exhaustive catalog-parity & placeholder tests).
5. **Android Release APK signature & asset completeness:** A missing `i18n/*.json` asset, missing `ic_launcher` mipmap, or broken signing config would cause instant crash or failed sideload on Samsung Galaxy S24 (pinned in Task 4 & Task 5 verification via `apksigner verify` + ZIP inspection).

---

### Task 1: Shared 5-Language i18n Core & Translation Catalogs

**Files:**
- Create: `data/i18n/de.json`, `data/i18n/en.json`, `data/i18n/fr.json`, `data/i18n/es.json`, `data/i18n/it.json`
- Create: `crates/spektrafilm-studio/src/i18n.rs`
- Modify: `crates/spektrafilm-studio/src/lib.rs` (export `i18n` module and core types/functions)
- Modify: `crates/spektrafilm-studio/src/catalog.rs` (add stable `badge_key(&self) -> &'static str` and `category_key(&self) -> &'static str` helpers without changing existing `badge()`/`category()` signatures)

**Interfaces:**
- Consumes: `crates/spektrafilm-studio/src/catalog.rs` (`film_format_presets()`, `scanner_presets()`, `halation_presets()`, `vintage_bokeh_presets()`, `chromatic_aberration_presets()`, `light_leak_presets()`, `scratch_dust_presets()`, `paper_frame_presets()`, `starter_looks()`)
- Produces:
  - `spektrafilm_studio::i18n::{AppLanguage, ResolvedLanguage, detect_os_language, tr, tr_fmt, tr_catalog}`
  - `AppLanguage::{Auto, De, En, Fr, Es, It}` (`Default = Auto`, serde `lowercase`, `resolve(self) -> ResolvedLanguage`, `code(self) -> &'static str`, `autonym(self) -> &'static str`)
  - `ResolvedLanguage::{De, En, Fr, Es, It}` (`ALL`, `code(self) -> &'static str`, `upper_code(self) -> &'static str`, `from_locale_tag(tag: &str) -> ResolvedLanguage`)
  - `ProfileSummary::{badge_key(&self) -> &'static str, category_key(&self) -> &'static str}`
  - 5 complete, key-aligned JSON files under `data/i18n/{de,en,fr,es,it}.json`

- [ ] **Step 1: Write failing unit tests in `crates/spektrafilm-studio/src/i18n.rs` and wire `pub mod i18n;` in `lib.rs`**
  - Tests to assert:
    - `test_locale_tag_resolution`: `"de-DE"` → `De`, `"de_AT.UTF-8"` → `De`, `"en-GB"` → `En`, `"fr-CA"` → `Fr`, `"es-419"` → `Es`, `"it_CH"` → `It`, `"ja-JP"` → `En`, `"C.UTF-8"` → `En`, `""` → `En`.
    - `test_app_language_serde_default_and_roundtrip`: missing JSON field deserializes to `AppLanguage::Auto`; all 6 variants roundtrip as lowercase strings.
    - `test_all_five_catalogs_have_identical_keys_and_placeholders`: parses all 5 JSON files, asserts identical key sets across `de`/`en`/`fr`/`es`/`it`, zero empty values, and identical `{placeholder}` token sets for every key in every language.
    - `test_catalog_entries_fully_covered_by_i18n`: iterates every item in `film_format_presets()`, `scanner_presets()`, `halation_presets()`, `vintage_bokeh_presets()`, `chromatic_aberration_presets()`, `light_leak_presets()`, `scratch_dust_presets()`, `paper_frame_presets()`, `starter_looks()`, plus all 7 badge keys and 5 category keys, asserting non-empty translations exist in all 5 languages.
    - `test_tr_fmt_substitutes_named_placeholders` and fallback to key on unknown key.

- [ ] **Step 2: Run test to verify RED**
  - Run: `cargo test -p spektrafilm-studio i18n`
  - Expected: FAIL (missing `data/i18n/*.json` / unimplemented `i18n` functions).

- [ ] **Step 3: Author complete, idiomatic analog-photography translations in `data/i18n/{de,en,fr,es,it}.json` and implement `crates/spektrafilm-studio/src/i18n.rs`**
  - Inventory all UI strings from Windows (`crates/spektrafilm-gui/src/`) and Android (`android/app/src/main/java/de/spektrafilm/studio/`) plus all `catalog.rs` presets/formats/starter-looks so every single visible label, tooltip, error, and status message has a clean key.
  - Implement `detect_os_language()` using Win32 `GetUserDefaultLocaleName` via `extern "system"` (`kernel32`) on Windows + `LC_ALL`/`LC_MESSAGES`/`LANG` env fallback.
  - Embed all 5 JSON catalogs via `include_str!` and parse once into `LazyLock<HashMap<String, String>>`.
  - Add `badge_key()` and `category_key()` on `ProfileSummary` in `catalog.rs`.

- [ ] **Step 4: Run tests to verify GREEN**
  - Run: `cargo test -p spektrafilm-studio`
  - Expected: PASS (all `i18n` and existing `spektrafilm-studio` tests green, 0 failures).

- [ ] **Step 5: Commit**
  - `git add data/i18n crates/spektrafilm-studio/src/i18n.rs crates/spektrafilm-studio/src/lib.rs crates/spektrafilm-studio/src/catalog.rs`
  - `git commit -m "feat(i18n): add 5-language catalogs (DE/EN/FR/ES/IT) and OS-locale core"`

---

### Task 2: Windows GUI Multilingual Integration & 5-Language Layout Scaling Guard

**Files:**
- Modify: `crates/spektrafilm-gui/src/theme.rs` (add `#[serde(default)] pub language: AppLanguage` to `StudioThemeConfig`)
- Modify: `crates/spektrafilm-gui/src/state.rs` (add `lang()`, `tr()`, `tr_fmt()`, localized `InspectorTab::label_for(lang)`)
- Modify: `crates/spektrafilm-gui/src/main.rs`, `canvas.rs`, `components.rs`, `export_dialog.rs`, `tabs/{mod,film,optics,grain,darkroom,frame,scanner,defects,lut,setup}.rs`
- Modify: `crates/spektrafilm-gui/tests/layout_scaling.rs`, `crates/spektrafilm-gui/tests/v03_gui_state.rs`

**Interfaces:**
- Consumes: `spektrafilm_studio::i18n::{AppLanguage, ResolvedLanguage, tr, tr_fmt, tr_catalog}`, `ProfileSummary::{badge_key, category_key}`
- Produces:
  - `StudioThemeConfig::language: AppLanguage` (persisted in `user/ui_theme.json`)
  - `StudioAppState::{lang(&self) -> ResolvedLanguage, tr<'a>(&self, key: &'a str) -> &'a str, tr_fmt(&self, key: &str, args: &[(&str, &str)]) -> String}`
  - Live Language selector card in `tabs/setup.rs` with auto-save to `user/ui_theme.json`

- [ ] **Step 1: Write failing tests in `tests/v03_gui_state.rs` and `tests/layout_scaling.rs`**
  - In `v03_gui_state.rs`: test `test_language_defaults_to_auto_and_persists_legacy_theme_json` — loading a legacy `ui_theme.json` without `"language"` yields `AppLanguage::Auto`; switching to `AppLanguage::Fr`, saving, and reloading preserves `AppLanguage::Fr` and returns French strings via `state.tr("tab.darkroom")`.
  - In `layout_scaling.rs`: expand layout regression matrix to iterate all 5 `ResolvedLanguage::ALL` (`De`, `En`, `Fr`, `Es`, `It`) across all 9 tabs at `1280×760`, `780×560`, `680×480` in both Classic and Glass modes, asserting `0 px` horizontal overflow (`max_right <= vp_w + 0.5`).

- [ ] **Step 2: Run tests to verify RED**
  - Run: `cargo test -p spektrafilm-gui --test v03_gui_state --test layout_scaling`
  - Expected: FAIL (`language` field / `state.tr` missing).

- [ ] **Step 3: Wire `AppLanguage` into `theme.rs`, `state.rs`, `tabs/setup.rs`, and migrate all Windows GUI modules to `tr`/`tr_fmt`**
  - Add Language selector section (`Auto (System: XX)` + `Deutsch`, `English`, `Français`, `Español`, `Italiano`) in `tabs/setup.rs` that immediately persists `user/ui_theme.json` on click.
  - Migrate all strings in `main.rs`, `canvas.rs`, `components.rs`, `export_dialog.rs`, `state.rs`, and all 9 `tabs/*.rs` files, plus catalog labels/subtitles via `tr_catalog`.
  - Tune any overly long FR/ES/IT short button/tab strings in `data/i18n/*.json` if `layout_scaling.rs` detects overflow at `680×480`.

- [ ] **Step 4: Run tests to verify GREEN**
  - Run: `cargo test -p spektrafilm-gui`
  - Expected: PASS (`v03_gui_state`, 5-language `layout_scaling`, and `f64_subprocess` all green).

- [ ] **Step 5: Commit**
  - `git add crates/spektrafilm-gui data/i18n`
  - `git commit -m "feat(gui): localize Windows Laterna Magica UI into DE/EN/FR/ES/IT"`

---

### Task 3: Android Compose Multilingual Integration & `Pictures/LaternaMagica` Branding

**Files:**
- Create: `android/app/src/main/java/de/spektrafilm/studio/ui/i18n/StudioI18n.kt`
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/theme/DarkroomTheme.kt` (provide `LocalAppLang`)
- Modify: `android/app/src/main/java/de/spektrafilm/studio/ui/StudioViewModel.kt` (persist `app_language` in `SharedPreferences("laterna_magica_ui")`, initialize `StudioI18n`, localize status messages)
- Modify: `android/app/src/main/java/de/spektrafilm/studio/data/MediaExporter.kt` (`Pictures/LaternaMagica`, localized error messages)
- Modify: `android/app/src/main/java/de/spektrafilm/studio/MainActivity.kt`, `ui/components/StudioComponents.kt`, and all 9 `ui/tabs/*Tab.kt` files (add Language selector card in `SetupTab.kt`)
- Modify: `scripts/build_android.ps1` (include `"i18n"` in asset sync list)

**Interfaces:**
- Consumes: `data/i18n/{de,en,fr,es,it}.json` synced into `assets/spektrafilm_data/i18n/`
- Produces:
  - `de.spektrafilm.studio.ui.i18n.{AppLanguage, StudioI18n, LocalAppLang, tr, trFmt, trCatalog}`
  - `StudioUiState.{languagePref: AppLanguage, resolvedLanguage: String}` + `StudioViewModel.selectLanguage(AppLanguage)`

- [ ] **Step 1: Add unit test / compile verification target for `StudioI18n` locale resolution & placeholder formatting**
  - Create `android/app/src/test/java/de/spektrafilm/studio/StudioI18nTest.kt` testing `normalizeLocaleTag` (`de-DE`, `fr_CA`, `es-419`, `it-IT`, `ja-JP`→`en`, `""`→`en`), `formatTemplate`, and fallback lookup.
  - Run Gradle `testDebugUnitTest` to verify RED before creating `StudioI18n.kt`.

- [ ] **Step 2: Implement `StudioI18n.kt` and run Gradle unit test to verify GREEN**
  - Load all 5 `spektrafilm_data/i18n/{de,en,fr,es,it}.json` files from `AssetManager` into immutable maps.
  - Detect OS language via `LocaleList.getDefault().get(0)?.language` (fallback `Locale.getDefault().language`, fallback `"en"`).
  - Run `gradle testDebugUnitTest` → Expected: PASS.

- [ ] **Step 3: Wire `LocalAppLang` & `StudioViewModel`, add Language selector in `SetupTab.kt`, localize all Android UI & data files, and update `MediaExporter.kt` to `Pictures/LaternaMagica`**
  - Update `scripts/build_android.ps1` asset sync list to include `"i18n"`.
  - Migrate all strings in `MainActivity.kt`, `StudioComponents.kt`, `StudioViewModel.kt`, `MediaExporter.kt`, and all 9 `ui/tabs/*Tab.kt` files (plus catalog preset/format/starter-look lookups by `id`).

- [ ] **Step 4: Compile Android Kotlin & verify zero errors**
  - Run Gradle `compileDebugKotlin testDebugUnitTest` (with JDK 17 + Gradle 8.11.1).
  - Expected: `BUILD SUCCESSFUL` with 0 Kotlin errors and passing unit tests.

- [ ] **Step 5: Commit**
  - `git add android scripts/build_android.ps1`
  - `git commit -m "feat(android): localize Android Compose UI into DE/EN/FR/ES/IT and export to Pictures/LaternaMagica"`

---

### Task 4: Stylized Laterna Magica App Icon (Windows & Android)

**Files:**
- Create: `assets/icon/laterna_magica_master.png` (1024×1024 stylized Laterna Magica artwork)
- Create: `assets/icon/laterna_magica.ico` (multi-res 16/24/32/48/64/128/256 px)
- Create: `assets/icon/laterna_magica_256.png` (for runtime `ViewportBuilder::with_icon`)
- Create: `crates/spektrafilm-gui/build.rs` and `crates/spektrafilm-gui/laterna_magica.rc` (embeds `.ico` into `LaternaMagica.exe` via `windres` on Windows GNU targets)
- Modify: `crates/spektrafilm-gui/src/main.rs` (load embedded `laterna_magica_256.png` into `ViewportBuilder::with_icon`)
- Create: `android/app/src/main/res/mipmap-anydpi-v26/{ic_launcher.xml,ic_launcher_round.xml}`, `res/values/ic_launcher_background.xml`, `res/drawable-nodpi/ic_launcher_foreground.png`, and `res/mipmap-{mdpi,hdpi,xhdpi,xxhdpi,xxxhdpi}/{ic_launcher.png,ic_launcher_round.png}`
- Modify: `android/app/src/main/AndroidManifest.xml` (`android:icon="@mipmap/ic_launcher"`, `android:roundIcon="@mipmap/ic_launcher_round"`)
- Modify: `crates/spektrafilm-gui/tests/v03_gui_state.rs` (test embedded window icon decodes to valid non-empty 256×256 RGBA)

**Interfaces:**
- Produces: `spektrafilm_gui::theme::load_app_icon() -> egui::IconData` (or in `lib.rs` / `theme.rs`)

- [ ] **Step 1: Write failing test `test_embedded_laterna_magica_app_icon_is_valid_rgba` in `crates/spektrafilm-gui/tests/v03_gui_state.rs`**
  - Asserts `load_app_icon()` returns `width == 256`, `height == 256`, `rgba.len() == 256 * 256 * 4`, and contains non-uniform pixels (not blank).
  - Run: `cargo test -p spektrafilm-gui --test v03_gui_state test_embedded_laterna_magica_app_icon_is_valid_rgba` → Expected: FAIL.

- [ ] **Step 2: Generate all Windows & Android icon assets from the stylized Laterna Magica master image**
  - Copy generated master icon to `assets/icon/laterna_magica_master.png`.
  - Run a deterministic Python Pillow script to generate:
    - `assets/icon/laterna_magica.ico` (`16, 24, 32, 48, 64, 128, 256`)
    - `assets/icon/laterna_magica_256.png` (`256×256` RGBA)
    - Android Adaptive Icon foreground (`432×432` with 66% safe-zone centering on transparent background), background color `#16181B`, `mipmap-anydpi-v26/ic_launcher{,_round}.xml`, and legacy `mipmap-{mdpi,hdpi,xhdpi,xxhdpi,xxxhdpi}/ic_launcher{,_round}.png` (48, 72, 96, 144, 192 px).

- [ ] **Step 3: Wire Windows `build.rs` + `laterna_magica.rc` + `load_app_icon()` + `ViewportBuilder::with_icon(...)`, and Android `AndroidManifest.xml`**
  - `build.rs` checks `CARGO_CFG_TARGET_OS == "windows"` and compiles `laterna_magica.rc` with `windres` into `$OUT_DIR/laterna_magica_icon.o`, emitting `cargo:rustc-link-arg` (and `cargo:rerun-if-changed`).
  - Pass `load_app_icon()` to `ViewportBuilder::with_icon`.
  - Add `android:icon="@mipmap/ic_launcher"` and `android:roundIcon="@mipmap/ic_launcher_round"` to `AndroidManifest.xml`.

- [ ] **Step 4: Run tests to verify GREEN**
  - Run: `cargo test -p spektrafilm-gui --test v03_gui_state` and `cargo build --release -p spektrafilm-gui --bin LaternaMagica`
  - Expected: PASS, binary links cleanly with embedded icon resource.

- [ ] **Step 5: Commit**
  - `git add assets/icon crates/spektrafilm-gui android/app/src/main/res android/app/src/main/AndroidManifest.xml`
  - `git commit -m "feat(branding): add stylized Laterna Magica app icons for Windows and Android"`

---

### Task 5: v1.0.0 Release Metadata, Docs, CI, Android Release Signing & Local Verified Builds

**Files:**
- Modify: `Cargo.toml` (`version = "1.0.0"`)
- Modify: `android/app/build.gradle.kts` (`versionCode = 100`, `versionName = "1.0.0"`, optional env/properties `release` signing config)
- Modify: `.gitignore` and `android/.gitignore` (ensure `*.jks`, `*.keystore`, `keystore.properties`, `android/local.properties`, `android/app/src/main/jniLibs/`, `android/app/src/main/assets/spektrafilm_data/` are ignored)
- Modify: `README.md` (new English **Laterna Magica v1.0.0** README pointing to `https://github.com/AdonisWerther/laterna-magica` with full credits & GPL-3.0 / CC BY-SA 4.0 notices)
- Create: `CHANGELOG.md` and `docs/RELEASE_NOTES_v1.0.0.md`
- Modify: `.github/workflows/release.yml` (Windows + Android CI only, no stale `macos` job, `gradle/actions/setup-gradle@v4` with Gradle 8.11.1, non-clobbering: only publishes to GitHub Release on manual `workflow_dispatch` with `publish_release: true`)
- Modify: `scripts/package_windows.ps1` (versioned output + `dist/LaternaMagica-v1.0.0-win64-portable.zip`)
- Modify: `scripts/build_android.ps1` (supports local release keystore at `C:\Users\LarsJ\.android\laterna-magica-release.properties`, runs `assembleRelease`, outputs `dist/LaternaMagica-v1.0.0-android-arm64.apk` + convenience `dist/LaternaMagica-android-arm64.apk`)

- [ ] **Step 1: Generate local Android release keystore strictly outside the repository**
  - Create `C:\Users\LarsJ\.android\laterna-magica-release.jks` via `keytool -genkeypair` (2048-bit RSA, alias `laterna-magica`, 10000 days validity) and save its path/alias/passwords locally in `C:\Users\LarsJ\.android\laterna-magica-release.properties`.
  - Verify `git status` shows zero keystore/secret files anywhere inside the repo.

- [ ] **Step 2: Synchronize version `1.0.0`, update `.gitignore`, `build.gradle.kts`, packaging scripts, `README.md`, `CHANGELOG.md`, `docs/RELEASE_NOTES_v1.0.0.md`, and `.github/workflows/release.yml`**
  - Verify Windows window title shows `Laterna Magica v1.0.0`.
  - Confirm all 4 license files remain untouched.

- [ ] **Step 3: Run full workspace test suite**
  - Run: `cargo test --workspace`
  - Expected: Exit code `0`, 0 failures across all crates (`i18n`, 5-language `layout_scaling`, `f64_subprocess`, `v03_gui_state`, `spektrafilm-ffi`, upstream parity).

- [ ] **Step 4: Build & verify Windows Portable ZIP, Release-Signed Android APK, and `SHA256SUMS.txt`**
  - Run `.\scripts\package_windows.ps1 -Version 1.0.0` → verify `LaternaMagica.exe` launches cleanly (`> 2 s`), `data\profiles\*.json` = `90`, `data\i18n\*.json` = `5`, all 4 license files present, and `dist\LaternaMagica-v1.0.0-win64-portable.zip` created.
  - Run `.\scripts\build_android.ps1 -Version 1.0.0` → verify `apksigner.bat verify --verbose dist\LaternaMagica-v1.0.0-android-arm64.apk` exits `0`, and ZIP contains `lib/arm64-v8a/libspektrafilm_ffi.so`, `90` profiles, `5` i18n JSONs, ICC profiles, `ic_launcher` mipmaps, and all license files.
  - Generate `dist\SHA256SUMS.txt` for both archives and verify hashes match.

- [ ] **Step 5: Commit**
  - `git add Cargo.toml Cargo.lock android/app/build.gradle.kts .gitignore android/.gitignore README.md CHANGELOG.md docs/RELEASE_NOTES_v1.0.0.md .github/workflows/release.yml scripts/package_windows.ps1 scripts/build_android.ps1`
  - `git commit -m "chore(release): prepare Laterna Magica v1.0.0 for Windows and Android"`

---

### Task 6: Whole-Branch Review, GitHub Repo Setup & `v1.0.0` Release Publication

**Files:** None modified (git remotes, tag, and GitHub Release publication)

- [ ] **Step 1: Run fresh whole-branch code review (`research` subagent on `pro` model) & fix any Critical/Important findings via TDD**
  - Verify `cargo test --workspace` and release artifacts stay green if any fix commit is made.

- [ ] **Step 2: Create `AdonisWerther/laterna-magica` public repository via Better Browser (`Brave`)**
  - Create empty public repository `laterna-magica` (no auto-generated README/license/.gitignore) with description *"Laterna Magica — Spectral analog film emulation, vintage optics & darkroom studio for Windows & Android"*.

- [ ] **Step 3: Configure git remotes, push `main` and annotated tag `v1.0.0`**
  - `git remote rename origin upstream`
  - `git remote add origin https://github.com/AdonisWerther/laterna-magica.git`
  - `git tag -a v1.0.0 -m "Laterna Magica v1.0.0"`
  - `git push -u origin main` and `git push origin v1.0.0` (if Git Credential Manager prompts interactively, pause cleanly for the user).

- [ ] **Step 4: Publish GitHub Release `v1.0.0` with all 3 release assets**
  - Create Release for tag `v1.0.0` titled `Laterna Magica v1.0.0`, paste `docs/RELEASE_NOTES_v1.0.0.md`, attach:
    1. `dist/LaternaMagica-v1.0.0-win64-portable.zip`
    2. `dist/LaternaMagica-v1.0.0-android-arm64.apk`
    3. `dist/SHA256SUMS.txt`
  - Verify live GitHub repo page & release page load cleanly and list all 3 assets.
