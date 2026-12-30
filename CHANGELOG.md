# Changelog

All notable changes to **Laterna Magica** are documented in this file.

## [1.0.3] - 2026-12-30

### Added
- **Unified Media Pipeline (Photos & Videos Without Barriers):** Moved `analog_video` (`ntsc-rs` + CRT) and `vhs_phys` (`vhsphys-core`) from `spektrafilm-video` into `spektrafilm-studio` and onto `StudioRecipe.analog_video` so VHS-Phys & ntsc-rs + CRT work identically on still photos (live preview, 100% full-res GPU/CPU-f64/tiled/batch export, presets, Undo/Redo) and videos (with single-conversion `process_single` optimization, `lut_bake` isolation, and unified Open dialog / `Ctrl+O` / drag-and-drop).
- **Dynamic Pre-Film Video Light Leaks:** Added 5 temporal motion modes (`Static`, `DoorSealDrift`, `ReelPulse`, `FilmBurnFlash`, `LightPiping`) with continuous FBM cloud advection (`drift_offset`), speed/depth/phase controls (phase-scrubbable on still photos, frame-animated on video via `TemporalParams::prepare_recipe`), and 2 new presets (`cinema_door_drift`, `cinema_film_burn`).
- **Video Film Damage Polarity & Photo-Frame / Double-Exposure / Histogram Parity:** Added `Auto / Bright / Dark / Mixed` polarity pills and chromaticity slider to Video Film Damage, fixed `paper_frame` dimensions on video (`framed_dimensions` with even-dim padding for `yuv420p`), wired `second_exposure` and live RGB histogram into video preview/playback/export, and enabled Vintage Bokeh focus picking on video frames.
- **Unified Photo + Analog Video Windows App:** Merged the standalone *Video Magica* prototype into **Laterna Magica** (`LaternaMagica.exe`) and retired `crates/video-magica`, `packaging/video-magica/`, `scripts/package_video_magica.ps1`, and `docs/VIDEO_MAGICA.md`.
- **Interactive Video Transport Bar & Proxy Playback:** Added `crates/spektrafilm-gui/src/video_transport.rs` in both floating smoked-glass and classic docked layouts (trim-highlighted timeline scrub track, `|<`/`<`/`Play`/`Pause`/`>`/`>|`, `Set In`/`Set Out`, Loop, frame counter), backed by a dedicated serialized `laterna-video-playback` worker reusing `PreparedVideoSession::render_sequence` and in-place texture updates (`TextureHandle::set`).
- **Video Keyboard Shortcuts & Mode Switch:** Added `Space` (Play/Pause in Video mode without colliding with Photo hold-Original), `←`/`→` frame stepping, `I`/`O` trim markers, `Ctrl+O`/`Ctrl+E` for active media mode, plus a `Photo mode` button in the `Video` tab when a photo is loaded.
- **Darkroom DI Negative Direct Scan Toggle:** Exposed `direct_negative_scan` in the `Darkroom` tab for negative films (mutually exclusive with `scan_film`).
- **Writable Video Export Target & Bundled FFmpeg:** Video exports now default to `%USERPROFILE%\Videos\LaternaMagica` (falling back through `Documents\LaternaMagica`, `<exe_dir>\exports`, `%TEMP%\LaternaMagica-exports`) with localized fallback prompt for OS-protected destinations (e.g. Desktop). `scripts/package_windows.ps1` now bundles BtbN FFmpeg n9.1 GPL shared under `ffmpeg/` next to `LaternaMagica.exe` plus `THIRD_PARTY_NOTICES.md` and `third_party/ntsc-rs/`.
- **Video Processing Pipeline (`spektrafilm-video` + CLI):** Clip-based rendering through the existing spectral/LUT/optics `StudioEngine`, FFmpeg-CLI probing and 16-bit raw-frame decode/encode (`CREATE_NO_WINDOW` on Windows) with optional audio stream copy, frame-exact in/out trimming, clip-locked auto exposure, `PreparedStudioRender` + `ResidentChainCache` caching, Phase B cinema shutter / transport-aware Film Damage / DI direct scan, Phase C parallel encoder queue & NVENC (`h264_nvenc`/`hevc_nvenc`/`av1_nvenc`), and Phase D analog electronic video (`ntsc-rs` + CRT and physical `vhs-phys` for NTSC/PAL/PAL-60).
- **Physical Grain Seed (`GrainParams.seed`):** Backwards-compatible per-frame grain seed (default `0` preserves the existing still-photo pattern) shared by CPU and WGSL/CUDA kernels.
- **Localization & Version Bump:** Expanded synchronized 5-language catalogs (`data/i18n/{de,en,fr,es,it}.json`) to 1,115 aligned keys (incl. dynamic light leak modes/presets, unified open filter, film damage chromaticity/B&W notice, media mode switcher). Bumped workspace, Android (`versionCode = 103`), `AssetSync` marker (`v1.0.3`), packaging scripts, and CI defaults to `1.0.3`.

### Fixed
- **B&W Film Damage & Film Breath Color Bug:** Resolved actual `(film_is_positive, film_is_bw)` traits (including monochrome OKLab reference grades) in `StudioEngine::resolve_film_traits`, replacing hardcoded `film_is_bw = false` / `DefectPolarity::Bright` in `motion.rs` and neutralizing `FilmBreathSample.color_gain` on B&W stocks so monochrome films stay strictly neutral.
- **Unified Analog Video Tab Behavior:** Moved the Analog Video (`VHS-Phys` / `ntsc-rs + CRT`) card outside the video-only guard in `tabs/video.rs` and removed automatic `media_mode = MediaMode::Video` switching on tab click or recipe edits so photo workflows are never hijacked.
- **Video Undo/Redo Preview Refresh:** `StudioAppState::undo()` and `redo()` (and `reset_recipe_keep_export()`) now mark `video.preview_dirty` and `video.force_preview` when editing in `MediaMode::Video`.
- **Single-Process VHS-Phys Preview Window:** Decodes the 6-frame lookbehind/lookahead window (plus shutter neighbors) in one FFmpeg process without flashing console windows.
- **Manifest Warning Cleanup:** Removed unused `rust-version` from `[workspace.package]` in `Cargo.toml`.

### Removed
- Standalone `crates/video-magica`, `packaging/video-magica/`, `scripts/package_video_magica.ps1`, and `docs/VIDEO_MAGICA.md` (superseded by Laterna Magica v1.0.3).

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
