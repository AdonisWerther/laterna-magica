# Laterna Magica v1.0.0

First public release of **Laterna Magica** — a standalone spectral analog film darkroom, vintage optics, photo paper frame, and Lumix LUT studio for **Windows (x64)** and **Android (`arm64-v8a`)**.

## Highlights

- **Multilingual (DE / EN / FR / ES / IT):** Automatically follows your operating system language (fallback: English) and switches live in the **Setup** tab on both Windows and Android.
- **90 Spectral Film & Paper Profiles:** Kodak Portra, Gold, Ektar, Vision3, Double-X; Fujifilm Provia, Velvia, Pro 400H, Superia, Eterna; Ilford B&W stocks; CineStill / LomoChrome (`[APPROX]`); plus real photo print papers. Slide films automatically scan directly as positives.
- **12 Physical Film Formats (`8mm` to `8×10"`):** Physically scales silver-halide grain, dye-cloud softness, emulsion scatter, halation, and optics across Regular 8, Super 8, 16mm, Super 16, Half-Frame, Super 35, 35mm, 6×6, 6×7, 6×9, 4×5", and 8×10".
- **Vintage Optics & Analog Imperfections:** Swirly/Vintage Bokeh (Helios 44-2, Petzval, Trioplan soap-bubble, Anamorphic 2×, Fast 50mm f/1.1) with interactive focus picking & external depth maps, 7-tap spectral Chromatic Aberration + LoCA, 4 real diffusion filters, pre-film Light Leaks, and post-film per-photo randomized Scratches, Dust & Hair fibers.
- **Photo Paper Frames & Instant Film:** Polaroid 600 / SX-70, Instax Mini / Square / Wide, and classic darkroom baryta borders at 100% native photo resolution.
- **100% Original Resolution & Color Management:** Zero downscaling, **Adobe RGB (1998)** default + **sRGB** with embedded ICC profiles, tiled `f64` CPU reference export (`spektrafilm-f64.exe`) on Windows, and full-res `Pictures/LaternaMagica/` export on Android.
- **Lumix S9 / LUMIX Lab Workflow:** Import `.cube` / `.vlt` LUTs and bake 33³ `.cube` Real-Time LUTs for Lumix cameras.
- **Unified Smoked-Glass Darkroom UI & Stylized 2D App Icons:** Translucent floating smoked-glass interface over a full-bleed canvas on both Windows and Android with matching minimalist 2D Laterna Magica icons.

## Included Downloads

| File | Platform | Notes |
| --- | --- | --- |
| `LaternaMagica-v1.0.0-win64-portable.zip` | Windows 10/11 (x64) | Portable bundle — extract and run `LaternaMagica.exe` (includes `spektrafilm-f64.exe`, `spektrafilm-cli.exe`, 90 profiles, 5 languages, and all license files) |
| `LaternaMagica-v1.0.0-android-arm64.apk` | Android 10+ (`arm64-v8a`) | Release-signed APK — exports 100% original resolution to `Pictures/LaternaMagica/` |
| `SHA256SUMS.txt` | All | SHA-256 checksums for release integrity verification |

> **Upgrade note for early Android test builds:** Because `v1.0.0` is the first release-signed APK, uninstall any earlier debug test build before installing `LaternaMagica-v1.0.0-android-arm64.apk`. Future `v1.x` releases will update cleanly in place.

## Credits & Licenses

Built upon [andreavolpato/spektrafilm](https://github.com/andreavolpato/spektrafilm) (GPL-3.0 / CC BY-SA 4.0), [turbasvin/spektrafilm-rs](https://github.com/turbasvin/spektrafilm-rs) (GPL-3.0), [noahhaasis/negs](https://github.com/noahhaasis/negs) (CC BY-SA 4.0), and Johannes Hanatos's `hanatos2025` spectral LUTs. Software licensed under **GNU GPL-3.0**; bundled film/paper profiles and spectral LUTs licensed under **CC BY-SA 4.0**.
