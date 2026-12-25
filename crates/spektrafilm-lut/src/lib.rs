//! Lumix-compatible `.cube` and `.vlt` 3D LUT parsing, tetrahedral interpolation, and S9 export.

pub mod cube;
pub mod interp;
pub mod lumix_export;
pub mod vlt;

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use spektrafilm_math::image::ImageBuf;

pub use lumix_export::{sanitize_lumix_filename, write_lumix_cube};

/// Input/output color space expected by an imported or exported LUT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LutColorSpace {
    #[default]
    Srgb,
    AdobeRgb,
    VLog,
}

impl LutColorSpace {
    pub fn lumix_photostyle_tag(self) -> &'static str {
        match self {
            Self::VLog => "VLOG",
            Self::Srgb => "STD",
            Self::AdobeRgb => "STD",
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

    /// Load a `.cube` or `.vlt` file based on extension (with content fallback).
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
            _ => {
                if text.trim_start_matches('\u{feff}').starts_with("VLT") {
                    Self::from_vlt_str(&text)
                } else {
                    Self::from_cube_str(&text)
                }
            }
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
