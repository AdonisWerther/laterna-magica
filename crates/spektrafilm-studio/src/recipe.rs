use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_lut::LutColorSpace;

pub const RECIPE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowMode {
    #[default]
    Spektrafilm,
    SpektrafilmPlusLut,
    LutPlusAnalogOptics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkingColorSpace {
    #[default]
    AdobeRgb,
    Srgb,
}

impl WorkingColorSpace {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::AdobeRgb => "Adobe RGB (1998)",
            Self::Srgb => "sRGB",
        }
    }

    pub fn icc_filename(self) -> &'static str {
        match self {
            Self::AdobeRgb => "AdobeCompat-v4.icc",
            Self::Srgb => "sRGB-v4.icc",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LutPlacement {
    PreFilm,
    #[default]
    PostFilm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    #[default]
    Jpeg,
    Png8,
    Png16,
    Tiff16,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png8 | Self::Png16 => "png",
            Self::Tiff16 => "tif",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExportBackend {
    #[default]
    GpuF32,
    CpuF64,
}

/// Optional optical softening and highlight headroom compression for sharp smartphone JPGs & AI art.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PreConditioningParams {
    /// Gaussian pre-softening sigma in pixels at working scale (0.0 = off, typical 0.3..1.5).
    pub softening_sigma: f32,
    /// Soft-knee highlight roll-off strength before film exposure (0.0 = off, 0.0..1.0).
    pub highlight_headroom: f32,
}

impl Default for PreConditioningParams {
    fn default() -> Self {
        Self {
            softening_sigma: 0.0,
            highlight_headroom: 0.0,
        }
    }
}

/// Additional grain styling (color vs monochrome grain balance inspired by lab scanners).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GrainStyleParams {
    /// Chrominance ratio of film grain: `0.0` = monochrome luminance grain, `1.0` = authentic full-color emulsion dye clouds.
    pub color_saturation: f32,
}

impl Default for GrainStyleParams {
    fn default() -> Self {
        Self {
            color_saturation: 1.0,
        }
    }
}

/// Physical scanner photonic light noise & shadow read noise simulation (post-scan stage).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScannerFxParams {
    /// Logical preset identifier (`"neutral"`, `"noritsu"`, `"frontier"`, `"flextight"`, `"flatbed"`, `"telecine"`, `"custom"`).
    pub preset_id: String,
    /// Photonic shot noise during scanning (`0.0..=1.0`, scales with sqrt(luminance)).
    pub light_noise_amount: f32,
    /// Scanner CCD/PMT dark/read noise visible in dense shadows (`0.0..=1.0`).
    pub shadow_noise_amount: f32,
    /// Color vs luminance share of scanner sensor noise (`0.0` = luma only, `1.0` = independent RGB).
    pub chroma_noise_ratio: f32,
    /// Deterministic RNG seed so preview and tiled full-res export match.
    pub seed: u64,
}

impl Default for ScannerFxParams {
    fn default() -> Self {
        Self {
            preset_id: "neutral".to_string(),
            light_noise_amount: 0.0,
            shadow_noise_amount: 0.0,
            chroma_noise_ratio: 0.3,
            seed: 1337,
        }
    }
}

/// Imported Lumix `.cube` / `.vlt` LUT stage configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LutStageParams {
    /// Logical ID inside `UserStore::luts` (portable across Windows, CLI/MCP, and Android).
    pub lut_id: Option<String>,
    /// Human-readable display name for UI/diagnostics.
    pub lut_name: Option<String>,
    /// Blend strength in `[0.0, 1.0]`.
    pub strength: f32,
    /// Placement when combined with Spektrafilm (`PreFilm` or `PostFilm`).
    pub placement: LutPlacement,
    /// Color space expected by the LUT (`Srgb`, `AdobeRgb`, or `VLog`).
    pub input_space: LutColorSpace,
}

impl Default for LutStageParams {
    fn default() -> Self {
        Self {
            lut_id: None,
            lut_name: None,
            strength: 1.0,
            placement: LutPlacement::PostFilm,
            input_space: LutColorSpace::Srgb,
        }
    }
}

/// Output format, color space, quality, and backend configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportParams {
    pub format: ExportFormat,
    /// JPEG quality in `1..=100` (default 95).
    pub jpeg_quality: u8,
    pub output_color_space: WorkingColorSpace,
    pub backend: ExportBackend,
}

impl Default for ExportParams {
    fn default() -> Self {
        Self {
            format: ExportFormat::Jpeg,
            jpeg_quality: 95,
            output_color_space: WorkingColorSpace::AdobeRgb,
            backend: ExportBackend::GpuF32,
        }
    }
}

fn default_schema_version() -> u32 {
    RECIPE_SCHEMA_VERSION
}
fn default_recipe_name() -> String {
    "Untitled Look".to_string()
}
fn default_film_profile() -> String {
    "kodak_portra_400".to_string()
}

/// Portable, versioned edit recipe shared across Windows GUI, Android app, CLI, and MCP agents.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioRecipe {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default = "default_recipe_name")]
    pub name: String,
    pub mode: WorkflowMode,
    /// Optional explicit input color space override for untagged JPG/PNG inputs (`None` = auto ICC or Adobe RGB fallback).
    pub input_color_space_override: Option<WorkingColorSpace>,
    #[serde(default = "default_film_profile")]
    pub film_profile: String,
    /// Optional print paper profile (`None` uses film's paired `target_print`).
    pub print_profile: Option<String>,
    /// Scan film negative directly instead of printing onto paper.
    /// Note: Positive (slide/reversal) films like Provia 100F & Velvia 100 automatically scan directly
    /// unless `force_print_positive` is explicitly enabled, preventing color inversion.
    pub scan_film: bool,
    /// Expert cross-process override: allow printing positive slide film onto negative print paper.
    pub force_print_positive: bool,
    pub runtime: RuntimeParams,
    pub preconditioning: PreConditioningParams,
    pub grain_style: GrainStyleParams,
    pub scanner_fx: ScannerFxParams,
    pub lut: LutStageParams,
    pub export: ExportParams,
}

impl Default for StudioRecipe {
    fn default() -> Self {
        Self {
            schema_version: RECIPE_SCHEMA_VERSION,
            name: default_recipe_name(),
            mode: WorkflowMode::Spektrafilm,
            input_color_space_override: None,
            film_profile: default_film_profile(),
            print_profile: None,
            scan_film: false,
            force_print_positive: false,
            runtime: RuntimeParams::default(),
            preconditioning: PreConditioningParams::default(),
            grain_style: GrainStyleParams::default(),
            scanner_fx: ScannerFxParams::default(),
            lut: LutStageParams::default(),
            export: ExportParams::default(),
        }
    }
}

impl StudioRecipe {
    pub fn from_json_str(json: &str) -> Result<Self> {
        let recipe: Self =
            serde_json::from_str(json).context("failed to parse StudioRecipe JSON")?;
        recipe.validate()?;
        Ok(recipe)
    }

    pub fn to_json_pretty(&self) -> Result<String> {
        serde_json::to_string_pretty(self).context("failed to serialize StudioRecipe JSON")
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version == 0 || self.schema_version > RECIPE_SCHEMA_VERSION {
            bail!(
                "unsupported recipe schema_version {} (supported: 1..={RECIPE_SCHEMA_VERSION})",
                self.schema_version
            );
        }
        if self.export.jpeg_quality == 0 || self.export.jpeg_quality > 100 {
            bail!(
                "export.jpeg_quality must be in 1..=100, got {}",
                self.export.jpeg_quality
            );
        }
        Ok(())
    }
}
