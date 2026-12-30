<p align="center">
  <img src="assets/icon/laterna_magica_256.png" width="128" height="128" alt="Laterna Magica Icon" />
</p>

<h1 align="center">Laterna Magica</h1>

<p align="center">
  <strong>Spectral Analog Film Darkroom, Vintage Optics &amp; Lumix LUT Studio for Windows and Android</strong>
</p>

<p align="center">
  <em>100% Original Resolution &middot; 90 Spectral Film &amp; Paper Profiles &middot; Adobe RGB (1998) &amp; sRGB + ICC &middot; 5 Languages (DE / EN / FR / ES / IT)</em>
</p>

---

## Overview

**Laterna Magica** is a standalone, cross-platform analog film emulation and darkroom studio for **Windows (x64)** and **Android (`arm64-v8a`)**, built on the spectral physics of [andreavolpato/spektrafilm](https://github.com/andreavolpato/spektrafilm), [turbasvin/spektrafilm-rs](https://github.com/turbasvin/spektrafilm-rs), and community film profiles from [noahhaasis/negs](https://github.com/noahhaasis/negs).

It turns camera RAWs (`.RW2`, `.DNG`, `.ARW`, `.CR2`/`.CR3`, `.NEF`, `.ORF`), smartphone JPGs, and digital/AI artwork into physically modeled analog photographs — **without downscaling** and with full `.cube` / `.vlt` LUT compatibility for **Panasonic Lumix S9** and **LUMIX Lab** workflows.

---

## Key Features

- **90 Bundled Spectral Film & Paper Profiles** — Kodak Portra / Gold / Ektar / Vision3 / Double-X, Fujifilm Provia / Velvia / Pro 400H / Superia / Eterna, Ilford HP5 / Delta / FP4, CineStill & LomoChrome (`[APPROX]`), plus real Kodak Endura & Fujifilm Crystal Archive papers. Positive slide films automatically scan directly without color inversion.
- **12 Physical Film Formats (`8mm` to `8×10"`)** — Scales AgX silver-halide grain, dye-cloud softness, emulsion scatter, halation radius, and lens optics authentically from Regular 8 / Super 8 / 16mm / Super 16 / Half-Frame / Super 35 / 35mm up to 6×6, 6×7, 6×9, 4×5", and 8×10".
- **Vintage Optics & Analog Imperfections** — Physical Swirly & Vintage Bokeh (Helios 44-2, Petzval 85mm, Trioplan 100mm soap-bubble, Anamorphic 2×, Fast 50mm f/1.1) with interactive focus-point picking & external depth-map support, 7-tap spectral Chromatic Aberration + LoCA, 4 real camera diffusion filters, pre-film spectral Light Leaks, and post-film per-photo randomized Scratches, Dust & Hair fibers.
- **Physical & Chemical Double Exposure (`Double` tab)** — Three physically modeled analog modes (**In-Camera Emulsion**, **Negative Sandwich**, and **Paper Split-Print**) with Schwarzschild reciprocity failure (LIRF), non-commutative intermittency & Clayden effects, pre-flash fog, Redscale inverted emulsion, 10 spectral color gels, Splitzer masks, full 90-stock Film 2 selection in darkroom modes, and 8 curated presets.
- **Hybrid Analog Reference Look Match (`Match` tab)** — Offline blind analysis of an analog reference photograph (exposure- and scene-area-invariant color/tint, ESF softness, grain, and radial halation), natural-gamut profile-bank matching with Top-3 `hanatos2025` re-evaluation, and pointwise OKLab residual grading.
- **Photo Paper Frames & Instant Film** — Real measured paper-base borders, gallery baryta mounts, and **Polaroid 600 / SX-70** & **Instax Mini / Square / Wide** frames rendered at full native photo resolution.
- **100% Original Resolution & Color Management** — Linear `ITU-R BT.2020` internal pipeline with tiled zero-seam full-resolution export, **Adobe RGB (1998)** (default) and **sRGB** output with embedded ICC profiles, plus `f64` CPU reference export (`spektrafilm-f64.exe`) on Windows.
- **Lumix S9 / LUMIX Lab LUT Pipeline** — Import `.cube` and `.vlt` LUTs, combine them with physical film/optics at full resolution, or bake 33³ `.cube` camera LUTs directly for Real-Time LUT on Lumix cameras.
- **Multilingual UI (5 Languages)** — **Deutsch, English, Français, Español, Italiano** — automatically detects your OS language (with English fallback) and switches live in the `Setup` tab without restarting.
- **Floating Smoked-Glass Darkroom UI** — Unified translucent smoked-glass interface over a full-bleed canvas on both Windows and Android, with switchable palettes, optional tactile shadows, 60-step Undo/Redo, and live RGB histogram (Windows).
- **Profile Updater & AI/CLI Automation** — Import newer upstream Spektrafilm profiles/releases with rollback protection, plus headless JSON CLI (`spektrafilm-cli`) and `stdio` MCP server support (see [docs/MCP_AGENT_SETUP.md](docs/MCP_AGENT_SETUP.md)).

---

## Analog Video Pipeline (Windows, v1.0.3)

**Laterna Magica** now combines photo and analog video processing in a single Windows desktop app (`LaternaMagica.exe`):

- **Video Pipeline (`crates/spektrafilm-video`):** Clip-based SDR/CFR processing on top of the existing `StudioEngine` (no duplicated film/LUT physics): FFmpeg-CLI 16-bit RGB decode/encode, frame-exact In/Out trimming, optional audio stream copy, clip-locked auto exposure, per-frame spectral grain seeding, linear-light film shutter integration (`film_shutter`), Film Breath, Gate Weave, and transport-aware Film Damage (`film_damage.transport`).
- **Virtual DI Direct Negative Scan & Print Path:** Cinema negatives (Vision3, Eterna, EXR, Double-X) target bundled cinema print stocks (2383/2393/2302), or opt into neutral virtual DI direct scan (`direct_negative_scan`) directly inside the `Darkroom` tab.
- **Analog Electronic Video (`ntsc-rs` & `vhs-phys`):** Opt-in tape/CRT post-stage with two backends: `ntsc_rs` (fast NTSC/VHS signal processing + clean-room CRT display model) and `vhs_phys` (`vhsphys-core`, preselected in the UI: physical FM/head/tape/deck/CRT model for NTSC/PAL/PAL-60, 17 condition presets, optional camera pickup tubes, TOML overrides).
- **Integrated Transport Bar & Proxy Playback:** Both the floating smoked-glass and classic docked layouts display a timeline/trim transport bar in Video mode with scrub, frame stepping (`←`/`→`), `Play`/`Pause` (`Space`, silent proxy playback via `PreparedVideoSession::render_sequence`), Loop, `Set In`/`Set Out` (`I`/`O`), `Ctrl+O`/`Ctrl+E`, Video Undo/Redo refresh, writable export-folder default/fallback, and a quick `Photo mode` switch.
- **Bundled FFmpeg on Windows:** `scripts/package_windows.ps1` bundles a BtbN FFmpeg n9.1 GPL shared build under `ffmpeg/` next to `LaternaMagica.exe` (discovered automatically without PATH changes or extra installers). CLI commands: `spektrafilm-cli video-probe` and `spektrafilm-cli render-video`. Android MediaCodec video support is not wired up yet.

Full architecture, motion JSON schema, CLI examples, and color limits: [docs/VIDEO_PIPELINE.md](docs/VIDEO_PIPELINE.md).

---

## Downloads & Installation (v1.0.3)

Grab the latest release from the [Releases page](https://github.com/AdonisWerther/laterna-magica/releases/latest):

### Windows (x64 Portable)
1. Download `LaternaMagica-v1.0.3-win64-portable.zip`.
2. Extract the archive anywhere (no installer required; user presets, LUTs & UI settings stay portable inside `user/`).
3. Launch `LaternaMagica.exe` (keep `spektrafilm-f64.exe`, `spektrafilm-cli.exe`, `data/`, `ffmpeg/`, and the bundled `.dll` files in the same folder).

### Android (`arm64-v8a`, Android 10+)
1. Download `LaternaMagica-v1.0.3-android-arm64.apk` onto your phone (tested on Samsung Galaxy S24).
2. Install the APK (enable *"Install unknown apps"* for your browser/file manager if prompted).
3. Exported full-resolution photos are saved directly to `Pictures/LaternaMagica/` with embedded ICC profiles.

### Verify Checksums
```powershell
Get-FileHash LaternaMagica-v1.0.3-win64-portable.zip, LaternaMagica-v1.0.3-android-arm64.apk -Algorithm SHA256
```
Compare against `SHA256SUMS.txt` attached to the release.

---

## Building From Source

### Prerequisites
- **Rust** stable (`>= 1.85`) with targets `x86_64-pc-windows-gnu` (or `msvc`) and `aarch64-linux-android`
- **Windows:** WinLibs MinGW-w64 (for GNU target + `windres`) or MSVC Build Tools
- **Android:** Android SDK 35, NDK 27.x, JDK 17, Gradle 8.11.1

### Windows Portable Build & Tests
```powershell
cargo test --workspace
powershell.exe -ExecutionPolicy Bypass -File .\scripts\package_windows.ps1 -Version 1.0.3
```
Outputs `dist\LaternaMagica-win64\LaternaMagica.exe` (with bundled `ffmpeg/`) and `dist\LaternaMagica-v1.0.3-win64-portable.zip`.

### Android `arm64-v8a` APK Build
```powershell
powershell.exe -ExecutionPolicy Bypass -File .\scripts\build_android.ps1 -Version 1.0.3
```
Outputs `dist\LaternaMagica-v1.0.3-android-arm64.apk` (uses `assembleRelease` automatically when release signing properties or `LATERNA_KEYSTORE_PATH` are configured; pass `-DebugBuild` for local debug builds).

---

## Credits & Licensing

Laterna Magica stands on the shoulders of generous open-source photography and color-science work:

- **Spectral film & paper physics, profiles & architecture:** [andreavolpato/spektrafilm](https://github.com/andreavolpato/spektrafilm) by Andrea Volpato (GNU GPL-3.0 / CC BY-SA 4.0 data — see `data/license/SPEKTRAFILM_LICENSE.txt`).
- **Rust GPU/CPU reference port:** [turbasvin/spektrafilm-rs](https://github.com/turbasvin/spektrafilm-rs) (GNU GPL-3.0).
- **Additional spectral film profiles (59 stocks):** [noahhaasis/negs](https://github.com/noahhaasis/negs) / Fotufilm by Noah Haasis (CC BY-SA 4.0 — see `data/license/FOTUFILM_LICENSE.txt` and `data/license/NEGS_PROFILES_CHANGELOG.txt`).
- **Spectral upsampling LUTs (`hanatos2025_*`):** [Johannes Hanatos](https://github.com/hanatos) ([vkdt](https://github.com/hanatos/vkdt)).
- **NTSC/VHS signal processing (`ntsc-rs`):** [ntsc-rs](https://github.com/ntsc-rs/ntsc-rs) by valadaptive (MIT OR ISC OR Apache-2.0) — pinned git dependency used by the opt-in analog-video stage; license texts and notices in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and `third_party/ntsc-rs/`.
- **Physical VHS simulation (`vhs-phys`):** [vhs-phys](https://github.com/allthemalware/vhs-phys) by allthemalware — pinned git dependency (`vhsphys-core`) used by the opt-in physical analog-video backend; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

### License
- **Source Code:** GNU General Public License v3.0 ([LICENSE](LICENSE))
- **Bundled Film/Paper Profiles & Spectral LUTs:** Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0)
