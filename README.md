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

## Video Pipeline (Library + CLI, Work in Progress)

This branch adds `crates/spektrafilm-video`, a clip-based video pipeline on top of the existing `StudioEngine`: FFmpeg-CLI decode/encode (16-bit RGB, SDR BT.709), frame-exact trimming, optional audio stream copy, clip-locked auto exposure, per-frame spectral grain seeding, and temporal film effects (Film Breath, Gate Weave, animated Film Damage). `PreparedVideoSession` caches FFmpeg tools, probe/timeline metadata, clip AE lock and a `PreparedStudioRender` session cache (parsed profiles, LUTs and the calibrated film pipeline) so each frame reuses the look without rebuilding it. Phase B adds linear-light film shutter integration (`film_shutter`), transport-aware persistent scratches vs. transient gate dust (`film_damage.transport`) and an opt-in virtual DI direct scan for negative stocks (`direct_negative_scan`) alongside the bundled cinema print-film workflow. Phase C adds an overlapping encoder queue (`parallel_encode`), `h264_nvenc`/`hevc_nvenc` hardware encoding support (`--hardware-encode`) and an egui `Video` inspector tab with clip import/drop, frame scrubbing, In/Out trim, temporal and analog-video controls, debounced preview via a persistent session worker and a video export dialog. Phase D adds opt-in analog electronic video with two backends: the fast `ntsc-rs` NTSC/VHS signal stage + clean-room CRT display model, and the physical `vhs-phys` engine (`vhsphys-core`: FM tape recording/playback, head/tape physics, deck electronics, timebase, CRT decoding; presets, TV standards NTSC/PAL/PAL-60, optional camera pickup tubes). It is available through the library API, the GUI and the `spektrafilm video-probe` / `spektrafilm render-video` CLI commands; `scripts/benchmark_video.ps1` runs a repeatable resolution/fps/backend benchmark matrix. The Android MediaCodec path is not wired up yet.

FFmpeg/FFprobe must be installed separately (PATH, `SPEKTRAFILM_FFMPEG_DIR`, or `--ffmpeg-dir`). Full architecture, motion JSON schema, CLI examples, color limits, and next integration steps: [docs/VIDEO_PIPELINE.md](docs/VIDEO_PIPELINE.md).

---

## Video Magica (Standalone Portable Video App)

This branch also adds `crates/video-magica`, which builds **Video Magica** (`VideoMagica.exe`): a focused, video-only Windows app built on the same video pipeline, `StudioEngine`, film/print data and egui components as Laterna Magica. It is intended as a testable standalone app before the video workflow is merged into the main Laterna Magica shell; Android is not part of this stage.

- Single-file portable executable: embeds a compressed runtime payload with a BtbN FFmpeg n9.1 GPL shared build (FFmpeg/FFprobe + DLLs + license) and the `data/` tree; first launch extracts it to `%LOCALAPPDATA%\VideoMagica\runtime\<payload-id>`. No installer or external FFmpeg installation is required.
- Video-focused shell: timeline/trim transport, Play/Pause proxy playback, frame stepping, loop, trim In/Out; reuses the Video (clip, temporal film effects, analog VHS-Phys/ntsc-rs, encoder), Film, Grain and Darkroom inspector panels; export dialog with progress/cancel; 5-language UI.
- Sequential proxy playback: `PreparedVideoSession::render_sequence` renders a clip range through the same shutter/temporal/analog pipeline as export with one decoder process per playback run (silent, source-fps paced when rendering keeps up).
- Headless verification and automation: `VideoMagica.exe --self-test` renders a synthetic clip through film look + temporal effects + VHS-Phys and verifies audio/video output; `--export` renders clips headlessly.

Build the portable release:
```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/package_video_magica.ps1
```
Output: `dist/video-magica/VideoMagica.exe` (and a convenience copy at the workspace root). Full details, runtime layout, CLI reference, verification results and fusion notes: [docs/VIDEO_MAGICA.md](docs/VIDEO_MAGICA.md).

---

## Downloads & Installation (v1.0.1)

Grab the latest release from the [Releases page](https://github.com/AdonisWerther/laterna-magica/releases/latest):

### Windows (x64 Portable)
1. Download `LaternaMagica-v1.0.1-win64-portable.zip`.
2. Extract the archive anywhere (no installer required; user presets, LUTs & UI settings stay portable inside `user/`).
3. Launch `LaternaMagica.exe` (keep `spektrafilm-f64.exe`, `spektrafilm-cli.exe`, `data/`, and the bundled `.dll` files in the same folder).

### Android (`arm64-v8a`, Android 10+)
1. Download `LaternaMagica-v1.0.1-android-arm64.apk` onto your phone (tested on Samsung Galaxy S24).
2. Install the APK (enable *"Install unknown apps"* for your browser/file manager if prompted).
3. Exported full-resolution photos are saved directly to `Pictures/LaternaMagica/` with embedded ICC profiles.

### Verify Checksums
```powershell
Get-FileHash LaternaMagica-v1.0.1-win64-portable.zip, LaternaMagica-v1.0.1-android-arm64.apk -Algorithm SHA256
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
powershell.exe -ExecutionPolicy Bypass -File .\scripts\package_windows.ps1 -Version 1.0.1
```
Outputs `dist\LaternaMagica-win64\LaternaMagica.exe` and `dist\LaternaMagica-v1.0.1-win64-portable.zip`.

### Android `arm64-v8a` APK Build
```powershell
powershell.exe -ExecutionPolicy Bypass -File .\scripts\build_android.ps1 -Version 1.0.1
```
Outputs `dist\LaternaMagica-v1.0.1-android-arm64.apk` (uses `assembleRelease` automatically when release signing properties or `LATERNA_KEYSTORE_PATH` are configured; pass `-DebugBuild` for local debug builds).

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
