<p align="center">
  <img src="https://raw.githubusercontent.com/AdonisWerther/laterna-magica/v1.2.0/docs/laterna-magica-banner.png" width="100%" alt="Laterna Magica v1.2.0 Banner" />
</p>

# Laterna Magica v1.2.0

Major cross-platform release bringing the **Tauri v2 Rainbow Smoked-Glass UI**, **100 MP pipeline**, **Display P3 color management**, **DirectML / CoreML AI Depth Bokeh**, **universal photo/video/LUT export**, **unified Photo + VHS-Phys video processing**, **full physical/chemical enthusiast controls**, **Prism-Rainbow icons**, and **macOS Apple Silicon + Android v1.2.0 parity**!

## Gallery Preview

| Startscreen (31k-Particle 3D Hero) | Film & Emulsion (`CineStill 800T` Split-Wipe) |
| :---: | :---: |
| <img src="https://raw.githubusercontent.com/AdonisWerther/laterna-magica/v1.2.0/docs/screenshots/01-startscreen-3d-hero.png" width="100%" alt="3D Particle Startscreen" /> | <img src="https://raw.githubusercontent.com/AdonisWerther/laterna-magica/v1.2.0/docs/screenshots/02-workspace-film-emulsion.jpg" width="100%" alt="Film & Emulsion Workspace" /> |
| Optics, AI Depth & Spectral CA (9 Sliders) | AgX Grain, Halation & PSF Diffusion |
| <img src="https://raw.githubusercontent.com/AdonisWerther/laterna-magica/v1.2.0/docs/screenshots/03-optics-bokeh-ca.jpg" width="100%" alt="Optics, AI Depth and Spectral CA" /> | <img src="https://raw.githubusercontent.com/AdonisWerther/laterna-magica/v1.2.0/docs/screenshots/04-grain-halation-psf.jpg" width="100%" alt="Grain, Halation and PSF Filter" /> |
| Live-Preview Scanner & 14 Light Leaks | Polaroid 600 Frame & Analog Carriers |
| <img src="https://raw.githubusercontent.com/AdonisWerther/laterna-magica/v1.2.0/docs/screenshots/05-scan-defects-grids.jpg" width="100%" alt="Scanner and Light Leak Preview Grids" /> | <img src="https://raw.githubusercontent.com/AdonisWerther/laterna-magica/v1.2.0/docs/screenshots/06-frame-polaroid.jpg" width="100%" alt="Polaroid 600 Frame" /> |

## Included Downloads

| File | Platform | Notes |
| --- | --- | --- |
| `LaternaMagica-v1.2.0-win64-portable.zip` | Windows 10/11 (x64) | Portable Tauri v2 bundle — extract and run `LaternaMagica.exe` (includes `WebView2Loader.dll`, `spektrafilm-f64.exe`, `spektrafilm-cli.exe`, ONNX Runtime + DirectML DLLs, BtbN FFmpeg n9.1 GPL shared, 90 profiles, 5 languages, 3 ICC profiles, and all license files) |
| `LaternaMagica-v1.2.0-macos-arm64.dmg` | macOS 13+ (Apple Silicon) | Ad-hoc signed `.app` bundle built on `macos-14` CI (`spektrafilm-cli`, `spektrafilm-f64`, CoreML ONNX Runtime best-effort staged, Prism-Rainbow `.icns`) |
| `LaternaMagica-v1.2.0-android-arm64.apk` | Android 10+ (`arm64-v8a`) | Release-signed APK (`versionCode 120`, `versionName 1.2.0`) — exports full original resolution to `Pictures/LaternaMagica/` |
| `SHA256SUMS.txt` | All | SHA-256 checksums for all three release packages |

> **macOS Gatekeeper note:** The macOS `.dmg` is ad-hoc signed without paid Apple notarization. After dragging **Laterna Magica.app** into `/Applications`, run once:
> ```bash
> xattr -cr "/Applications/Laterna Magica.app"
> ```
> Install `brew install ffmpeg` optionally for video pipeline, `AVIF`, and `JXL` export.
>
> **Android upgrade note:** Signed with the same release certificate as `v1.0.0` / `v1.0.1`, so `LaternaMagica-v1.2.0-android-arm64.apk` upgrades cleanly in place (`AssetSync` marker bumped to `v1.2.0`).

## Key Highlights

- **Tauri v2 Rainbow Smoked-Glass UI (Desktop):** 3-layer frosted glass workspace with 9 distinct rainbow-coded accordion modules, glowing live RGB histogram, ambient blurred backdrop, rotating **31k-particle 3D Prism-Rainbow hero startscreen** (`Laterna` / `Rolleiflex`, `Dither` / `ASCII`, cursor gravity physics), scrollable 3-column live-preview thumbnail grids, and `egui 0.31` fallback preserved.
- **Full Physical & Chemical Enthusiast Controls:** Separated **`Depth Map (AI & External)`** and **`Chromatic Aberration (Spectral CA)`** panels (all 9 lateral dispersion, axial LoCA & optical-center sliders restored), plus full controls across Film, Darkroom, DIR couplers, Halation/PSF, Grain, Double Exposure, Match, Video/VHS, Frames, Export, and LUT modules.
- **100 MP Agnostic Pipeline & Display P3:** 33 RAW extensions + WebP, AVIF, HEIC/HEIF *(import only)*, JXL, OpenEXR, PSD, JP2, DPX, HDR, BMP, GIF, QOI, TGA, and PNM; CIE 1931 D65 `Display P3` (`DisplayP3-v4.icc`), `Adobe RGB (1998)`, and `sRGB`; 11 photo export formats (9 offline Rust-native on Android + AVIF/JXL on desktop) and 9 video codecs with hardware encoder probing (`NVENC` / `VideoToolbox` / `AMF` / `QSV`).
- **Automatic AI Depth Bokeh:** `Depth Anything V2 Small` FP16 ONNX via `ort` `load-dynamic` (DirectML GPU on Windows, CoreML on macOS, CUDA, CPU fallback) with translucent depth overlay and crop/rotation alignment.
- **DxO-Inspired FX & Universal 3D LUTs:** 14 spectral light leaks (5 styles), 8 procedural textures, 7 pointwise darkroom tonings, `CreativeOptics`, 4 frame styles (`Classic`, `Negative Carrier`, `35mm Film Strip`, `Slide Mount`), 24 photographic/cinema aspect ratios (incl. Hasselblad `XPan`), and universal LUT baking/import across 6 formats (`.cube`, `.vlt`, `.3dl`, `.csp`, `.look`, `.clf`), 9 input spaces, 3 outputs, and `17³ / 33³ / 65³`.
- **Android v1.2.0 Parity:** New Prism-Rainbow adaptive/round launcher icons, Rainbow-coded tab accents, ambient photo backdrop, live 64-bin RGB histogram, `Display P3`, 9 offline export formats, universal LUT export dialog, Creative Optics, UV/IR filters, Direct Negative Scan, 7 Tonings, 5 Light Leak styles, 8 Textures, VHS-Phys & `ntsc-rs` + CRT for photos, 4 frame styles, 24 aspect ratios, and 90° rotation.
- **GPU Compute & 5-Language i18n:** Fused 2D WGSL `pre_film_spatial.wgsl` + `BufferPool`, `GpuBackendPreference`, and **1,743 aligned keys** across DE / EN / FR / ES / IT.

## Credits & Licenses

Built upon [andreavolpato/spektrafilm](https://github.com/andreavolpato/spektrafilm) (GPL-3.0 / CC BY-SA 4.0), [turbasvin/spektrafilm-rs](https://github.com/turbasvin/spektrafilm-rs) (GPL-3.0), [noahhaasis/negs](https://github.com/noahhaasis/negs) (CC BY-SA 4.0), Johannes Hanatos's `hanatos2025` spectral LUTs, [ntsc-rs](https://github.com/ntsc-rs/ntsc-rs) (MIT OR ISC OR Apache-2.0), [vhs-phys](https://github.com/allthemalware/vhs-phys) (PolyForm Noncommercial 1.0.0), [Depth Anything V2 Small](https://github.com/DepthAnything/Depth-Anything-V2) (Apache-2.0), `DisplayP3-v4.icc` (CC0 1.0), and BtbN FFmpeg `n9.1` GPLv3.

- **Source Code:** GNU GPL-3.0
- **Bundled Film/Paper Profiles & Spectral LUTs:** CC BY-SA 4.0
- **Bundled `vhs-phys` dependency:** PolyForm Noncommercial License 1.0.0
