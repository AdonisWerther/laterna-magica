//! Universal 3D LUT parsing, tetrahedral interpolation, and multi-format export (`.cube`, `.vlt`, `.3dl`, `.csp`, `.look`, `.clf`).

pub mod clf;
pub mod csp;
pub mod cube;
pub mod dl3;
pub mod interp;
pub mod look;
pub mod lumix_export;
pub mod vlt;

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use spektrafilm_math::image::ImageBuf;

pub use lumix_export::{sanitize_lumix_filename, write_lumix_cube};

/// Supported 3D LUT file formats for import and export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LutFileFormat {
    #[default]
    Cube,
    Vlt,
    Dl3,
    Csp,
    Look,
    Clf,
}

impl LutFileFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Cube => "cube",
            Self::Vlt => "vlt",
            Self::Dl3 => "3dl",
            Self::Csp => "csp",
            Self::Look => "look",
            Self::Clf => "clf",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.trim().to_ascii_lowercase().as_str() {
            "cube" => Some(Self::Cube),
            "vlt" => Some(Self::Vlt),
            "3dl" | "dl3" => Some(Self::Dl3),
            "csp" => Some(Self::Csp),
            "look" => Some(Self::Look),
            "clf" => Some(Self::Clf),
            _ => None,
        }
    }
}

/// Input/output color space expected by an imported or exported LUT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LutColorSpace {
    #[default]
    Srgb,
    AdobeRgb,
    DisplayP3,
    VLog,
    SLog3,
    CLog3,
    NLog,
    FLog2,
    AppleLog,
}

impl LutColorSpace {
    pub fn lumix_photostyle_tag(self) -> &'static str {
        match self {
            Self::VLog => "VLOG",
            _ => "STD",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Srgb => "sRGB / Rec.709",
            Self::AdobeRgb => "Adobe RGB (1998)",
            Self::DisplayP3 => "Display P3",
            Self::VLog => "Panasonic V-Log",
            Self::SLog3 => "Sony S-Log3",
            Self::CLog3 => "Canon C-Log3",
            Self::NLog => "Nikon N-Log",
            Self::FLog2 => "Fujifilm F-Log2",
            Self::AppleLog => "Apple Log",
        }
    }
}

/// Vendor `#LUMIXPHOTOSTYLE` tag parsed from Lumix `.cube` headers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LumixPhotoStyle {
    VLog,
    Standard,
    Flat,
    Custom(String),
}

impl LumixPhotoStyle {
    pub fn from_tag(tag: &str) -> Self {
        match tag.trim().to_ascii_uppercase().as_str() {
            "VLOG" | "V-LOG" => Self::VLog,
            "STD" | "STANDARD" => Self::Standard,
            "FLAT" => Self::Flat,
            other => Self::Custom(other.to_string()),
        }
    }
}

/// 3D (or 1D) lookup table in Adobe `.cube` red-fastest order: `idx = r + size * (g + size * b)`.
#[derive(Debug, Clone)]
pub struct Lut3D {
    pub title: Option<String>,
    pub size: usize,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    pub photostyle: Option<LumixPhotoStyle>,
    /// 3D table (`size^3` entries) when `is_1d == false`, or 1D table (`size` entries) when `is_1d == true`.
    pub table: Vec<[f32; 3]>,
    pub is_1d: bool,
}

impl Lut3D {
    /// Construct an identity 3D LUT of `size` points per axis.
    pub fn identity(size: usize) -> Self {
        let size = size.max(2);
        let mut table = Vec::with_capacity(size * size * size);
        let denom = (size - 1) as f32;
        for b in 0..size {
            for g in 0..size {
                for r in 0..size {
                    table.push([r as f32 / denom, g as f32 / denom, b as f32 / denom]);
                }
            }
        }
        Self {
            title: None,
            size,
            domain_min: [0.0, 0.0, 0.0],
            domain_max: [1.0, 1.0, 1.0],
            photostyle: None,
            table,
            is_1d: false,
        }
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn from_cube_str(text: &str) -> Result<Self> {
        cube::parse_cube_str(text)
    }

    pub fn from_vlt_str(text: &str) -> Result<Self> {
        vlt::parse_vlt_str(text)
    }

    /// Load a `.cube`, `.vlt`, `.3dl`, `.csp`, `.look`, or `.clf` LUT file based on extension (with content fallback).
    pub fn from_file(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read LUT file {}", path.display()))?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        match ext.as_deref() {
            Some("vlt") => Self::from_vlt_str(&text)
                .with_context(|| format!("failed to parse .vlt LUT {}", path.display())),
            Some("cube") => Self::from_cube_str(&text)
                .with_context(|| format!("failed to parse .cube LUT {}", path.display())),
            Some("3dl") => dl3::parse_3dl_str(&text)
                .with_context(|| format!("failed to parse .3dl LUT {}", path.display())),
            Some("csp") => csp::parse_csp_str(&text)
                .with_context(|| format!("failed to parse .csp LUT {}", path.display())),
            Some("look") => look::parse_look_str(&text)
                .with_context(|| format!("failed to parse .look LUT {}", path.display())),
            Some("clf") => clf::parse_clf_str(&text)
                .with_context(|| format!("failed to parse .clf LUT {}", path.display())),
            _ => {
                let head = text.trim_start_matches('\u{feff}');
                if head.starts_with("VLT") {
                    Self::from_vlt_str(&text)
                } else if head.starts_with("CSPLUTV100") {
                    csp::parse_csp_str(&text)
                } else if head.contains("<LUT3D") {
                    clf::parse_clf_str(&text)
                } else if head.contains("<look") {
                    look::parse_look_str(&text)
                } else {
                    Self::from_cube_str(&text)
                }
            }
        }
    }

    /// Write this 3D LUT in any supported format.
    pub fn write_to_file(
        &self,
        path: &Path,
        format: LutFileFormat,
        photostyle_tag: Option<&str>,
    ) -> Result<()> {
        match format {
            LutFileFormat::Cube => write_lumix_cube(self, photostyle_tag, path),
            LutFileFormat::Vlt => vlt::write_vlt(self, path),
            LutFileFormat::Dl3 => dl3::write_3dl(self, path),
            LutFileFormat::Csp => csp::write_csp(self, path),
            LutFileFormat::Look => look::write_look(self, path),
            LutFileFormat::Clf => clf::write_clf(self, path),
        }
    }

    /// Infer the most likely color space from the Lumix photostyle header (defaults to sRGB).
    pub fn detected_color_space(&self) -> LutColorSpace {
        match self.photostyle {
            Some(LumixPhotoStyle::VLog) => LutColorSpace::VLog,
            _ => LutColorSpace::Srgb,
        }
    }

    /// Sample this LUT at `rgb` using tetrahedral 3D interpolation (or linear 1D interpolation for 1D LUTs).
    #[inline]
    pub fn sample_tetrahedral(&self, rgb: [f32; 3]) -> [f32; 3] {
        if self.is_1d {
            interp::sample_1d(self, rgb)
        } else {
            interp::sample_tetrahedral_3d(self, rgb)
        }
    }

    /// Apply this LUT to an already-encoded `ImageBuf` with blend `strength` in `[0.0, 1.0]`.
    pub fn apply_encoded_image(&self, img: &ImageBuf, strength: f32) -> ImageBuf {
        interp::apply_encoded_image(self, img, strength)
    }

    /// Validate internal table dimensions.
    pub fn validate(&self) -> Result<()> {
        if self.size < 2 {
            bail!("LUT size must be >= 2, got {}", self.size);
        }
        let expected = if self.is_1d {
            self.size
        } else {
            self.size
                .checked_mul(self.size)
                .and_then(|v| v.checked_mul(self.size))
                .ok_or_else(|| anyhow::anyhow!("LUT size overflow: {}", self.size))?
        };
        if self.table.len() != expected {
            bail!(
                "LUT entry count mismatch: expected {expected} entries for size {}, got {}",
                self.size,
                self.table.len()
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod universal_tests {
    use super::*;

    #[test]
    fn roundtrip_all_universal_lut_formats() {
        let mut lut = Lut3D::identity(5).with_title("Laterna Test");
        // Apply non-symmetric tint so red/blue ordering bugs are immediately caught!
        for px in &mut lut.table {
            px[0] = (px[0] * 0.85 + 0.05).clamp(0.0, 1.0);
            px[1] = (px[1] * 0.92 + 0.02).clamp(0.0, 1.0);
            px[2] = (px[2] * 0.70 + 0.12).clamp(0.0, 1.0);
        }
        let dir = std::env::temp_dir().join(format!("lm_lut_rt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for fmt in [
            LutFileFormat::Cube,
            LutFileFormat::Vlt,
            LutFileFormat::Dl3,
            LutFileFormat::Csp,
            LutFileFormat::Look,
            LutFileFormat::Clf,
        ] {
            let p = dir.join(format!("test.{}", fmt.extension()));
            lut.write_to_file(&p, fmt, Some("VLOG")).unwrap();
            let parsed = Lut3D::from_file(&p).unwrap_or_else(|e| panic!("{fmt:?}: {e:#}"));
            assert_eq!(parsed.size, 5, "{fmt:?}");
            for i in 0..lut.table.len() {
                for c in 0..3 {
                    let diff = (parsed.table[i][c] - lut.table[i][c]).abs();
                    assert!(
                        diff < 0.002,
                        "{fmt:?} idx={i} ch={c}: got {} expected {} diff={diff}",
                        parsed.table[i][c],
                        lut.table[i][c]
                    );
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
