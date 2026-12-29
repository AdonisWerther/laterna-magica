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

## Other research-only references (not linked)

- **vhs-phys** (https://github.com/allthemalware/vhs-phys) is licensed under
  PolyForm Noncommercial 1.0.0 and is deliberately **not** included or linked in
  Laterna Magica; it was reviewed only as a physics reference.
