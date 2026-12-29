# Changelog

All notable changes to **Laterna Magica** are documented in this file.

## [Unreleased]

### Added
- **Video Processing Pipeline (`spektrafilm-video` + CLI):** Clip-based rendering through the existing spectral/LUT/optics `StudioEngine`, FFmpeg-CLI probing and 16-bit raw-frame decode/encode with optional audio stream copy, frame-exact in/out trimming, clip-locked auto exposure, temporal Film Breath, Gate Weave, animated Film Damage, and per-frame spectral grain seeding. Adds `video-probe` and `render-video` CLI commands, end-to-end FFmpeg tests, and `docs/VIDEO_PIPELINE.md` (GUI/Android integration pending).
- **Physical Grain Seed (`GrainParams.seed`):** Backwards-compatible per-frame grain seed (default `0` preserves the existing still-photo pattern) shared by the CPU reference path and the existing WGSL/CUDA grain kernels.
- **Prepared Video Sessions & Look Cache (`PreparedVideoSession` / `PreparedStudioRender`):** Session-scoped cache for FFmpeg tools, probe/timeline metadata, clip AE lock, parsed profiles, user LUTs and the calibrated spectral film pipeline. `render_video_file` is now a thin wrapper around the session, per-frame work only updates grain seed / temporal state, and parity tests cover CPU, GPU, LUT, grain-saturation and locked-AE paths. Adds `PreparedVideoSession::render_source_frame` for previews with clip-locked AE and `scripts/benchmark_video.ps1` for repeatable resolution × fps × backend benchmarks.
- **Phase B Cinema Film Science:** Adds opt-in linear-light film shutter integration across neighbouring frames (`film_shutter.angle_deg`, 0–360°), transport-aware Film Damage lifetimes (persistent film-strip scratches with independent short-lived gate dust/hairs) and a virtual DI direct negative scan (`StudioRecipe.direct_negative_scan`) with spectral neutral scanner balance, alongside the existing bundled cinema negative → 2383/2393/2302 print-film path and enlarger printer-timing controls. Includes shutter weight/linearity tests, transport persistence tests, cinema print/direct-scan positivity/neutrality tests and integration coverage in the video session pipeline.

## [1.0.1] - 2026-12-28

### Added
- **Physical & Chemical Double Exposure (`Double` / `Doppel` tab, Windows & Android):** Three physically modeled analog double-exposure modes — **In-Camera Emulsion**, **Negative Sandwich** (Beer-Lambert stacked densities & extra orange-mask base attenuation), and **Paper Split-Print** (linear enlarger irradiance sum) — featuring Schwarzschild reciprocity failure (LIRF) with channel shift, non-commutative intermittency & Clayden latent-image effects, uniform pre-flash fog, Redscale inverted emulsion, 10 spectral color gels, Splitzer masks, full 90-stock Film 2 selection in darkroom modes, 8 curated presets, zero-seam tiled full-resolution export, `--second-exposure` support in CLI / `spektrafilm-f64` / MCP, and +87 localized keys across DE/EN/FR/ES/IT (944 total keys).
- **Hybrid Analog Reference Look Match (`Match` tab, Windows & Android):** Offline blind analysis of reference photographs (exposure- and scene-area-invariant color/tint, frame-normalized ESF softness, grain, and radial halation), cached natural-gamut `v2` profile bank matching with Top-3 `hanatos2025` re-evaluation, pointwise OKLab residual grade, plus CLI `match-reference` and MCP `match_analog_reference`.
- **Android Lumix S9 `.cube` LUT Export & Asset Sync:** In-app V-Log/sRGB/Adobe RGB 17³/33³ `.cube` LUT export dialog via SAF, and bumped asset sync marker (`v1.0.1`) so in-place Android upgrades from `v1.0.0` automatically re-extract synced data.

### Fixed
- **GPU Beer-Lambert `NaN` Sanitization:** Guarded `base_density[wl]` and `print_illuminant[wl]` finiteness when scaling extra negative base layers in `print_and_scan_from_density`, eliminating solid-whiteout renders on `wgpu` in Negative Sandwich mode.
- **CI & GPU Limits:** Guarded the `wgpu` 1024-thread workgroup limit and fixed Android CI `sdkmanager` discovery.

## [1.0.0] - 2026-12-26

### Added
- **Multilingual UI (5 Languages):** Full localization in **German (`de`), English (`en`), French (`fr`), Spanish (`es`), and Italian (`it`)** across both Windows (`egui 0.31`) and Android (Jetpack Compose) from shared `data/i18n/*.json` catalogs, with automatic OS language detection (`Auto (System)`, fallback `en`) and live switching in `Setup`.
- **Stylized 2D App Icons:** Minimalist flat-2D geometric Laterna Magica launcher & window icons embedded in Windows (`LaternaMagica.exe` + runtime titlebar) and Android (Adaptive Icon + 5 density mipmaps).
- **90 Bundled Film & Paper Profiles:** 31 core Spektrafilm stocks + 59 Negs/Fotufilm profiles (including `[APPROX]` stocks such as CineStill & LomoChrome), automatic positive direct-scan for slide films, and additive neutral print filters.
- **12 Physical Film Formats (`8mm`–`8×10"`):** Authentic optical and emulsion-grain scaling from Regular 8 and Super 8 to Large Format `8×10"`.
- **Vintage Optics & Analog Defects:** Swirly/Vintage Bokeh (Helios 44-2, Petzval, Trioplan, Anamorphic 2×, Fast 50mm f/1.1) with interactive focus picking & external depth maps, 7-tap spectral Chromatic Aberration + LoCA, 4 real camera diffusion filters, pre-film Light Leaks, and post-film per-photo randomized Scratches, Dust & Hair fibers.
- **Photo Paper Frames & Instant Film:** Physical measured paper-white borders, gallery baryta frames, and Polaroid 600 / SX-70 & Instax Mini / Square / Wide formats at 100% native photo resolution.
- **Unified Smoked-Glass Darkroom UI:** Floating semi-transparent smoked-glass interface (shadow-free by default, all display options configurable in `Setup`), collapsible inspector, 60-step Undo/Redo, and 16 curated starter looks.
- **100% Original-Resolution Tiled Export & Lumix S9 LUT Pipeline:** Adobe RGB (1998) default + sRGB with embedded ICC profiles, hardened CPU-only tiled `spektrafilm-f64.exe` reference exporter on Windows, `Pictures/LaternaMagica` gallery export on Android, `.cube`/`.vlt` LUT import & 33³ Lumix S9 `.cube` export, plus CLI & MCP server.
- **Release Infrastructure:** Signed Android `arm64-v8a` release APK pipeline, portable Windows x64 ZIP packaging, `SHA256SUMS.txt`, and non-clobbering GitHub Actions workflow.
