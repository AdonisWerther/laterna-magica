# Laterna Magica v1.0.1

Feature and stability update for **Laterna Magica** on **Windows (x64)** and **Android (`arm64-v8a`)**.

## Highlights

- **Physical & Chemical Double Exposure (`Double` / `Doppel` Tab):** True sensitometric and darkroom double exposures — no simple sRGB fade blends:
  - **In-Camera Emulsion:** Additive linear photon exposure with Schwarzschild reciprocity failure (LIRF) & channel shift, non-commutative intermittency & Clayden latent-image effects, uniform pre-flash fog, and Redscale inverted emulsion.
  - **Negative Sandwich:** Beer-Lambert stacked CMY densities (`D1 + D2`) with wavelength-accurate orange-mask base attenuation and optional Film 2 selection from all 90 bundled stocks.
  - **Paper Split-Print:** Linear enlarger paper irradiance sum across two separate negatives with enlarger exposure compensation.
  - Includes 10 spectral color gels, Splitzer masks, alignment/rotation/softness controls, 8 curated presets, zero-seam tiled full-resolution export, and `--second-exposure` support in CLI, `spektrafilm-f64.exe`, and MCP.
- **Hybrid Analog Reference Look Match (`Match` Tab):** Analyze an analog reference photo offline (exposure- and scene-area-invariant color/tint, ESF softness, grain, and radial halation), match the closest stock via the natural-gamut `v2` profile bank with Top-3 `hanatos2025` re-evaluation, and apply a pointwise OKLab residual grade (also available via CLI `match-reference` and MCP `match_analog_reference`).
- **Android Lumix S9 `.cube` LUT Export:** Export 17³ / 33³ `.cube` LUTs (V-Log, sRGB, or Adobe RGB) directly from Android via the system Save dialog (SAF).
- **Multilingual Parity (944 Keys):** Added 87 new localized keys across **German, English, French, Spanish, and Italian** on both Windows and Android.
- **Fixes & Hardening:** Fixed `wgpu` `NaN` poisoning during Beer-Lambert Negative Sandwich base-layer scaling, guarded the `wgpu` 1024-thread workgroup limit, fixed Android CI `sdkmanager` discovery, and bumped `AssetSync` marker (`v1.0.1`) for clean automatic data re-sync on Android upgrades.

## Included Downloads

| File | Platform | Notes |
| --- | --- | --- |
| `LaternaMagica-v1.0.1-win64-portable.zip` | Windows 10/11 (x64) | Portable bundle — extract and run `LaternaMagica.exe` (includes `spektrafilm-f64.exe`, `spektrafilm-cli.exe`, 90 profiles, 5 languages, and all license files) |
| `LaternaMagica-v1.0.1-android-arm64.apk` | Android 10+ (`arm64-v8a`) | Release-signed APK — exports 100% original resolution to `Pictures/LaternaMagica/` |
| `SHA256SUMS.txt` | All | SHA-256 checksums for release integrity verification |

> **Android upgrade note:** Signed with the same release key as `v1.0.0`, so `LaternaMagica-v1.0.1-android-arm64.apk` updates cleanly in place over `v1.0.0` (bundled i18n/data assets re-sync automatically).

## Credits & Licenses

Built upon [andreavolpato/spektrafilm](https://github.com/andreavolpato/spektrafilm) (GPL-3.0 / CC BY-SA 4.0), [turbasvin/spektrafilm-rs](https://github.com/turbasvin/spektrafilm-rs) (GPL-3.0), [noahhaasis/negs](https://github.com/noahhaasis/negs) (CC BY-SA 4.0), and Johannes Hanatos's `hanatos2025` spectral LUTs. Software licensed under **GNU GPL-3.0**; bundled film/paper profiles and spectral LUTs licensed under **CC BY-SA 4.0**.
