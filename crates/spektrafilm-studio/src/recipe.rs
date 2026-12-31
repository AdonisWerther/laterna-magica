use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_lut::LutColorSpace;

use crate::analog_video::AnalogVideoParams;

pub const RECIPE_SCHEMA_VERSION: u32 = 1;

static SEED_COUNTER: AtomicU64 = AtomicU64::new(1);

#[inline]
fn splitmix64_seed(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    let out = x ^ (x >> 31);
    if out == 0 { 0xA5A5_5A5A_1357_2468 } else { out }
}

/// Generate a fresh, non-zero pseudo-random seed mixed from system time and a monotonic counter.
pub fn fresh_random_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x517C_C1B7_2722_0A95);
    let seq = SEED_COUNTER.fetch_add(1, Ordering::Relaxed);
    splitmix64_seed(nanos ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

/// Derive a deterministic, unique per-file seed for batch exports from a base seed and file name/key.
pub fn derive_batch_seed(base_seed: u64, file_key: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in file_key.as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    splitmix64_seed(base_seed ^ hash)
}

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
    DisplayP3,
}

impl WorkingColorSpace {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::AdobeRgb => "Adobe RGB (1998)",
            Self::Srgb => "sRGB",
            Self::DisplayP3 => "Display P3",
        }
    }

    pub fn icc_filename(self) -> &'static str {
        match self {
            Self::AdobeRgb => "AdobeCompat-v4.icc",
            Self::Srgb => "sRGB-v4.icc",
            Self::DisplayP3 => "DisplayP3-v4.icc",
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
    Tiff8,
    Tiff16,
    Webp,
    WebpLossless,
    Avif,
    Jxl,
    Exr,
    Bmp,
}

impl ExportFormat {
    pub const ALL: &'static [ExportFormat] = &[
        Self::Jpeg,
        Self::Png8,
        Self::Png16,
        Self::Tiff8,
        Self::Tiff16,
        Self::Webp,
        Self::WebpLossless,
        Self::Avif,
        Self::Jxl,
        Self::Exr,
        Self::Bmp,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png8 | Self::Png16 => "png",
            Self::Tiff8 | Self::Tiff16 => "tif",
            Self::Webp | Self::WebpLossless => "webp",
            Self::Avif => "avif",
            Self::Jxl => "jxl",
            Self::Exr => "exr",
            Self::Bmp => "bmp",
        }
    }

    pub fn cli_name(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            Self::Png8 => "png8",
            Self::Png16 => "png16",
            Self::Tiff8 => "tiff8",
            Self::Tiff16 => "tiff16",
            Self::Webp => "webp",
            Self::WebpLossless => "webp_lossless",
            Self::Avif => "avif",
            Self::Jxl => "jxl",
            Self::Exr => "exr",
            Self::Bmp => "bmp",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG (.jpg)",
            Self::Png8 => "PNG 8-Bit (.png)",
            Self::Png16 => "PNG 16-Bit (.png)",
            Self::Tiff8 => "TIFF 8-Bit (.tif)",
            Self::Tiff16 => "TIFF 16-Bit (.tif)",
            Self::Webp => "WebP (.webp)",
            Self::WebpLossless => "WebP Lossless (.webp)",
            Self::Avif => "AVIF (.avif)",
            Self::Jxl => "JPEG XL (.jxl)",
            Self::Exr => "OpenEXR 32-Bit (.exr)",
            Self::Bmp => "BMP (.bmp)",
        }
    }

    pub fn from_cli_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "png" | "png8" => Some(Self::Png8),
            "png16" => Some(Self::Png16),
            "tif8" | "tiff8" => Some(Self::Tiff8),
            "tif" | "tiff" | "tiff16" => Some(Self::Tiff16),
            "webp" => Some(Self::Webp),
            "webp_lossless" | "webp-lossless" | "webplossless" => Some(Self::WebpLossless),
            "avif" => Some(Self::Avif),
            "jxl" | "jpegxl" | "jpeg_xl" => Some(Self::Jxl),
            "exr" | "openexr" => Some(Self::Exr),
            "bmp" => Some(Self::Bmp),
            _ => None,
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

/// Vintage / swirly bokeh optical profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BokehStyle {
    #[default]
    HeliosSwirl,
    Petzval,
    SoapBubble,
    Anamorphic,
    SoftVintage,
}

/// Depth source driving bokeh circle-of-confusion (Variant A now, extensible for Variant B AI depth).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DepthSource {
    #[default]
    RadialZone,
    ExternalMap,
    AutoAi,
}

/// Physical Swirly & Vintage Bokeh configuration (linear pre-film optical stage).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VintageBokehParams {
    pub active: bool,
    pub style: BokehStyle,
    pub depth_source: DepthSource,
    /// Normalized focus center X in `[0.0, 1.0]`.
    pub focus_x: f32,
    /// Normalized focus center Y in `[0.0, 1.0]`.
    pub focus_y: f32,
    /// Target depth plane when `depth_source == ExternalMap` (`0.0..=1.0`).
    pub focus_depth: f32,
    /// Invert depth map values (`1.0 - z`) for disparity maps (Depth Anything / MiDaS / smartphone portrait maps).
    pub invert_depth: bool,
    /// Sharp in-focus core radius (`0.0..=0.85`).
    pub focus_radius: f32,
    /// Transition falloff width (`0.05..=0.9`).
    pub falloff: f32,
    /// Elliptical focus zone aspect ratio (`0.3..=3.0`; `1.0` = circular).
    pub zone_aspect: f32,
    /// Focus zone rotation in degrees (`-90.0..=90.0`).
    pub zone_angle_deg: f32,
    /// Maximum blur disk radius as a fraction of the image's long edge (`0.0..=0.04`).
    pub blur_strength: f32,
    /// Optical cat's-eye vignetting & tangential swirl intensity (`0.0..=1.0`).
    pub swirl_amount: f32,
    /// Spherical aberration profile (`-0.5` creamy center-heavy, `0.0` flat disk, `+1.0` Trioplan soap-bubble ring).
    pub ring_strength: f32,
    /// Specular highlight bokeh bloom boost (`0.0..=2.0`).
    pub highlight_boost: f32,
    /// Anamorphic vertical aperture squeeze (`1.0..=2.2`).
    pub anamorphic_squeeze: f32,
    /// Subtle optical corner darkening coupled to cat's-eye vignetting (`0.0..=0.6`).
    pub optical_vignette: f32,
}

impl Default for VintageBokehParams {
    fn default() -> Self {
        Self {
            active: false,
            style: BokehStyle::HeliosSwirl,
            depth_source: DepthSource::RadialZone,
            focus_x: 0.5,
            focus_y: 0.5,
            focus_depth: 0.35,
            invert_depth: false,
            focus_radius: 0.24,
            falloff: 0.32,
            zone_aspect: 1.0,
            zone_angle_deg: 0.0,
            blur_strength: 0.016,
            swirl_amount: 0.78,
            ring_strength: 0.15,
            highlight_boost: 0.65,
            anamorphic_squeeze: 1.0,
            optical_vignette: 0.12,
        }
    }
}

/// Multi-wavelength spectral lateral CA & localized longitudinal purple/green fringing (linear pre-film).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ChromaticAberrationParams {
    pub active: bool,
    pub preset_id: String,
    /// Radial lateral CA magnitude (`0.0..=1.0`; 1.0 = ~0.65% of long edge at corners).
    pub lateral_strength: f32,
    /// Red/Cyan dispersion channel multiplier (`-1.0..=1.0`).
    pub red_cyan: f32,
    /// Blue/Yellow dispersion channel multiplier (`-1.0..=1.0`).
    pub blue_yellow: f32,
    /// Radial falloff exponent (`1.0..=3.0`).
    pub radial_power: f32,
    /// Longitudinal (axial) purple/green fringing strength (`0.0..=1.0`).
    pub axial_strength: f32,
    /// Specular luminance threshold for axial fringing (`0.15..=0.95`).
    pub axial_threshold: f32,
    /// Balance between purple/magenta (`-1.0`) and green/cyan (`+1.0`) axial fringes.
    pub axial_purple_green: f32,
    /// Optical center X for vintage decentering (`0.3..=0.7`).
    pub center_x: f32,
    /// Optical center Y for vintage decentering (`0.3..=0.7`).
    pub center_y: f32,
}

impl Default for ChromaticAberrationParams {
    fn default() -> Self {
        Self {
            active: false,
            preset_id: "neutral".to_string(),
            lateral_strength: 0.35,
            red_cyan: 0.85,
            blue_yellow: -0.95,
            radial_power: 2.0,
            axial_strength: 0.25,
            axial_threshold: 0.45,
            axial_purple_green: -0.25,
            center_x: 0.5,
            center_y: 0.5,
        }
    }
}

/// Camera body / back-door geometry of a spectral light leak.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LightLeakEdge {
    #[default]
    Right,
    Left,
    Top,
    Bottom,
    CornerTopLeft,
    CornerBottomRight,
    VerticalHingeBand,
    SprocketEdge,
}

/// Physical temporal animation mode for pre-film camera light leaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LightLeakMotionMode {
    #[default]
    Static,
    DoorSealDrift,
    ReelPulse,
    FilmBurnFlash,
    LightPiping,
}

fn default_leak_motion_speed() -> f32 {
    1.0
}

fn default_leak_motion_amount() -> f32 {
    0.75
}

/// Optical/spectral style of a pre-film camera light leak (DxO FilmPack-inspired).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LightLeakStyle {
    #[default]
    ClassicWarm,
    WhiteOverexposure,
    SprocketHoles,
    PrismSpectrum,
    SoftHaze,
}

/// Pre-film additive spectral camera light leak parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LightLeakParams {
    pub active: bool,
    pub preset_id: String,
    #[serde(default)]
    pub style: LightLeakStyle,
    pub edge: LightLeakEdge,
    /// Additive linear exposure boost (`0.0..=2.0`).
    pub intensity: f32,
    /// Along-edge anchor position (`0.0..=1.0`).
    pub position: f32,
    /// Penetration depth/width as fraction of frame (`0.05..=0.85`).
    pub width: f32,
    /// Spectral color temperature (`-1.0` crimson rear-door red .. `0.0` fiery amber .. `+1.0` warm gold).
    pub warmth: f32,
    /// Secondary stray-light orange/magenta skirt (`0.0..=1.0`).
    pub flare_spread: f32,
    /// Multi-octave FBM organic cloud irregularity (`0.0..=1.0`).
    pub organic_roughness: f32,
    /// Deterministic seed.
    pub seed: u64,
    /// Automatically roll a fresh random seed per loaded image / preset application / batch file.
    #[serde(default = "default_true")]
    pub auto_randomize_seed: bool,
    /// Dynamic cinema animation mode for video (and phase-scrubbable still photos).
    #[serde(default)]
    pub motion_mode: LightLeakMotionMode,
    /// Temporal animation speed multiplier (`0.1..=4.0`).
    #[serde(default = "default_leak_motion_speed")]
    pub motion_speed: f32,
    /// Temporal modulation depth (`0.0..=1.0`).
    #[serde(default = "default_leak_motion_amount")]
    pub motion_amount: f32,
    /// Manual phase offset in seconds (`0.0..=60.0`; scrubs still photos or shifts video timing).
    #[serde(default)]
    pub motion_phase_sec: f32,
    /// Continuous FBM cloud advection offset populated per frame by `evaluate_light_leak_at_time`.
    #[serde(default)]
    pub drift_offset: [f32; 2],
}

impl Default for LightLeakParams {
    fn default() -> Self {
        Self {
            active: false,
            preset_id: "off".to_string(),
            style: LightLeakStyle::ClassicWarm,
            edge: LightLeakEdge::Right,
            intensity: 0.55,
            position: 0.5,
            width: 0.28,
            warmth: -0.15,
            flare_spread: 0.25,
            organic_roughness: 0.55,
            seed: 4207,
            auto_randomize_seed: true,
            motion_mode: LightLeakMotionMode::Static,
            motion_speed: 1.0,
            motion_amount: 0.75,
            motion_phase_sec: 0.0,
            drift_offset: [0.0, 0.0],
        }
    }
}

/// Brightness polarity for procedural film scratches and scanner dust.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DefectPolarity {
    #[default]
    Auto,
    Bright,
    Dark,
    Mixed,
}

/// Post-film / scan procedural emulsion scratches, dust specks, and lint/hair fibers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScratchDustParams {
    pub active: bool,
    pub preset_id: String,
    pub polarity: DefectPolarity,
    /// Vertical & micro-scratch density (`0.0..=1.0`).
    pub scratch_density: f32,
    /// Scratch visibility/opacity (`0.0..=1.0`).
    pub scratch_intensity: f32,
    /// Resolution-independent thickness multiplier (`0.25..=2.5`).
    pub scratch_width: f32,
    /// Fraction of multi-layer color emulsion scratches (cyan/red/yellow top-layer gouges on color film, `0.0..=1.0`).
    pub emulsion_color_scratches: f32,
    /// Dust speck density (`0.0..=1.0`).
    pub dust_density: f32,
    /// Curved hair / lint fiber density (`0.0..=1.0`).
    pub hair_fibers: f32,
    /// Deterministic seed.
    pub seed: u64,
    /// Automatically roll a fresh random seed per loaded image / preset application / batch file.
    #[serde(default = "default_true")]
    pub auto_randomize_seed: bool,
}

impl Default for ScratchDustParams {
    fn default() -> Self {
        Self {
            active: false,
            preset_id: "off".to_string(),
            polarity: DefectPolarity::Auto,
            scratch_density: 0.30,
            scratch_intensity: 0.55,
            scratch_width: 1.0,
            emulsion_color_scratches: 0.45,
            dust_density: 0.35,
            hair_fibers: 0.20,
            seed: 9183,
            auto_randomize_seed: true,
        }
    }
}

/// Procedural physical textures & environmental aging (water rings, chemical drag, creases, paper grain).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalogTextureParams {
    pub active: bool,
    pub preset_id: String,
    /// Dried mineral water droplet rings (`0.0..=1.0`).
    pub water_stains: f32,
    /// Uneven chemical development blotches / bromide drag (`0.0..=1.0`).
    pub chemical_stains: f32,
    /// Folded/creased darkroom paper lines (`0.0..=1.0`).
    pub paper_creases: f32,
    /// Fibrous baryta/cotton & wet-plate edge wear (`0.0..=1.0`).
    pub paper_grain: f32,
    pub seed: u64,
    #[serde(default = "default_true")]
    pub auto_randomize_seed: bool,
}

impl Default for AnalogTextureParams {
    fn default() -> Self {
        Self {
            active: false,
            preset_id: "off".to_string(),
            water_stains: 0.0,
            chemical_stains: 0.0,
            paper_creases: 0.0,
            paper_grain: 0.0,
            seed: 7319,
            auto_randomize_seed: true,
        }
    }
}

/// Creative lens effects: off-center vignetting, Orton/Pro-Mist soft focus, and Holga blur vignetting.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CreativeOpticsParams {
    pub active: bool,
    /// `-1.0` dark corner falloff .. `0.0` off .. `+1.0` bright frosted vignette.
    pub vignette_amount: f32,
    pub vignette_midpoint: f32,
    pub vignette_feather: f32,
    pub vignette_center_x: f32,
    pub vignette_center_y: f32,
    /// Orton / Pro-Mist dream highlight glow (`0.0..=1.0`).
    pub soft_focus_amount: f32,
    pub soft_focus_radius: f32,
    /// Holga / meniscus edge blur keeping center sharp (`0.0..=1.0`).
    pub blur_vignette_amount: f32,
}

impl Default for CreativeOpticsParams {
    fn default() -> Self {
        Self {
            active: false,
            vignette_amount: 0.0,
            vignette_midpoint: 0.55,
            vignette_feather: 0.65,
            vignette_center_x: 0.5,
            vignette_center_y: 0.5,
            soft_focus_amount: 0.0,
            soft_focus_radius: 0.015,
            blur_vignette_amount: 0.0,
        }
    }
}

impl CreativeOpticsParams {
    pub fn is_effective(&self) -> bool {
        self.active
            && (self.vignette_amount.abs() > 1e-3
                || self.soft_focus_amount > 1e-3
                || self.blur_vignette_amount > 1e-3)
    }
}

/// Pointwise darkroom chemical toning / split-toning (sepia, selenium, cyanotype, platinum, warm/cool).
/// Purely pointwise color math — kept active when baking LUTs!
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DarkroomToningParams {
    pub active: bool,
    pub preset_id: String,
    pub strength: f32,
    pub shadow_tint: [f32; 3],
    pub highlight_tint: [f32; 3],
}

impl Default for DarkroomToningParams {
    fn default() -> Self {
        Self {
            active: false,
            preset_id: "off".to_string(),
            strength: 0.65,
            shadow_tint: [1.0, 1.0, 1.0],
            highlight_tint: [1.0, 1.0, 1.0],
        }
    }
}

impl DarkroomToningParams {
    pub fn is_effective(&self) -> bool {
        self.active && self.strength.is_finite() && self.strength > 1e-3
    }
}

/// Combined analog physical defects (pre-film light leaks + post-film scratches, dust & textures).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AnalogDefectsParams {
    pub light_leaks: LightLeakParams,
    pub scratches: ScratchDustParams,
    #[serde(default)]
    pub textures: AnalogTextureParams,
}

/// Target frame aspect ratio (standard gallery, real photography, cinema, and instant-film prints).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FrameAspectRatio {
    #[default]
    Original,
    Ratio1x1,
    Ratio4x5,
    Ratio5x4,
    Ratio3x2,
    Ratio2x3,
    Ratio4x3,
    Ratio3x4,
    Ratio16x9,
    Ratio9x16,
    Ratio7x6,
    Ratio6x7,
    XPan,
    Ratio6x12,
    Ratio6x17,
    DinA,
    DinAPortrait,
    CinemaAcademy,
    CinemaFlat,
    CinemaScope,
    Polaroid600,
    InstaxMini,
    InstaxSquare,
    InstaxWide,
}

impl FrameAspectRatio {
    /// Swap landscape/portrait orientation when a paired portrait/landscape variant exists.
    pub fn swapped_orientation(self) -> Self {
        match self {
            Self::Ratio4x5 => Self::Ratio5x4,
            Self::Ratio5x4 => Self::Ratio4x5,
            Self::Ratio3x2 => Self::Ratio2x3,
            Self::Ratio2x3 => Self::Ratio3x2,
            Self::Ratio4x3 => Self::Ratio3x4,
            Self::Ratio3x4 => Self::Ratio4x3,
            Self::Ratio16x9 => Self::Ratio9x16,
            Self::Ratio9x16 => Self::Ratio16x9,
            Self::Ratio7x6 => Self::Ratio6x7,
            Self::Ratio6x7 => Self::Ratio7x6,
            Self::DinA => Self::DinAPortrait,
            Self::DinAPortrait => Self::DinA,
            other => other,
        }
    }
}

/// Orientation applied to symmetric crop aspect presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CropOrientation {
    #[default]
    Landscape,
    Portrait,
}

impl CropOrientation {
    pub fn flipped(self) -> Self {
        match self {
            Self::Landscape => Self::Portrait,
            Self::Portrait => Self::Landscape,
        }
    }
}

/// Real photography and cinema crop aspect presets shared across desktop and Android.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CropAspectPreset {
    #[default]
    Free,
    Original,
    Ratio1x1,
    Ratio5x4,
    Ratio7x6,
    Ratio4x3,
    Ratio3x2,
    DinA,
    Ratio16x9,
    Ratio6x12,
    XPan,
    Ratio6x17,
    CinemaAcademy,
    CinemaFlat,
    CinemaScope,
}

impl CropAspectPreset {
    pub const ALL: &'static [CropAspectPreset] = &[
        Self::Free,
        Self::Original,
        Self::Ratio1x1,
        Self::Ratio5x4,
        Self::Ratio7x6,
        Self::Ratio4x3,
        Self::Ratio3x2,
        Self::DinA,
        Self::Ratio16x9,
        Self::Ratio6x12,
        Self::XPan,
        Self::Ratio6x17,
        Self::CinemaAcademy,
        Self::CinemaFlat,
        Self::CinemaScope,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Original => "original",
            Self::Ratio1x1 => "ratio_1x1",
            Self::Ratio5x4 => "ratio_5x4",
            Self::Ratio7x6 => "ratio_7x6",
            Self::Ratio4x3 => "ratio_4x3",
            Self::Ratio3x2 => "ratio_3x2",
            Self::DinA => "din_a",
            Self::Ratio16x9 => "ratio_16x9",
            Self::Ratio6x12 => "ratio_6x12",
            Self::XPan => "xpan",
            Self::Ratio6x17 => "ratio_6x17",
            Self::CinemaAcademy => "cinema_academy",
            Self::CinemaFlat => "cinema_flat",
            Self::CinemaScope => "cinema_scope",
        }
    }

    /// Landscape width/height ratio for fixed presets (`None` for `Free` and `Original`).
    pub fn landscape_ratio(self) -> Option<f64> {
        match self {
            Self::Free | Self::Original => None,
            Self::Ratio1x1 => Some(1.0),
            Self::Ratio5x4 => Some(5.0 / 4.0),
            Self::Ratio7x6 => Some(7.0 / 6.0),
            Self::Ratio4x3 => Some(4.0 / 3.0),
            Self::Ratio3x2 => Some(3.0 / 2.0),
            Self::DinA => Some(std::f64::consts::SQRT_2),
            Self::Ratio16x9 => Some(16.0 / 9.0),
            Self::Ratio6x12 => Some(2.0),
            Self::XPan => Some(65.0 / 24.0),
            Self::Ratio6x17 => Some(17.0 / 6.0),
            Self::CinemaAcademy => Some(1.37),
            Self::CinemaFlat => Some(1.85),
            Self::CinemaScope => Some(2.39),
        }
    }

    /// Target width/height ratio adjusted for `orientation` and source frame dimensions.
    pub fn target_ratio(self, orientation: CropOrientation, src_w: u32, src_h: u32) -> Option<f64> {
        match self {
            Self::Free => None,
            Self::Ratio1x1 => Some(1.0),
            Self::Original => {
                let ar = src_w.max(1) as f64 / src_h.max(1) as f64;
                let land = ar.max(1.0 / ar);
                Some(match orientation {
                    CropOrientation::Landscape => land,
                    CropOrientation::Portrait => 1.0 / land,
                })
            }
            other => other.landscape_ratio().map(|r| match orientation {
                CropOrientation::Landscape => r,
                CropOrientation::Portrait => 1.0 / r,
            }),
        }
    }

    pub fn i18n_key(self) -> &'static str {
        match self {
            Self::Free => "crop.aspect_free",
            Self::Original => "crop.aspect_original",
            Self::Ratio1x1 => "crop.aspect_1x1",
            Self::Ratio5x4 => "crop.aspect_5x4",
            Self::Ratio7x6 => "crop.aspect_7x6",
            Self::Ratio4x3 => "crop.aspect_4x3",
            Self::Ratio3x2 => "crop.aspect_3x2",
            Self::DinA => "crop.aspect_din_a",
            Self::Ratio16x9 => "crop.aspect_16x9",
            Self::Ratio6x12 => "crop.aspect_6x12",
            Self::XPan => "crop.aspect_xpan",
            Self::Ratio6x17 => "crop.aspect_6x17",
            Self::CinemaAcademy => "crop.aspect_cinema_academy",
            Self::CinemaFlat => "crop.aspect_cinema_flat",
            Self::CinemaScope => "crop.aspect_cinema_scope",
        }
    }
}

/// Non-destructive right-angle image/video rotation applied at Stage 0 (before crop).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Rotation90 {
    #[default]
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

impl Rotation90 {
    #[inline]
    pub fn is_identity(self) -> bool {
        matches!(self, Self::Deg0)
    }

    #[inline]
    pub fn degrees_cw(self) -> u16 {
        match self {
            Self::Deg0 => 0,
            Self::Deg90 => 90,
            Self::Deg180 => 180,
            Self::Deg270 => 270,
        }
    }

    #[inline]
    pub fn quarter_turns_cw(self) -> u8 {
        match self {
            Self::Deg0 => 0,
            Self::Deg90 => 1,
            Self::Deg180 => 2,
            Self::Deg270 => 3,
        }
    }

    #[inline]
    pub fn rotate_cw(self) -> Self {
        match self {
            Self::Deg0 => Self::Deg90,
            Self::Deg90 => Self::Deg180,
            Self::Deg180 => Self::Deg270,
            Self::Deg270 => Self::Deg0,
        }
    }

    #[inline]
    pub fn rotate_ccw(self) -> Self {
        match self {
            Self::Deg0 => Self::Deg270,
            Self::Deg90 => Self::Deg0,
            Self::Deg180 => Self::Deg90,
            Self::Deg270 => Self::Deg180,
        }
    }

    #[inline]
    pub fn swaps_axes(self) -> bool {
        matches!(self, Self::Deg90 | Self::Deg270)
    }

    #[inline]
    pub fn rotated_dimensions(self, w: u32, h: u32) -> (u32, u32) {
        if self.swaps_axes() { (h, w) } else { (w, h) }
    }

    pub fn from_degrees(deg: i32) -> Option<Self> {
        if deg % 90 != 0 {
            return None;
        }
        match deg.rem_euclid(360) {
            0 => Some(Self::Deg0),
            90 => Some(Self::Deg90),
            180 => Some(Self::Deg180),
            270 => Some(Self::Deg270),
            _ => None,
        }
    }
}

/// Non-destructive normalized pre-film crop rectangle in `[0.0, 1.0]²`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CropParams {
    pub active: bool,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub aspect: CropAspectPreset,
    pub orientation: CropOrientation,
}

impl Default for CropParams {
    fn default() -> Self {
        Self {
            active: false,
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
            aspect: CropAspectPreset::Free,
            orientation: CropOrientation::Landscape,
        }
    }
}

impl CropParams {
    /// Sanitize non-finite/out-of-range coordinates and enforce a minimum normalized extent of `0.02`.
    pub fn sanitized(&self) -> Self {
        const MIN_EXTENT: f32 = 0.02;
        let mut x0 = if self.x0.is_finite() { self.x0.clamp(0.0, 1.0) } else { 0.0 };
        let mut y0 = if self.y0.is_finite() { self.y0.clamp(0.0, 1.0) } else { 0.0 };
        let mut x1 = if self.x1.is_finite() { self.x1.clamp(0.0, 1.0) } else { 1.0 };
        let mut y1 = if self.y1.is_finite() { self.y1.clamp(0.0, 1.0) } else { 1.0 };
        if x0 > x1 {
            std::mem::swap(&mut x0, &mut x1);
        }
        if y0 > y1 {
            std::mem::swap(&mut y0, &mut y1);
        }
        if x1 - x0 < MIN_EXTENT {
            let cx = (0.5 * (x0 + x1)).clamp(MIN_EXTENT * 0.5, 1.0 - MIN_EXTENT * 0.5);
            x0 = (cx - MIN_EXTENT * 0.5).clamp(0.0, 1.0 - MIN_EXTENT);
            x1 = x0 + MIN_EXTENT;
        }
        if y1 - y0 < MIN_EXTENT {
            let cy = (0.5 * (y0 + y1)).clamp(MIN_EXTENT * 0.5, 1.0 - MIN_EXTENT * 0.5);
            y0 = (cy - MIN_EXTENT * 0.5).clamp(0.0, 1.0 - MIN_EXTENT);
            y1 = y0 + MIN_EXTENT;
        }
        Self {
            active: self.active,
            x0,
            y0,
            x1,
            y1,
            aspect: self.aspect,
            orientation: self.orientation,
        }
    }

    /// True iff cropping is enabled and the sanitized box trims away part of the full frame.
    pub fn is_active(&self) -> bool {
        if !self.active {
            return false;
        }
        let s = self.sanitized();
        s.x0 > 1e-4 || s.y0 > 1e-4 || s.x1 < 1.0 - 1e-4 || s.y1 < 1.0 - 1e-4
    }

    /// Build the largest centered crop rectangle inside `(src_w, src_h)` matching `aspect` and `orientation`.
    pub fn centered_for_aspect(
        src_w: u32,
        src_h: u32,
        aspect: CropAspectPreset,
        orientation: CropOrientation,
    ) -> Self {
        let Some(target_ar) = aspect.target_ratio(orientation, src_w, src_h) else {
            return Self {
                active: true,
                x0: 0.0,
                y0: 0.0,
                x1: 1.0,
                y1: 1.0,
                aspect,
                orientation,
            };
        };
        let w = src_w.max(1) as f64;
        let h = src_h.max(1) as f64;
        let src_ar = w / h;
        let (x0, y0, x1, y1) = if src_ar > target_ar {
            let norm_w = (target_ar / src_ar).clamp(0.02, 1.0);
            let pad = 0.5 * (1.0 - norm_w);
            (pad, 0.0, pad + norm_w, 1.0)
        } else {
            let norm_h = (src_ar / target_ar).clamp(0.02, 1.0);
            let pad = 0.5 * (1.0 - norm_h);
            (0.0, pad, 1.0, pad + norm_h)
        };
        Self {
            active: true,
            x0: x0 as f32,
            y0: y0 as f32,
            x1: x1 as f32,
            y1: y1 as f32,
            aspect,
            orientation,
        }
        .sanitized()
    }

    /// Rotate an active normalized crop rectangle 90° clockwise to stay locked to the same subject.
    pub fn rotate_cw(&self) -> Self {
        if !self.is_active() {
            return *self;
        }
        let s = self.sanitized();
        Self {
            active: s.active,
            x0: 1.0 - s.y1,
            y0: s.x0,
            x1: 1.0 - s.y0,
            y1: s.x1,
            aspect: s.aspect,
            orientation: s.orientation.flipped(),
        }
        .sanitized()
    }

    /// Rotate an active normalized crop rectangle 90° counter-clockwise to stay locked to the same subject.
    pub fn rotate_ccw(&self) -> Self {
        if !self.is_active() {
            return *self;
        }
        let s = self.sanitized();
        Self {
            active: s.active,
            x0: s.y0,
            y0: 1.0 - s.x1,
            x1: s.y1,
            y1: 1.0 - s.x0,
            aspect: s.aspect,
            orientation: s.orientation.flipped(),
        }
        .sanitized()
    }
}

/// How the photograph is placed inside a target frame aspect ratio (never downscaling native pixels).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FrameFitMode {
    #[default]
    Contain,
    Cover,
}

/// Source for the simulated paper border base color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FrameColorMode {
    #[default]
    SelectedPaper,
    CustomColor,
    PaperTinted,
}

/// Physical photographic paper surface finish rendered on the border.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PaperSurfaceFinish {
    #[default]
    BarytaFiber,
    RcPearl,
    InstantGloss,
    MatteCotton,
}

/// Structural style of the simulated photographic border.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PaperFrameStyle {
    #[default]
    Classic,
    NegativeCarrier,
    FilmStrip35mm,
    SlideMount,
}

/// Physical photo-paper frame/border configuration (applied once after final scan/stitch).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperFrameParams {
    pub active: bool,
    pub preset_id: String,
    #[serde(default)]
    pub style: PaperFrameStyle,
    pub aspect_ratio: FrameAspectRatio,
    pub fit_mode: FrameFitMode,
    /// Uniform side/top border margin as a fraction of photo short edge (`0.0..=0.35`).
    pub border_thickness: f32,
    /// Extra bottom chin margin as a fraction of photo short edge (`0.0..=0.35`, e.g. Polaroid/Instax).
    pub bottom_chin_extra: f32,
    pub color_mode: FrameColorMode,
    /// Custom sRGB border color (used directly in `CustomColor`, blended in `PaperTinted`).
    pub custom_color_srgb: [u8; 3],
    /// Procedural photographic paper fiber/gloss texture intensity (`0.0..=1.0`).
    pub paper_texture: f32,
    /// Recessed inner photo-window shadow & edge lip bevel (`0.0..=1.0`).
    pub inner_bevel: f32,
    pub surface_finish: PaperSurfaceFinish,
    /// Deterministic texture seed.
    pub seed: u64,
}

impl Default for PaperFrameParams {
    fn default() -> Self {
        Self {
            active: false,
            preset_id: "off".to_string(),
            style: PaperFrameStyle::Classic,
            aspect_ratio: FrameAspectRatio::Original,
            fit_mode: FrameFitMode::Contain,
            border_thickness: 0.055,
            bottom_chin_extra: 0.0,
            color_mode: FrameColorMode::SelectedPaper,
            custom_color_srgb: [246, 243, 236],
            paper_texture: 0.35,
            inner_bevel: 0.35,
            surface_finish: PaperSurfaceFinish::BarytaFiber,
            seed: 5191,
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

/// Pointwise OKLab residual color grade fitted from an analog reference photo (Stage 5b).
/// Strictly self-contained (zero external file refs), tile-seamless (0 px overlap), and
/// automatically included when baking Lumix S9 `.cube` LUTs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ReferenceGradeParams {
    pub active: bool,
    /// Master blend strength in `0.0..=1.0` (`0.0` = pure Spektrafilm physics, default `0.45`).
    pub strength: f32,
    /// Display name of the analyzed reference photo (metadata only).
    pub reference_name: String,
    /// Monotonic 9-knot OKLab L tone-curve outputs for input knots `0.0, 0.125, ..., 1.0`.
    pub luma_knots: [f32; 9],
    /// OKLab `(a, b)` residual split-toning shifts per tonal zone (`[-0.045, 0.045]`).
    pub shadow_tint: [f32; 2],
    pub midtone_tint: [f32; 2],
    pub highlight_tint: [f32; 2],
    /// Regularized 2x2 Linear Monge-Kantorovich chroma transform in OKLab `(a, b)`.
    pub chroma_matrix: [[f32; 2]; 2],
    /// Per-zone chroma gain multipliers (`0.0..=1.55`).
    pub sat_shadow: f32,
    pub sat_mid: f32,
    pub sat_highlight: f32,
    /// Residual 6-sector OKLab hue shifts (radians, `[-0.24, 0.24]`) at 0, 60, 120, 180, 240, 300 deg.
    pub hue_shift_rad: [f32; 6],
    /// Residual 6-sector chroma gains (`[0.75, 1.32]`).
    pub hue_sat_gain: [f32; 6],
}

impl Default for ReferenceGradeParams {
    fn default() -> Self {
        Self {
            active: false,
            strength: 0.45,
            reference_name: String::new(),
            luma_knots: [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0],
            shadow_tint: [0.0, 0.0],
            midtone_tint: [0.0, 0.0],
            highlight_tint: [0.0, 0.0],
            chroma_matrix: [[1.0, 0.0], [0.0, 1.0]],
            sat_shadow: 1.0,
            sat_mid: 1.0,
            sat_highlight: 1.0,
            hue_shift_rad: [0.0; 6],
            hue_sat_gain: [1.0; 6],
        }
    }
}

impl ReferenceGradeParams {
    pub fn is_effective(&self) -> bool {
        self.active && self.strength.is_finite() && self.strength > 1e-4
    }

    /// True when an active reference grade collapses output chroma to monochrome.
    pub fn is_monochrome(&self) -> bool {
        if !self.is_effective() {
            return false;
        }
        let m = self.chroma_matrix;
        let max_m = m[0][0]
            .abs()
            .max(m[0][1].abs())
            .max(m[1][0].abs())
            .max(m[1][1].abs());
        let max_sat = self
            .sat_shadow
            .abs()
            .max(self.sat_mid.abs())
            .max(self.sat_highlight.abs());
        max_m < 1e-3 || max_sat < 1e-3
    }

    pub fn sanitized(&self) -> Self {
        #[inline]
        fn fin(v: f32, default: f32, lo: f32, hi: f32) -> f32 {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                default
            }
        }

        let mut knots = [0.0_f32; 9];
        for i in 0..9 {
            knots[i] = fin(self.luma_knots[i], i as f32 / 8.0, 0.0, 1.0);
        }
        knots[0] = knots[0].clamp(0.0, 0.35);
        for i in 1..9 {
            knots[i] = knots[i].max(knots[i - 1] + 0.015);
        }
        if knots[8] > 1.0 {
            let base = knots[0];
            let span = (knots[8] - base).max(1e-4);
            let target_span = (1.0 - base).max(0.12);
            for k in &mut knots {
                *k = (base + (*k - base) * (target_span / span)).clamp(0.0, 1.0);
            }
            knots[8] = 1.0;
        }

        let mut m = [
            [
                fin(self.chroma_matrix[0][0], 1.0, 0.0, 1.5),
                fin(self.chroma_matrix[0][1], 0.0, -0.6, 0.6),
            ],
            [
                fin(self.chroma_matrix[1][0], 0.0, -0.6, 0.6),
                fin(self.chroma_matrix[1][1], 1.0, 0.0, 1.5),
            ],
        ];
        // Bound matrix Frobenius norm so hostile matrices cannot explode chroma
        let frob = (m[0][0] * m[0][0] + m[0][1] * m[0][1] + m[1][0] * m[1][0] + m[1][1] * m[1][1])
            .sqrt();
        if frob > 2.2 {
            let s = 2.2 / frob;
            m[0][0] *= s;
            m[0][1] *= s;
            m[1][0] *= s;
            m[1][1] *= s;
        }

        let mut hue_shift_rad = [0.0_f32; 6];
        let mut hue_sat_gain = [1.0_f32; 6];
        for i in 0..6 {
            hue_shift_rad[i] = fin(self.hue_shift_rad[i], 0.0, -0.24, 0.24);
            hue_sat_gain[i] = fin(self.hue_sat_gain[i], 1.0, 0.75, 1.32);
        }

        Self {
            active: self.active,
            strength: fin(self.strength, 0.0, 0.0, 1.0),
            reference_name: self.reference_name.clone(),
            luma_knots: knots,
            shadow_tint: [
                fin(self.shadow_tint[0], 0.0, -0.045, 0.045),
                fin(self.shadow_tint[1], 0.0, -0.045, 0.045),
            ],
            midtone_tint: [
                fin(self.midtone_tint[0], 0.0, -0.045, 0.045),
                fin(self.midtone_tint[1], 0.0, -0.045, 0.045),
            ],
            highlight_tint: [
                fin(self.highlight_tint[0], 0.0, -0.045, 0.045),
                fin(self.highlight_tint[1], 0.0, -0.045, 0.045),
            ],
            chroma_matrix: m,
            sat_shadow: fin(self.sat_shadow, 1.0, 0.0, 1.55),
            sat_mid: fin(self.sat_mid, 1.0, 0.0, 1.55),
            sat_highlight: fin(self.sat_highlight, 1.0, 0.0, 1.55),
            hue_shift_rad,
            hue_sat_gain,
        }
    }
}

/// Physical mechanism simulated by the Double Exposure engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DoubleExposureMode {
    /// Two sequential camera exposures summing linear photon irradiance before H&D, DIR & halation.
    #[default]
    InCameraEmulsion,
    /// Beer-Lambert stacking of two separately developed negatives in the enlarger carrier (`D1 + D2`).
    NegativeSandwich,
    /// Two sequential enlarger exposures onto one sheet of photo paper (linear paper irradiance sum).
    PaperSplitPrint,
}

/// Realistic optical absorption glass/gel filter placed in front of the lens for an exposure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OpticalColorFilter {
    #[default]
    None,
    Red25,
    Orange21,
    Yellow8,
    Green11,
    Cyan,
    Blue80A,
    Magenta,
    Warm85B,
    Cool82C,
}

impl OpticalColorFilter {
    pub const ALL: &'static [OpticalColorFilter] = &[
        Self::None,
        Self::Red25,
        Self::Orange21,
        Self::Yellow8,
        Self::Green11,
        Self::Cyan,
        Self::Blue80A,
        Self::Magenta,
        Self::Warm85B,
        Self::Cool82C,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Red25 => "red_25",
            Self::Orange21 => "orange_21",
            Self::Yellow8 => "yellow_8",
            Self::Green11 => "green_11",
            Self::Cyan => "cyan",
            Self::Blue80A => "blue_80a",
            Self::Magenta => "magenta",
            Self::Warm85B => "warm_85b",
            Self::Cool82C => "cool_82c",
        }
    }
}

/// How Exposure 2 is mapped into the Exposure 1 film gate before applying film-slip transforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DoubleExposureFitMode {
    #[default]
    Cover,
    Contain,
    Stretch,
}

/// Mechanical lens-front Splitzer aperture mask dividing the film gate between Exposure 1 and 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SplitzerMode {
    #[default]
    Off,
    LeftRight,
    TopBottom,
    Diagonal,
    RadialCenter,
}

/// Full physically & chemically accurate Double Exposure configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DoubleExposureParams {
    pub active: bool,
    pub preset_id: String,
    pub mode: DoubleExposureMode,
    /// Swap the roles of Exposure 1 (base) and Exposure 2 (overlay).
    pub swap_exposures: bool,

    // Radiometry & exposure balance
    /// Exposure 1 compensation in EV (`-3.0..=2.0`, typical `-1.0` for 2-shot in-camera).
    pub exp1_ev: f32,
    /// Exposure 2 compensation in EV (`-3.0..=2.0`, typical `-1.0` for 2-shot in-camera).
    pub exp2_ev: f32,
    /// Automatically meter & balance Exposure 1 and Exposure 2 independently before applying `exp1_ev`/`exp2_ev`.
    pub auto_balance_ev: bool,
    /// Smooth inverse-shoulder highlight expansion for 8-bit SDR JPG inputs (`0.0..=1.0`).
    pub sdr_highlight_expand: f32,

    // Latent-image & emulsion chemistry
    /// Sub-latent image thermal regression on Exposure 1 shadows (`0.0..=0.65`, non-commutative).
    pub intermittency_decay: f32,
    /// Schwarzschild reciprocity exponent `p` (`0.75..=1.0`, `1.0` = ideal reciprocity).
    pub reciprocity_p: f32,
    /// Clayden effect: high-intensity Exposure 1 traps desensitize Exposure 2 (`0.0..=0.85`).
    pub clayden_desensitize: f32,
    /// Uniform optical pre-flash fog lifting the H&D curve toe (`0.0..=0.08`).
    pub pre_flash_fog: f32,
    /// Redscale emulsion inversion for Exposure 2 (light through orange base, `0.0..=1.0`).
    pub redscale_exp2: f32,

    // Spectral optical filters / gels
    pub exp1_filter: OpticalColorFilter,
    pub exp1_filter_strength: f32,
    pub exp2_filter: OpticalColorFilter,
    pub exp2_filter_strength: f32,
    /// Compensate optical filter factor luminance loss so gels tint spectrum without darkening excessively.
    pub filter_factor_comp: bool,

    // Darkroom modes (B: Negative Sandwich, C: Paper Split-Print)
    /// Optional separate film stock for Exposure 2 in darkroom modes (`None` = same stock as Film 1).
    pub second_film_profile: Option<String>,
    /// Density curve gamma multiplier for Exposure 2 in darkroom modes (`0.65..=1.45`).
    pub exp2_density_gamma: f32,
    /// Relative Beer-Lambert density weighting of Negative 2 vs Negative 1 (`0.25..=1.75`).
    pub sandwich_density_balance: f32,
    /// Effective stacked film-base layers for wavelength-accurate orange-mask absorption (`1.0..=2.0`).
    pub sandwich_base_layers: f32,
    /// Enlarger exposure compensation in EV for stacked negatives / split prints (`-2.0..=3.0`).
    pub darkroom_enlarger_comp_ev: f32,
    /// Split-print enlarger time ratio for Exposure 2 (`0.1..=0.9`, `0.5` = 50/50 split).
    pub paper_split_ratio: f32,

    // Film transport geometry, alignment & optical Splitzer
    pub fit_mode: DoubleExposureFitMode,
    pub offset_x: f32,
    pub offset_y: f32,
    pub scale: f32,
    pub rotation_deg: f32,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    /// Optical defocus / blur sigma for Exposure 2 normalized to a 1600 px long edge (`0.0..=8.0`).
    pub exp2_softness_sigma: f32,
    pub splitzer_mode: SplitzerMode,
    pub splitzer_position: f32,
    pub splitzer_feather: f32,
    pub splitzer_swap: bool,
}

impl Default for DoubleExposureParams {
    fn default() -> Self {
        Self {
            active: false,
            preset_id: "classic_in_camera".to_string(),
            mode: DoubleExposureMode::InCameraEmulsion,
            swap_exposures: false,
            exp1_ev: -1.0,
            exp2_ev: -1.0,
            auto_balance_ev: true,
            sdr_highlight_expand: 0.35,
            intermittency_decay: 0.08,
            reciprocity_p: 1.0,
            clayden_desensitize: 0.0,
            pre_flash_fog: 0.0,
            redscale_exp2: 0.0,
            exp1_filter: OpticalColorFilter::None,
            exp1_filter_strength: 0.85,
            exp2_filter: OpticalColorFilter::None,
            exp2_filter_strength: 0.85,
            filter_factor_comp: true,
            second_film_profile: None,
            exp2_density_gamma: 1.0,
            sandwich_density_balance: 1.0,
            sandwich_base_layers: 1.5,
            darkroom_enlarger_comp_ev: 1.0,
            paper_split_ratio: 0.5,
            fit_mode: DoubleExposureFitMode::Cover,
            offset_x: 0.0,
            offset_y: 0.0,
            scale: 1.0,
            rotation_deg: 0.0,
            flip_horizontal: false,
            flip_vertical: false,
            exp2_softness_sigma: 0.0,
            splitzer_mode: SplitzerMode::Off,
            splitzer_position: 0.5,
            splitzer_feather: 0.08,
            splitzer_swap: false,
        }
    }
}

impl DoubleExposureParams {
    /// Sanitize all floating-point parameters against `NaN`/`Inf` and enforce physical bounds.
    pub fn sanitized(&self) -> Self {
        #[inline]
        fn fin(v: f32, default: f32, lo: f32, hi: f32) -> f32 {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                default
            }
        }
        Self {
            active: self.active,
            preset_id: self.preset_id.clone(),
            mode: self.mode,
            swap_exposures: self.swap_exposures,
            exp1_ev: fin(self.exp1_ev, -1.0, -3.0, 2.0),
            exp2_ev: fin(self.exp2_ev, -1.0, -3.0, 2.0),
            auto_balance_ev: self.auto_balance_ev,
            sdr_highlight_expand: fin(self.sdr_highlight_expand, 0.35, 0.0, 1.0),
            intermittency_decay: fin(self.intermittency_decay, 0.08, 0.0, 0.65),
            reciprocity_p: fin(self.reciprocity_p, 1.0, 0.75, 1.0),
            clayden_desensitize: fin(self.clayden_desensitize, 0.0, 0.0, 0.85),
            pre_flash_fog: fin(self.pre_flash_fog, 0.0, 0.0, 0.08),
            redscale_exp2: fin(self.redscale_exp2, 0.0, 0.0, 1.0),
            exp1_filter: self.exp1_filter,
            exp1_filter_strength: fin(self.exp1_filter_strength, 0.85, 0.0, 1.0),
            exp2_filter: self.exp2_filter,
            exp2_filter_strength: fin(self.exp2_filter_strength, 0.85, 0.0, 1.0),
            filter_factor_comp: self.filter_factor_comp,
            second_film_profile: self
                .second_film_profile
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            exp2_density_gamma: fin(self.exp2_density_gamma, 1.0, 0.65, 1.45),
            sandwich_density_balance: fin(self.sandwich_density_balance, 1.0, 0.25, 1.75),
            sandwich_base_layers: fin(self.sandwich_base_layers, 1.5, 1.0, 2.0),
            darkroom_enlarger_comp_ev: fin(self.darkroom_enlarger_comp_ev, 1.0, -2.0, 3.0),
            paper_split_ratio: fin(self.paper_split_ratio, 0.5, 0.1, 0.9),
            fit_mode: self.fit_mode,
            offset_x: fin(self.offset_x, 0.0, -0.5, 0.5),
            offset_y: fin(self.offset_y, 0.0, -0.5, 0.5),
            scale: fin(self.scale, 1.0, 0.5, 2.0),
            rotation_deg: fin(self.rotation_deg, 0.0, -180.0, 180.0),
            flip_horizontal: self.flip_horizontal,
            flip_vertical: self.flip_vertical,
            exp2_softness_sigma: fin(self.exp2_softness_sigma, 0.0, 0.0, 8.0),
            splitzer_mode: self.splitzer_mode,
            splitzer_position: fin(self.splitzer_position, 0.5, 0.1, 0.9),
            splitzer_feather: fin(self.splitzer_feather, 0.08, 0.0, 0.45),
            splitzer_swap: self.splitzer_swap,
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
fn default_true() -> bool {
    true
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
    /// Whether the Spektrafilm film/paper emulation stage is active.
    /// `false` leaves imported photos 100% untouched ("Original / Kein Film") while still allowing
    /// standalone use of Vintage Bokeh, CA, Light Leaks, Scratches, or LUTs.
    /// Defaults to `true` for full backwards compatibility with saved v1 recipes & CLI/MCP calls.
    #[serde(default = "default_true")]
    pub film_active: bool,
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
    /// Virtual cinema DI scanner: for negative stocks, invert the developed dye
    /// density into a positive scan instead of optically printing onto paper or
    /// cinema print film. Ignored for positive/reversal films; opt-in.
    #[serde(default)]
    pub direct_negative_scan: bool,
    /// Expert cross-process override: allow printing positive slide film onto negative print paper.
    pub force_print_positive: bool,
    pub runtime: RuntimeParams,
    #[serde(default)]
    pub rotation: Rotation90,
    #[serde(default)]
    pub crop: CropParams,
    pub preconditioning: PreConditioningParams,
    pub vintage_bokeh: VintageBokehParams,
    #[serde(default)]
    pub creative_optics: CreativeOpticsParams,
    pub chromatic_aberration: ChromaticAberrationParams,
    pub analog_defects: AnalogDefectsParams,
    #[serde(default)]
    pub analog_video: AnalogVideoParams,
    #[serde(default)]
    pub darkroom_toning: DarkroomToningParams,
    pub paper_frame: PaperFrameParams,
    pub grain_style: GrainStyleParams,
    pub scanner_fx: ScannerFxParams,
    pub lut: LutStageParams,
    pub reference_grade: ReferenceGradeParams,
    pub double_exposure: DoubleExposureParams,
    pub export: ExportParams,
}

impl Default for StudioRecipe {
    fn default() -> Self {
        Self {
            schema_version: RECIPE_SCHEMA_VERSION,
            name: default_recipe_name(),
            mode: WorkflowMode::Spektrafilm,
            film_active: true,
            input_color_space_override: None,
            film_profile: default_film_profile(),
            print_profile: None,
            scan_film: false,
            direct_negative_scan: false,
            force_print_positive: false,
            runtime: RuntimeParams::default(),
            rotation: Rotation90::Deg0,
            crop: CropParams::default(),
            preconditioning: PreConditioningParams::default(),
            vintage_bokeh: VintageBokehParams::default(),
            creative_optics: CreativeOpticsParams::default(),
            chromatic_aberration: ChromaticAberrationParams::default(),
            analog_defects: AnalogDefectsParams::default(),
            analog_video: AnalogVideoParams::default(),
            darkroom_toning: DarkroomToningParams::default(),
            paper_frame: PaperFrameParams::default(),
            grain_style: GrainStyleParams::default(),
            scanner_fx: ScannerFxParams::default(),
            lut: LutStageParams::default(),
            reference_grade: ReferenceGradeParams::default(),
            double_exposure: DoubleExposureParams::default(),
            export: ExportParams::default(),
        }
    }
}

impl StudioRecipe {
    /// Clean neutral state for freshly imported images: no film stock, no auto-exposure, no FX.
    /// Output pixels are bit-identical to the imported original until the user chooses a film or effect.
    pub fn neutral_original() -> Self {
        let mut r = Self::default();
        r.name = "Original".to_string();
        r.mode = WorkflowMode::Spektrafilm;
        r.film_active = false;
        r.rotation = Rotation90::Deg0;
        r.crop = CropParams::default();
        r.vintage_bokeh.active = false;
        r.creative_optics = CreativeOpticsParams::default();
        r.chromatic_aberration.active = false;
        r.analog_defects.light_leaks.active = false;
        r.analog_defects.scratches.active = false;
        r.analog_defects.textures = AnalogTextureParams::default();
        r.analog_video.enabled = false;
        r.darkroom_toning = DarkroomToningParams::default();
        r.paper_frame.active = false;
        r.preconditioning = PreConditioningParams::default();
        r.scanner_fx = ScannerFxParams::default();
        r.reference_grade = ReferenceGradeParams::default();
        r.double_exposure = DoubleExposureParams::default();
        r
    }

    /// True when rendering this recipe performs zero color/spatial modification of the input image.
    pub fn is_pure_passthrough(&self) -> bool {
        let no_film_or_lut = match self.mode {
            WorkflowMode::Spektrafilm => !self.film_active,
            WorkflowMode::SpektrafilmPlusLut => !self.film_active && self.lut.lut_id.is_none(),
            WorkflowMode::LutPlusAnalogOptics => false,
        };
        no_film_or_lut
            && self.rotation.is_identity()
            && !self.crop.is_active()
            && self.preconditioning.softening_sigma <= 0.05
            && self.preconditioning.highlight_headroom <= 0.001
            && !self.vintage_bokeh.active
            && !self.creative_optics.is_effective()
            && !self.chromatic_aberration.active
            && !self.analog_defects.light_leaks.active
            && !self.analog_defects.scratches.active
            && !self.analog_defects.textures.active
            && !self.analog_video.is_active()
            && !self.darkroom_toning.is_effective()
            && !self.paper_frame.active
            && self.scanner_fx.light_noise_amount <= 0.0005
            && self.scanner_fx.shadow_noise_amount <= 0.0005
            && !self.reference_grade.is_effective()
            && !self.double_exposure.active
    }

    /// Roll fresh random seeds for any defect stage whose `auto_randomize_seed` is enabled.
    pub fn randomize_defect_seeds(&mut self) {
        if self.analog_defects.scratches.auto_randomize_seed {
            self.analog_defects.scratches.seed = fresh_random_seed();
        }
        if self.analog_defects.light_leaks.auto_randomize_seed {
            self.analog_defects.light_leaks.seed = fresh_random_seed();
        }
        if self.analog_defects.textures.auto_randomize_seed {
            self.analog_defects.textures.seed = fresh_random_seed();
        }
        self.scanner_fx.seed = fresh_random_seed();
    }

    /// Return a batch-ready copy whose defect seeds are deterministically salted by `file_key`
    /// whenever `auto_randomize_seed` is enabled, keeping each batch photo unique yet reproducible.
    pub fn with_batch_file_seed(&self, file_key: &str) -> Self {
        let mut out = self.clone();
        if out.analog_defects.scratches.auto_randomize_seed {
            out.analog_defects.scratches.seed =
                derive_batch_seed(out.analog_defects.scratches.seed, file_key);
        }
        if out.analog_defects.light_leaks.auto_randomize_seed {
            out.analog_defects.light_leaks.seed =
                derive_batch_seed(out.analog_defects.light_leaks.seed, file_key);
        }
        if out.analog_defects.textures.auto_randomize_seed {
            out.analog_defects.textures.seed =
                derive_batch_seed(out.analog_defects.textures.seed, file_key);
        }
        out
    }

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
