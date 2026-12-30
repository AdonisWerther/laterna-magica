//! Video Magica - a standalone, portable Windows video film lab built on the
//! Laterna Magica crates (`spektrafilm-video`, `spektrafilm-studio`,
//! `spektrafilm-gui`).
//!
//! The crate ships two binaries in one executable:
//! * the egui desktop app (`VideoMagica.exe`), focused exclusively on video
//!   clips, film looks, temporal effects, analog video and export;
//! * headless verification and export entry points (`--self-test`,
//!   `--export`) that exercise the exact same bundled runtime as the GUI.

pub mod app;
pub mod cli;
pub mod payload;
