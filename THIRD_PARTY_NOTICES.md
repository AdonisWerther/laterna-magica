# Third-Party Notices

Laterna Magica is licensed under GNU GPL-3.0. The following third-party
components are linked into or redistributed with the Laterna Magica source and
binaries. Their own license terms apply to those components.

## ntsc-rs (crate `crates/ntscrs`, package `ntsc-rs` 0.1.2)

- **Project:** https://github.com/ntsc-rs/ntsc-rs
- **Pinned revision:** `3b31af98cfd5bbb93f1030d812ede1dc5a4edaf7`
- **Copyright:** Copyright © valadaptive
- **License:** MIT OR ISC OR Apache-2.0 (at your option). The license texts are
  reproduced verbatim in `third_party/ntsc-rs/LICENSE-MIT`,
  `third_party/ntsc-rs/LICENSE-ISC`, and `third_party/ntsc-rs/LICENSE-APACHE-2.0`.
- **Usage:** `spektrafilm-video` uses `ntsc-rs` as the opt-in NTSC/VHS tape
  signal-processing stage in `src/analog_video.rs`. `ntsc-rs` itself is a Rust
  port inspired by ntscqt, ntsc and composite-video-simulator; see its README
  and upstream repository for the full attribution chain.
- **Modifications:** None to the upstream source. It is consumed as an
  unmodified git dependency pinned to the revision above; Laterna Magica only
  calls its public API and supplies settings.

## vhs-phys (crate `crates/vhsphys-core`, package `vhsphys-core` 0.1.0)

- **Project:** https://github.com/allthemalware/vhs-phys
- **Pinned revision:** `08ddc83ae0de9fd99165ec0d9353d55aeea2c728`
- **License:** PolyForm Noncommercial 1.0.0 (`LICENSE` in the upstream repo).
- **Usage:** `spektrafilm-video` links `vhsphys-core` as the opt-in physical
  analog-video backend (`src/vhs_phys.rs`); it is consumed unmodified as a
  pinned git dependency.

## FFmpeg (bundled runtime of Video Magica)

- **Project:** https://ffmpeg.org and
  https://github.com/BtbN/FFmpeg-Builds
- **Build:** `ffmpeg-n9.1-latest-win64-gpl-shared-9.1.zip`, reporting
  `ffmpeg version n9.1-69-g8cae55430e-20261230`; archive SHA-256
  `fe1c563f46a7b70ea428a94a35164771c4610ea6a58bec8777120e27ab8e3e50`.
- **License:** GPLv3; the upstream `LICENSE.txt` is shipped under
  `ffmpeg/LICENSE.txt` inside the runtime payload extracted by
  `VideoMagica.exe`.
- **Usage:** `crates/video-magica` embeds the unmodified `ffmpeg.exe`,
  `ffprobe.exe` and shared DLLs in its portable runtime payload and invokes
  them as external command-line tools for probing, decoding, encoding and
  audio stream copy.
