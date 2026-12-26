# Changelog

All notable changes to **Laterna Magica** are documented in this file.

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
