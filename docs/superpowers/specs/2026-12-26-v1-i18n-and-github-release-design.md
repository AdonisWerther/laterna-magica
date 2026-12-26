# Design Spec: Laterna Magica v1.0.0 — Multilingual (DE/EN/FR/ES/IT) & First GitHub Release

**Date:** 2026-12-26
**Target Repository:** `https://github.com/AdonisWerther/laterna-magica` (public, GPL-3.0 + CC BY-SA 4.0 data notices)
**Release Version:** `v1.0.0` (`Cargo.toml` `1.0.0`, Android `versionName = "1.0.0"`, `versionCode = 100`)

---

## 1. Intent & Why

Laterna Magica v0.5.1 is functionally verified on both Windows and Samsung Galaxy S24 Android. Before publishing the first public GitHub release (`v1.0.0`), the apps need to be welcoming to international users across five languages — **German (`de`), English (`en`), French (`fr`), Spanish (`es`), and Italian (`it`)** — automatically defaulting to the operating system's language while remaining live-switchable in the `Setup` tab. Alongside localization, the repository, documentation, CI workflow, version metadata, Android release signing, and release archives must be cleaned up and published to `AdonisWerther/laterna-magica`.

---

## 2. Goals, Non-Goals & Anti-Goals

### Goals
1. **5-Language Full UI Localization (`de`, `en`, `fr`, `es`, `it`)** on both Windows (`egui 0.31`) and Android (Jetpack Compose) with authentic analog-photography & darkroom terminology.
2. **Automatic OS Language Detection (`Auto (System)`)** on both platforms, mapping primary language tags (`de`, `en`, `fr`, `es`, `it`) with deterministic fallback to **`en`** for any other OS locale.
3. **Instant Live Language Switching** in the `Setup` tab on both Windows and Android (no restart required), persisted in `user/ui_theme.json` (Windows) and `SharedPreferences("laterna_magica_ui")` (Android).
4. **Zero Layout Regressions Across All 5 Languages:** `layout_scaling.rs` verifies `0 px` horizontal overflow across all 9 tabs, both Classic and Glass modes, at `1280×760`, `780×560`, and `680×480` for all 5 languages.
5. **Localized Shared Catalog Metadata:** Format labels/descriptions, scanner/halation/bokeh/CA/light-leak/scratch/frame preset labels, starter-look titles/subtitles, and profile badges/categories display in the active language while keeping all internal profile/preset IDs and `RECIPE_SCHEMA_VERSION = 1` JSON schemas unchanged.
6. **GitHub v1.0.0 Release Readiness & Publication:**
   - Synchronized version `1.0.0` across Rust crates, Windows titlebar, Android `build.gradle.kts` (`versionCode = 100`), and release filenames.
   - English public `README.md`, `CHANGELOG.md`, `docs/RELEASE_NOTES_v1.0.0.md`, and updated `.github/workflows/release.yml`.
   - Signed Android release APK (`assembleRelease`) using a local keystore stored strictly outside git, plus portable Windows `.zip` bundle and `SHA256SUMS.txt`.
   - Repository creation at `AdonisWerther/laterna-magica` (preserving `turbasvin/spektrafilm-rs` as `upstream` remote), pushing `main` + tag `v1.0.0`, and publishing GitHub Release `v1.0.0` with all release assets.

### Non-Goals
- Right-to-left (RTL) scripts or CJK font bundling (all 5 target languages use Latin script supported natively by the existing `egui` and Android fonts).
- Translating upstream film/paper stock proper names (e.g., `Kodak Portra 400`, `Fujifilm Provia 100F`, `Ilford HP5 Plus 400` remain verbatim proper nouns).
- Changing internal Rust crate names (`spektrafilm-*`), Android `applicationId = "de.spektrafilm.studio"`, `RECIPE_SCHEMA_VERSION = 1`, or physics/rendering algorithms.
- Modifying any of the 4 license/attribution files (`LICENSE`, `SPEKTRAFILM_LICENSE.txt`, `FOTUFILM_LICENSE.txt`, `NEGS_PROFILES_CHANGELOG.txt`).

### Anti-Goals
- Never commit any Android signing keystore (`.jks`/`.keystore`), keystore passwords, or access tokens into git.
- Never allow missing translation keys or mismatched format placeholders (`{name}`, `{count}`, etc.) to reach release builds.
- Never break horizontal wrapping or trigger right-edge overflow in French/Spanish/Italian where strings are typically 15–30% longer than English/German.
- Never downgrade exported image resolution or break existing `.sfrecipe.json` / `.sfpreset.zip` / `user/ui_theme.json` files.

---

## 3. Approaches Considered

### Approach 1 (Selected): Shared JSON Language Catalogs (`data/i18n/{de,en,fr,es,it}.json`) + Thin Native Helpers
- **How it works:** All UI and catalog strings live in five flat UTF-8 JSON files under `data/i18n/`: `de.json`, `en.json`, `fr.json`, `es.json`, `it.json`.
  - Rust embeds them at compile time via `include_str!` in `crates/spektrafilm-studio/src/i18n.rs`, parsed once into `LazyLock<HashMap<String, String>>` per language.
  - Android bundles the same `data/i18n/*.json` files into `assets/spektrafilm_data/i18n/` during `build_android.ps1` and loads them once at startup into `StudioI18n`.
- **Trade-offs:** Uses a lightweight Compose `LocalAppLang` + `tr(key)` helper on Android instead of Android `strings.xml`, so the launcher name stays `"Laterna Magica"` (language-neutral). In return, Windows and Android stay 100% in sync from one single source of truth, switching languages is instant without an Android `Activity` recreate, and future GitHub contributors can add new languages by copying one JSON file.

### Approach 2 (Rejected): Separate Platform Systems (`fluent`/`rust-i18n` + Android `res/values-*/strings.xml`)
- **Trade-offs:** Duplicates ~350–400 strings across two incompatible formats, still requires a custom solution for shared `catalog.rs` descriptions, and requires migrating Android from `ComponentActivity` to `AppCompatActivity` plus Activity recreation on language switches.

### Approach 3 (Rejected): Rust `match` Tables + JNI String Lookups from Android
- **Trade-offs:** Adds unnecessary JNI call overhead during Compose recompositions and raises the barrier for open-source community translations.

---

## 4. Detailed Architecture & Design

### 4.1 Shared Translation Catalogs (`data/i18n/{de,en,fr,es,it}.json`)
- **Format:** Flat JSON object `{ "<dot.separated.key>": "<localized string>" }`, UTF-8 without BOM, alphabetically sorted keys.
- **Placeholder Convention:** Named braces such as `{name}`, `{count}`, `{width}`, `{height}`, `{ms}`, `{films}`, `{papers}`, `{overrides}`, `{tag}`, `{repo}`, `{error}`, `{path}`.
- **Key Namespaces:**
  - `app.*` — window title, tagline, workflow modes, compare/undo/redo/export/open topbar buttons, bottom bar labels, inspector toggle (`Panel ›` / `‹ Inspector`).
  - `tab.*` — the 9 tab labels (`film`, `optics`, `grain`, `darkroom`, `frame`, `scanner`, `defects`, `lut`, `setup`) and shared footer hints.
  - `canvas.*` — empty-state welcome hero, drop hints, focus-point instructions, split/original compare overlays, toast badges.
  - `film.*`, `optics.*`, `grain.*`, `darkroom.*`, `frame.*`, `scanner.*`, `defects.*`, `lut.*`, `setup.*` — card titles, subtitles, slider labels, tooltips, dropdown labels, buttons, empty hints.
  - `export.*` — Windows export dialog & Android export controls, color spaces, formats, backend labels, progress & completion messages.
  - `status.*` — worker status messages, errors, preset/LUT/updater notifications, dialog titles.
  - `catalog.*` — localized labels/subtitles/descriptions keyed by stable IDs from `catalog.rs`:
    - `catalog.badge.<id>` (`paper`, `cine_print`, `bw_slide`, `bw`, `slide`, `cinema`, `negative`)
    - `catalog.category.<id>` (`paper_print`, `bw`, `slide`, `cinema`, `color_negative`)
    - `catalog.format.<id>.label` / `.desc`
    - `catalog.scanner.<id>.label` / `.desc`
    - `catalog.halation.<id>.label` / `.desc`
    - `catalog.bokeh.<id>.label` / `.desc`
    - `catalog.ca.<id>.label` / `.desc`
    - `catalog.leak.<id>.label` / `.desc`
    - `catalog.scratch.<id>.label` / `.desc`
    - `catalog.frame.<id>.label` / `.desc`
    - `catalog.starter.<id>.label` / `.subtitle`
- **Verified Analog Photography Terminology Baseline:**
  - Enlarger: `Vergrößerer` (DE) / `Enlarger` (EN) / `Agrandisseur` (FR) / `Ampliadora` (ES) / `Ingranditore` (IT)
  - Halation: `Halation` (DE) / `Halation` (EN) / `Halation` (FR) / `Halación` (ES) / `Alonatura` (IT)
  - Film grain: `Filmkorn` (DE) / `Film grain` (EN) / `Grain argentique` (FR) / `Grano de película` (ES) / `Grana pellicola` (IT)
  - Slide / Reversal: `Dia / Positiv` (DE) / `Slide / Positive` (EN) / `Diapositive` (FR) / `Diapositiva` (ES) / `Diapositiva` (IT)
  - Push / Pull: `Push / Pull` (DE) / `Push / Pull` (EN) / `Poussé / Retenu` (FR) / `Forzado / Retenido` (ES) / `Tiraggio / Ridotto` (IT)
  - Darkroom / Lab: `Labor` (DE) / `Darkroom` (EN) / `Labo` (FR) / `Labo` (ES) / `Camera oscura` / `Lab` (IT — short tab label `Lab` to prevent tab wrap bloat)
  - Light leaks: `Lichtlecks` (DE) / `Light leaks` (EN) / `Fuites de lumière` (FR) / `Fugas de luz` (ES) / `Infiltrazioni di luce` (IT)
  - Scratches & Dust: `Kratzer & Staub` (DE) / `Scratches & Dust` (EN) / `Rayures & Poussière` (FR) / `Arañazos y polvo` (ES) / `Graffi e polvere` (IT)
  - Chromatic Aberration: `Chromatische Aberration` (DE) / `Chromatic Aberration` (EN) / `Aberration chromatique` (FR) / `Aberración cromática` (ES) / `Aberrazione cromatica` (IT)

### 4.2 Rust i18n Core (`crates/spektrafilm-studio/src/i18n.rs`)
- `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum AppLanguage { #[default] Auto, De, En, Fr, Es, It }`
- `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub enum ResolvedLanguage { De, En, Fr, Es, It }`
  - `ResolvedLanguage::ALL = [De, En, Fr, Es, It]`
  - `ResolvedLanguage::from_locale_tag(tag: &str) -> ResolvedLanguage`: normalizes separators (`_` → `-`), extracts primary subtag before `-`/`.`/`@`, matches `de`/`en`/`fr`/`es`/`it` case-insensitively, defaults to `En`.
  - `AppLanguage::resolve(self) -> ResolvedLanguage`: returns `detect_os_language()` for `Auto`, else the explicit language.
  - `AppLanguage::autonym(self) -> &'static str` for fixed native language names (`Deutsch`, `English`, `Français`, `Español`, `Italiano`), while `Auto` displays localized `setup.lang.auto` + detected language code, e.g. `Auto (System: DE)`.
- **OS Locale Detection (`detect_os_language()`):**
  - On `#[cfg(target_os = "windows")]`: calls Win32 `GetUserDefaultLocaleName` via direct `extern "system"` binding to `kernel32` (0 extra crates), parsing the returned UTF-16 BCP-47 tag (e.g., `de-DE`, `fr-FR`, `es-ES`, `it-IT`, `en-US`). Falls back to `LC_ALL`/`LANG` env vars if the Win32 call returns `0`, then `ResolvedLanguage::En`.
  - On non-Windows targets: inspects `LC_ALL`, `LC_MESSAGES`, `LANG` env vars, fallback `ResolvedLanguage::En`.
- **Lookup API:**
  - `pub fn tr(lang: ResolvedLanguage, key: &str) -> &'static str` (interned via `LazyLock<HashMap<String, String>>` where strings live for `'static`; fallback chain: `lang` → `En` → leaks/returns empty? Better: return `&'static str` from `LazyLock` for catalog hits, or return `Cow<'static, str>` / `&str` where missing key returns the key itself cleanly without leaking! Specifically `pub fn tr<'a>(lang: ResolvedLanguage, key: &'a str) -> &'a str` using `'static` map values coerced to `'a`!).
  - `pub fn tr_fmt(lang: ResolvedLanguage, key: &str, args: &[(&str, &str)]) -> String` replaces `{arg_name}` tokens.
  - `pub fn tr_catalog(lang: ResolvedLanguage, key: &str, fallback: &str) -> String` looks up optional catalog key and returns localized string or `fallback`.
- **Unit Tests in `i18n.rs`:**
  - Verify all 5 JSON catalogs parse cleanly.
  - Verify exact key-set parity across all 5 languages (`de == en == fr == es == it`).
  - Verify no empty/whitespace-only translations and identical `{placeholder}` token sets across all 5 languages for every key.
  - Verify locale tag parsing (`"de-DE"`, `"fr_CH.UTF-8"`, `"es-419"`, `"it-IT"`, `"pt-BR"`→`En`, `""`→`En`).
  - Verify every preset/format/starter-look ID in `catalog.rs` has corresponding keys in all 5 catalogs.

### 4.3 Windows GUI Integration (`crates/spektrafilm-gui`)
- Add `#[serde(default)] pub language: AppLanguage` to `StudioThemeConfig` in `theme.rs` (backward-compatible with existing `user/ui_theme.json` files).
- Add helper methods on `StudioAppState`:
  - `pub fn lang(&self) -> ResolvedLanguage`
  - `pub fn tr<'a>(&self, key: &'a str) -> &'a str`
  - `pub fn tr_fmt(&self, key: &str, args: &[(&str, &str)]) -> String`
- Add a **"Sprache / Language"** section at the top of the Design/Options card (or dedicated first-class card) in `tabs/setup.rs`:
  - Pill buttons: `Auto (System: XX)`, `Deutsch`, `English`, `Français`, `Español`, `Italiano`.
  - Clicking immediately updates `state.theme.language`, sets `state.theme_dirty = true`, and saves `user/ui_theme.json` right away so the user doesn't have to click "Save Theme" separately.
- Replace all hardcoded German UI strings across `main.rs`, `canvas.rs`, `components.rs`, `export_dialog.rs`, `state.rs`, `tabs/{mod,film,optics,grain,darkroom,frame,scanner,defects,lut,setup}.rs` with `tr` / `tr_fmt`.
- Ensure tab labels and pill buttons remain concise across DE/EN/FR/ES/IT; extend `crates/spektrafilm-gui/tests/layout_scaling.rs` to test **every `ResolvedLanguage` (`De`, `En`, `Fr`, `Es`, `It`)** across all 9 tabs at `1280×760`, `780×560`, and `680×480` (both Classic & Glass modes) asserting `0 px` horizontal overflow.

### 4.4 Android Compose Integration (`android/app/`)
- Sync `data/i18n/` into `android/app/src/main/assets/spektrafilm_data/i18n/` in `scripts/build_android.ps1` (and verify in AssetSync/APK checks).
- Add `android/app/src/main/java/de/spektrafilm/studio/ui/i18n/StudioI18n.kt`:
  - `enum class AppLanguage(val code: String)` (`AUTO("auto")`, `DE("de")`, `EN("en")`, `FR("fr")`, `ES("es")`, `IT("it")`).
  - `StudioI18n.init(context)` loads the 5 JSON files from `assets/spektrafilm_data/i18n/` into immutable `Map<String, Map<String, String>>` once.
  - `detectOsLanguage(): String` reads `LocaleList.getDefault().get(0)?.language` (fallback `Locale.getDefault().language`), normalizes to `de/en/fr/es/it`, fallback `en`.
  - `LocalAppLang = staticCompositionLocalOf { "en" }` provided at the root of `SpektrafilmStudioTheme` from `state.resolvedLanguage`.
  - Composable helpers `tr(key)` and `trFmt(key, vararg pairs)` + non-composable `StudioI18n.tr(lang, key)` for `StudioViewModel` status messages.
- Persist `"app_language"` (`"auto"` default) in `SharedPreferences("laterna_magica_ui")` inside `StudioViewModel`.
- Add matching Language selector card in `SetupTab.kt` (`Auto (System: XX)` + `Deutsch`, `English`, `Français`, `Español`, `Italiano`).
- Replace all hardcoded German UI strings across `MainActivity.kt`, `StudioComponents.kt`, `StudioViewModel.kt`, `MediaExporter.kt`, and all 9 `ui/tabs/*Tab.kt` files.
- **Builder Call (User Visible):** Update Android export gallery folder in `MediaExporter.kt` from `Pictures/SpektrafilmStudio` to `Pictures/LaternaMagica` for clean `v1.0.0` branding (existing photos remain untouched in `Pictures/SpektrafilmStudio`).

### 4.4b Stylized Laterna Magica App Icon (Windows & Android)
- **Visual Identity:** Minimalist, stylized **Laterna Magica** (vintage magic lantern) silhouette in warm projector-lantern amber-gold (`#E6A94A` / `#F3C46B`) with a subtle optical projection cone on a matte darkroom obsidian background (`#16181B`), crisp and legible down to `16×16` px and `48 dp`.
- **Windows:**
  - Multi-resolution `assets/icon/laterna_magica.ico` (`16, 24, 32, 48, 64, 128, 256` px) embedded into `LaternaMagica.exe` via `crates/spektrafilm-gui/build.rs` + `windres` (with `.rc` resource file, zero new crate dependencies; falls back cleanly on non-Windows targets).
  - Embedded `assets/icon/laterna_magica_256.png` passed to `eframe::ViewportBuilder::with_icon(...)` so window titlebar & Alt-Tab match the executable icon.
- **Android:**
  - Adaptive icon (`res/mipmap-anydpi-v26/ic_launcher.xml`, `ic_launcher_round.xml`) with darkroom background (`#16181B`) + safe-zone-padded foreground layer (`res/drawable-nodpi/ic_launcher_foreground.png`), plus legacy square & round mipmaps (`mipmap-{mdpi,hdpi,xhdpi,xxhdpi,xxxhdpi}/ic_launcher.png` & `ic_launcher_round.png`).
  - Referenced in `AndroidManifest.xml` via `android:icon="@mipmap/ic_launcher"` and `android:roundIcon="@mipmap/ic_launcher_round"`.

### 4.5 First GitHub Release (`v1.0.0`) Preparation & Publication
1. **Version Synchronization:**
   - `Cargo.toml` `[workspace.package] version = "1.0.0"`.
   - `android/app/build.gradle.kts`: `versionCode = 100`, `versionName = "1.0.0"`.
   - Windows window title: `Laterna Magica v1.0.0`.
   - Release filenames:
     - `LaternaMagica-v1.0.0-win64-portable.zip` (extracts cleanly to `LaternaMagica-v1.0.0-win64/` containing `LaternaMagica.exe`, `spektrafilm-cli.exe`, `spektrafilm-f64.exe`, `data/` incl. `i18n/` & 90 profiles, MinGW runtime DLLs, all 4 license files, `README_MCP_AGENT.md`).
     - `LaternaMagica-v1.0.0-android-arm64.apk` (release-signed `arm64-v8a` APK).
     - `SHA256SUMS.txt` (checksums for both archives).
2. **Android Release Keystore & Signing:**
   - `android/app/build.gradle.kts` configures a `release` `signingConfig` reading `LATERNA_KEYSTORE_PATH`, `LATERNA_KEYSTORE_PASSWORD`, `LATERNA_KEY_ALIAS`, `LATERNA_KEY_PASSWORD` from environment variables (or gitignored `android/keystore.properties`), falling back gracefully only if explicitly building debug.
   - Generate a fresh local 2048-bit RSA keystore outside git at `C:\Users\LarsJ\.android\laterna-magica-release.jks` (valid 25 years) and record credentials locally in `C:\Users\LarsJ\.android\laterna-magica-release.properties` (never committed).
   - Update `scripts/build_android.ps1` to accept optional `-Version "1.0.0"` and `-DebugBuild` switch, defaulting to `assembleRelease` when keystore env/properties exist, and copying the signed APK to `dist/LaternaMagica-v1.0.0-android-arm64.apk` (plus `dist/LaternaMagica-android-arm64.apk` convenience copy).
   - Add `*.jks`, `*.keystore`, `keystore.properties`, `android/local.properties`, `android/app/src/main/jniLibs/`, `android/app/src/main/assets/spektrafilm_data/` to `.gitignore` / `android/.gitignore`.
3. **Documentation & Attribution:**
   - New public English `README.md` for **Laterna Magica** (`https://github.com/AdonisWerther/laterna-magica`) with ASCII banner, feature highlights, 5-language support, Windows & Android installation + upgrade notes, Lumix S9 workflow, CLI/MCP quickstart, build-from-source instructions, and full GPL-3.0 + CC BY-SA 4.0 upstream credits (`andreavolpato/spektrafilm`, `turbasvin/spektrafilm-rs`, `noahhaasis/negs`, Johannes Hanatos).
   - `CHANGELOG.md` with structured `v1.0.0` entry.
   - `docs/RELEASE_NOTES_v1.0.0.md` ready for the GitHub Release page.
   - Updated `.github/workflows/release.yml` (**Builder Call — Safe Non-Clobbering CI for Windows + Android only**):
     - Remove the legacy upstream `macos` job (whose `scripts/package_macos_app.sh` still references removed `spektrafilm-gui` binary and `0.1.2` metadata; `v1.0.0` ships Windows x64 + Android `arm64-v8a`).
     - Trigger on `workflow_dispatch` (with optional `publish_release` boolean input, default `false`) and `push` to `main` (build & verify CI artifacts via `actions/upload-artifact@v4`, using `gradle/actions/setup-gradle@v4` with Gradle `8.11.1` so no committed Gradle wrapper jar is needed).
     - Do **not** auto-overwrite `v*` GitHub Release assets on tag push without signing secrets — local signed builds are the authoritative publisher for `v1.0.0`, while future CI-driven releases can opt in once `ANDROID_KEYSTORE_B64` / signing secrets are added to GitHub Actions.
4. **GitHub Setup & Publication (`AdonisWerther/laterna-magica`):**
   - Create public repository `AdonisWerther/laterna-magica` (empty, no auto-README/license so our git history pushes cleanly) via Better Browser (`Brave`).
   - Rename local `origin` → `upstream` (`https://github.com/turbasvin/spektrafilm-rs.git`) and add `origin` → `https://github.com/AdonisWerther/laterna-magica.git`.
   - Push `main` and annotated tag `v1.0.0` to `origin`.
   - Create & publish GitHub Release `v1.0.0` on `AdonisWerther/laterna-magica` with `docs/RELEASE_NOTES_v1.0.0.md` and upload the locally built, verified, signed `LaternaMagica-v1.0.0-win64-portable.zip`, `LaternaMagica-v1.0.0-android-arm64.apk`, and `SHA256SUMS.txt`.

---

## 5. Verification Plan

1. **Automated Tests:**
   - `cargo test --workspace` exits `0` — including:
     - New `i18n` completeness, placeholder-parity, locale-resolution, and catalog-coverage tests in `spektrafilm-studio`.
     - Expanded `layout_scaling.rs` verifying `0 px` horizontal overflow across all 9 tabs × 5 languages × 3 viewports × Classic & Glass modes.
     - Existing `f64_subprocess.rs`, `v03_gui_state.rs`, FFI, and upstream parity tests.
2. **Packaged Release Verification:**
   - Windows ZIP (`dist/LaternaMagica-v1.0.0-win64-portable.zip`) extracts cleanly, `LaternaMagica.exe` launches cleanly (`> 2 s`), contains 90 profiles, 5 i18n JSONs, `spektrafilm-f64.exe`, `spektrafilm-cli.exe`, and all 4 license files.
   - Android Release APK (`dist/LaternaMagica-v1.0.0-android-arm64.apk`) verified with `apksigner verify` (or `jarsigner -verify`) + ZIP inspection (`lib/arm64-v8a/libspektrafilm_ffi.so`, 90 profiles, 5 i18n JSONs, ICC profiles, license files).
   - `dist/SHA256SUMS.txt` hashes verified against both release files.
3. **GitHub Live Verification:**
   - Confirm `https://github.com/AdonisWerther/laterna-magica` shows `README.md`, `main` branch, tag `v1.0.0`, and published Release `v1.0.0` with all 3 downloadable assets.

---

## 6. Left to the Builder

- Exact decomposition of key names inside `data/i18n/{de,en,fr,es,it}.json` (as long as the namespace structure and completeness tests pass).
- Minor copy adjustments in FR/ES/IT tab labels or button strings if `layout_scaling.rs` detects clipping or excessive wrapping at `680×480`.
- Updating `android/app/src/main/java/de/spektrafilm/studio/ui/components/StudioComponents.kt` and `MediaExporter.kt` error strings to route cleanly through `StudioI18n`.
- Ensuring `git push` authentication works cleanly via Git Credential Manager (or pausing to ask the user only if GitHub prompts for interactive login/2FA).
