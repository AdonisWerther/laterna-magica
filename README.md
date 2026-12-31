<p align="center">
  <img src="docs/laterna-magica-banner.png" width="100%" alt="Laterna Magica — Spectral Analog Film Darkroom, AI Depth Optics, VHS-Phys & 3D LUTs" />
</p>

<p align="center">
  <a href="https://github.com/AdonisWerther/laterna-magica/releases/latest"><img src="https://img.shields.io/badge/Release-v1.2.0-f58c38?style=for-the-badge" alt="Release v1.2.0" /></a>
  <img src="https://img.shields.io/badge/Platforms-Windows%20x64%20%7C%20macOS%20arm64%20%7C%20Android%20arm64-2cc6ee?style=for-the-badge" alt="Platforms" />
  <img src="https://img.shields.io/badge/License-GPL--3.0-2ecc98?style=for-the-badge" alt="License GPL-3.0" />
  <img src="https://img.shields.io/badge/Profiles-90%20Spectral%20Stocks-f05858?style=for-the-badge" alt="90 Spectral Stocks" />
  <img src="https://img.shields.io/badge/i18n-DE%20%C2%B7%20EN%20%C2%B7%20FR%20%C2%B7%20ES%20%C2%B7%20IT-a662f6?style=for-the-badge" alt="5 Languages" />
</p>

<p align="center">
  <strong>Spectral analog film darkroom, AI depth vintage optics, physical VHS/CRT processing &amp; universal 3D LUT studio.</strong><br />
  <em>100% original resolution up to 100&nbsp;MP &middot; Display&nbsp;P3, Adobe&nbsp;RGB&nbsp;(1998) &amp; sRGB with embedded ICC &middot; Built in Rust, wgpu &amp; Tauri&nbsp;v2</em>
</p>

<p align="center">
  <a href="#-showcase">Showcase</a> &middot;
  <a href="#-whats-in-v120">Features</a> &middot;
  <a href="#-downloads--installation">Downloads</a> &middot;
  <a href="#-building-from-source">Build</a> &middot;
  <a href="#-credits--licensing">Credits &amp; License</a>
</p>

---

## Showcase

**Laterna Magica v1.2.0** introduces an obsidian **Smoked-Glass + Prism-Rainbow UI** powered by Tauri&nbsp;v2 on desktop (with the classic `egui 0.31` fallback preserved) and Jetpack Compose on Android — complete with an ambient blurred photo backdrop, glowing live RGB histogram, 9 distinct rainbow-coded accordion modules, live-rendered preview grids, and a rotating **31k-particle 3D Prism-Rainbow startscreen**.

| **3D Particle Startscreen (`Laterna` / `Rolleiflex`)** | **Film & Emulsion + Live Split-Wipe (`CineStill 800T`)** |
| :---: | :---: |
| <img src="docs/screenshots/01-startscreen-3d-hero.png" alt="Laterna Magica 3D Particle Startscreen" width="100%" /> | <img src="docs/screenshots/02-workspace-film-emulsion.jpg" alt="Film & Emulsion Workspace with Live RGB Histogram and Film Tiles" width="100%" /> |
| **Vintage Optics, AI Depth & Full Spectral CA (9 Sliders)** | **AgX Grain, Halation & Camera Diffusion Filters (PSF)** |
| <img src="docs/screenshots/03-optics-bokeh-ca.jpg" alt="Optics, Helios 44-2 Bokeh, AI Depth and Spectral Chromatic Aberration" width="100%" /> | <img src="docs/screenshots/04-grain-halation-psf.jpg" alt="Grain, Halation and Black Pro-Mist Diffusion Filter" width="100%" /> |
| **Live-Preview Scanner & 14 Spectral Light Leaks Grids** | **Photo Paper Frames, Carriers & Polaroid 600** |
| <img src="docs/screenshots/05-scan-defects-grids.jpg" alt="Scanner and Light Leak Live Preview Thumbnail Grids" width="100%" /> | <img src="docs/screenshots/06-frame-polaroid.jpg" alt="Polaroid 600 Photo Paper Frame rendered live" width="100%" /> |

---

## What's in v1.2.0

Built on the spectral physics of [andreavolpato/spektrafilm](https://github.com/andreavolpato/spektrafilm), [turbasvin/spektrafilm-rs](https://github.com/turbasvin/spektrafilm-rs), and community film profiles from [noahhaasis/negs](https://github.com/noahhaasis/negs), Laterna Magica models real camera negatives, slide stocks, darkroom enlargers, vintage glass, lab scanners, and magnetic tape — designed for analog photography enthusiasts who want full physical & chemical control without artificial shortcuts.

### Spectral Film, Darkroom & Color Science
- **90 Bundled Spectral Film & Paper Profiles** — Kodak Portra / Gold / Ektar / Vision3 / Double-X, Fujifilm Provia / Velvia / Pro&nbsp;400H / Superia / Eterna, Ilford HP5 / Delta / FP4, CineStill & LomoChrome (`[APPROX]`), plus real Kodak Endura & Fujifilm Crystal Archive enlarger papers. Positive slide stocks scan directly without color inversion; cinema negatives support virtual DI direct negative scan (`direct_negative_scan`).
- **12 Physical Film Formats (`8mm` to `8×10"`)** — Scales AgX silver-halide grain area, dye-cloud softness, emulsion scatter, halation radius, and optics authentically from Regular&nbsp;8 / Super&nbsp;8 / 16mm / Super&nbsp;16 / Half-Frame / Super&nbsp;35 / 35mm up to 6×6, 6×7, 6×9, 4×5", and 8×10".
- **Full Enthusiast Controls** — Camera exposure meter (7 metering methods), Push/Pull gamma, enlarger illuminant & paper gradation, developer exhaustion, chemical DIR couplers, **7 pointwise darkroom tonings** (preserved in baked 3D LUTs), and **5 halation presets** with per-channel strength/radius/sigma physics.
- **Display P3, Adobe RGB (1998) & sRGB + ICC** — Internal linear `ITU-R BT.2020` pipeline with zero-seam 64-px-snapped tiled full-resolution export, embedded ICC profiles (incl. CC0 `DisplayP3-v4.icc`), and optional `f64` CPU reference export (`spektrafilm-f64`) on desktop.

### 100 MP Agnostic Media Pipeline & Universal Export
- **33 Camera RAW Extensions + Modern Formats** — Pure-Rust demosaicing and decoding for `.rw2`, `.dng`, `.arw`, `.srf`, `.sr2`, `.cr2`, `.cr3`, `.crw`, `.nef`, `.nrw`, `.orf`, `.ori`, `.raf`, `.pef`, `.ptx`, `.srw`, `.iiq`, `.3fr`, `.fff`, `.erf`, `.mef`, `.mrw`, `.rwl`, `.x3f`, `.gpr`, `.kdc`, `.dcr`, `.mos`, `.mdc`, `.bay`, `.cap`, `.raw`, `.ari`, plus WebP, AVIF, HEIC/HEIF *(import only)*, JPEG&nbsp;XL (`jxl-oxide`), OpenEXR, PSD, JP2, DPX, HDR, BMP, GIF, QOI, TGA, and PNM — verified against real 96&nbsp;MP Lumix&nbsp;S9 `.RW2` files with a Polaroid&nbsp;600 frame (`12880×8880` GPU render).
- **11 Photo Export Formats** — `JPEG`, `PNG 8-bit`, `PNG 16-bit`, `TIFF 8-bit`, `TIFF 16-bit`, `WebP`, `WebP Lossless`, `OpenEXR`, and `BMP` natively in Rust across **Windows, macOS & Android** — plus `AVIF` and `JXL` via FFmpeg on desktop.
- **9 Video Export Codecs with Hardware Encoding** — `H.264`, `H.265`, `AV1`, `ProRes 422 HQ`, `ProRes 4444`, `DNxHR`, `VP9 / WebM`, `GIF`, and `Animated WebP` with automatic hardware encoder probing (`NVENC`, `VideoToolbox`, `AMF`, `QSV`).

### Optics, AI Depth, DxO-Inspired FX & Frames
- **Vintage Bokeh & Automatic AI Depth** — **6 bokeh presets** (Helios&nbsp;44-2, Petzval&nbsp;85mm, Trioplan&nbsp;100mm soap-bubble, Anamorphic&nbsp;2×, Fast&nbsp;50mm f/1.1) with interactive click-to-focus, external depth maps, and **Depth Anything V2 Small** FP16 ONNX inference (`DirectML` GPU on Windows, `CoreML` on macOS, `CUDA`, or CPU fallback) with a translucent depth-map overlay.
- **Separated Spectral CA, Creative Optics & UV/IR** — Dedicated **`Depth Map (AI & External)`** and **`Chromatic Aberration (Spectral CA)`** panels (**5 CA presets** + all 9 lateral dispersion, axial LoCA & optical-center sliders), `CreativeOptics` (off-center vignette, Orton/Pro-Mist soft focus, blur vignette), and UV/IR cutoff filters.
- **Live-Preview Thumbnail Grids** — Scrollable 3-column live-rendered preview grids for **6 Scanner presets**, **14 Spectral Light Leaks** (5 styles: Classic Warm, White Overexposure, Sprocket Holes, Prism Spectrum, Soft Haze + 5 temporal motion modes for video), **5 Scratch/Dust presets** (32×32 spatial grid, per-photo randomized seeds), **8 procedural Textures** (B&W-safe water stains, chemical drag, creases, baryta fiber), and photo papers.
- **4 Analog Frame Styles & 24 Aspect Ratios** — `Classic`, `Negative Carrier`, `35mm Film Strip`, and `Slide Mount` alongside Polaroid&nbsp;600 & Instax Mini/Square/Wide frames, non-destructive 90° rotation, interactive drag-box crop, and real photography/cinema ratios incl. Hasselblad **XPan (`65:24`)**, `6×12`, `6×17`, `DIN A`, `Academy`, `Flat 1.85`, and `Scope 2.39`.

### Unified Photo + Video, Double Exposure, Match & Universal LUTs
- **Unified Photo + Video Analog Pipeline** — Drag photos or videos into the same studio. Apply **VHS-Phys** (`vhsphys-core`: **17 condition presets** across NTSC / PAL / PAL-60 + camera pickup tubes + TOML overrides) or **`ntsc-rs` + CRT** to **both still photos and video clips**, alongside clip trimming, shutter integration, Film Breath, Gate Weave, dynamic light leaks, and B&W-safe Film Damage (`Auto / Bright / Dark / Mixed`). See [docs/VIDEO_PIPELINE.md](docs/VIDEO_PIPELINE.md).
- **Physical & Chemical Double Exposure (`Double` tab)** — **In-Camera Emulsion** (Schwarzschild reciprocity failure, intermittency & Clayden effects, pre-flash fog, Redscale), **Negative Sandwich** (Beer-Lambert stacked densities & orange-mask base attenuation), and **Paper Split-Print** (linear enlarger irradiance sum) with 10 spectral color gels, Splitzer masks, full 90-stock Film&nbsp;2 selection, and 8 presets.
- **Hybrid Analog Reference Look Match (`Match` tab)** — Offline blind analysis of an analog reference photograph (exposure- and area-invariant color/tint, ESF softness, grain, halation), natural-gamut `v2` profile-bank matching with Top-3 `hanatos2025` re-evaluation, and pointwise OKLab residual grading.
- **Universal 3D LUT Pipeline (`LUT` tab)** — Import and bake **6 LUT formats** (`.cube`, `.vlt`, `.3dl`, `.csp`, `.look`, `.clf`), **9 input camera/log spaces** (`sRGB`, `Adobe RGB`, `Display P3`, `V-Log`, `S-Log3`, `C-Log3`, `N-Log`, `F-Log2`, `Apple Log`), **3 output spaces**, and sizes **`17³` / `33³` / `65³`** — fully compatible with Panasonic Lumix S9 Real-Time LUT, DaVinci Resolve, and other color-grading suites.
- **GPU Compute, 5 Languages & Automation** — Fused 2D WGSL compute shader `pre_film_spatial.wgsl` (`@workgroup_size(16, 16)`) + `BufferPool`, switchable `GpuBackendPreference` (`Auto` / `Vulkan` / `DX12` / `Metal` / `CPU`), **1,743 aligned i18n keys** across **DE / EN / FR / ES / IT**, **16 starter looks**, GitHub auto-updater, CLI (`spektrafilm-cli`), and `stdio` MCP server ([docs/MCP_AGENT_SETUP.md](docs/MCP_AGENT_SETUP.md)).

### Android v1.2.0 Parity Highlights
- New **Prism-Rainbow Adaptive Launcher Icon** (plus smooth circular round icon).
- **Rainbow-coded tabs**, translucent **Ambient Photo Backdrop**, **Live 64-bin RGB Histogram**, and `⟳` 90° rotation pill.
- **Display&nbsp;P3** support, **9 offline Rust-native photo export formats** (JPEG, PNG 8/16, TIFF 8/16, WebP, WebP Lossless, OpenEXR, BMP), and **universal 6-format / 9-space / 17³–65³ LUT export** via SAF.
- **Creative Optics**, **UV/IR Cut Filters**, **Direct Negative Scan**, **7 Darkroom Tonings**, **5 Light Leak styles**, **8 Textures**, **VHS-Phys & `ntsc-rs` + CRT** for still photos, **4 Frame Styles**, and **24 Aspect Ratios**.

---

## Downloads & Installation

Grab the latest binaries from the [Releases page](https://github.com/AdonisWerther/laterna-magica/releases/latest):

| Platform | Asset | Notes |
| --- | --- | --- |
| **Windows 10/11 (x64)** | `LaternaMagica-v1.2.0-win64-portable.zip` | Portable bundle — extract and run `LaternaMagica.exe` (includes `WebView2Loader.dll`, `spektrafilm-f64.exe`, `spektrafilm-cli.exe`, ONNX Runtime + DirectML DLLs, BtbN FFmpeg n9.1 GPL shared, 90 profiles, 5 languages, 3 ICC profiles, and licenses). |
| **macOS 13+ (Apple Silicon)** | `LaternaMagica-v1.2.0-macos-arm64.dmg` | Built on `macos-15` CI runner; includes `.app` bundle with `spektrafilm-cli`, `spektrafilm-f64`, CoreML ONNX Runtime *(best-effort staged)*, and Prism-Rainbow `.icns`. |
| **Android 10+ (`arm64-v8a`)** | `LaternaMagica-v1.2.0-android-arm64.apk` | Release-signed APK (`versionCode 120`) — updates cleanly in place over `v1.0.x` and exports full-resolution photos to `Pictures/LaternaMagica/`. |
| **Checksums** | `SHA256SUMS.txt` | SHA-256 digests for all three release packages. |

### Windows (x64 Portable)
1. Download and extract `LaternaMagica-v1.2.0-win64-portable.zip` anywhere (presets, LUTs & settings stay portable inside `user/`).
2. Run `LaternaMagica.exe` — keep the bundled `.dll` files, `data/`, `ffmpeg/`, `spektrafilm-cli.exe`, and `spektrafilm-f64.exe` in the same folder.

### macOS (Apple Silicon)
1. Open `LaternaMagica-v1.2.0-macos-arm64.dmg` and drag **Laterna Magica.app** into `/Applications`.
2. Because this release is **ad-hoc signed** (no paid Apple Developer notarization), remove the quarantine flag once before first launch:
   ```bash
   xattr -cr "/Applications/Laterna Magica.app"
   ```
3. *(Optional)* Install FFmpeg via Homebrew to enable video pipeline, `AVIF`, and `JXL` export:
   ```bash
   brew install ffmpeg
   ```

### Android (`arm64-v8a`)
1. Download `LaternaMagica-v1.2.0-android-arm64.apk` onto your device and allow *"Install unknown apps"* if prompted.
2. Signed with the same release certificate as `v1.0.0` / `v1.0.1` — installs cleanly over existing installations and auto-syncs updated assets (`AssetSync v1.2.0`).

### Verify Checksums
```powershell
Get-FileHash LaternaMagica-v1.2.0-win64-portable.zip, LaternaMagica-v1.2.0-macos-arm64.dmg, LaternaMagica-v1.2.0-android-arm64.apk -Algorithm SHA256
```
```bash
shasum -a 256 -c SHA256SUMS.txt
```

---

## Building From Source

### Prerequisites
- **Rust** stable (`>= 1.85`) with targets `x86_64-pc-windows-gnu` (or `msvc`) and `aarch64-linux-android`
- **Node.js 22** (for `ui-tauri` Vite + React 19 frontend)
- **Windows:** WinLibs MinGW-w64 (GNU target + `dlltool.exe` / `windres`)
- **macOS:** Xcode Command Line Tools (`macos-14` / Apple Silicon, macOS 13+ target)
- **Android:** Android SDK 35, NDK 27.3.13750724, JDK 17, Gradle 8.11.1

### Commands
```powershell
# Run full workspace tests (set SPEKTRAFILM_FFMPEG_DIR for video & AVIF/JXL round-trip tests)
$env:SPEKTRAFILM_FFMPEG_DIR = "$PWD\packaging\ffmpeg"
cargo test --workspace

# Windows portable package (default Tauri v2 UI; pass -Ui egui for egui 0.31 fallback)
Remove-Item Env:SPEKTRAFILM_FFMPEG_DIR -ErrorAction SilentlyContinue
powershell.exe -ExecutionPolicy Bypass -File .\scripts\package_windows.ps1 -Version 1.2.0

# Android arm64-v8a APK (uses assembleRelease when signing credentials exist, or pass -DebugBuild)
powershell.exe -ExecutionPolicy Bypass -File .\scripts\build_android.ps1 -Version 1.2.0
```
```bash
# macOS Apple Silicon .app & .dmg
chmod +x scripts/package_macos.sh
./scripts/package_macos.sh 1.2.0
```

---

## Credits & Licensing

Laterna Magica builds on remarkable open-source photography, color-science, and systems projects:

- **Spectral film & paper physics, profiles & architecture:** [andreavolpato/spektrafilm](https://github.com/andreavolpato/spektrafilm) by Andrea Volpato (GNU GPL-3.0 / CC BY-SA 4.0 data — `data/license/SPEKTRAFILM_LICENSE.txt`).
- **Rust GPU/CPU reference port:** [turbasvin/spektrafilm-rs](https://github.com/turbasvin/spektrafilm-rs) (GNU GPL-3.0).
- **Additional spectral film profiles (59 stocks):** [noahhaasis/negs](https://github.com/noahhaasis/negs) / Fotufilm by Noah Haasis (CC BY-SA 4.0 — `data/license/FOTUFILM_LICENSE.txt` & `data/license/NEGS_PROFILES_CHANGELOG.txt`).
- **Spectral upsampling LUTs (`hanatos2025_*`):** [Johannes Hanatos](https://github.com/hanatos) ([vkdt](https://github.com/hanatos/vkdt)).
- **NTSC/VHS signal processing (`ntsc-rs`):** [ntsc-rs/ntsc-rs](https://github.com/ntsc-rs/ntsc-rs) by valadaptive (MIT OR ISC OR Apache-2.0 — see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) & `third_party/ntsc-rs/`).
- **Physical VHS simulation (`vhs-phys`):** [allthemalware/vhs-phys](https://github.com/allthemalware/vhs-phys) (`vhsphys-core`, **PolyForm Noncommercial 1.0.0** — see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)).
- **Automatic AI Depth estimation:** [Depth Anything V2 Small](https://github.com/DepthAnything/Depth-Anything-V2) FP16 ONNX (Apache-2.0; downloaded locally into `user/models/` on first use, never bundled in git).
- **Display P3 ICC Profile:** `DisplayP3-v4.icc` (Compact-ICC-Profiles, CC0 1.0).
- **FFmpeg (Windows portable bundle):** [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds) `n9.1` GPLv3 Win64 shared (`ffmpeg/LICENSE.txt`).

### License
- **Laterna Magica Source Code:** GNU General Public License v3.0 ([LICENSE](LICENSE))
- **Bundled Film/Paper Profiles & Spectral LUTs:** Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0)
- **Bundled `vhs-phys` dependency:** PolyForm Noncommercial License 1.0.0 (non-commercial personal/project use)
