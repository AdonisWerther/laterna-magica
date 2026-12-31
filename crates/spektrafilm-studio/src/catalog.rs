use serde::{Deserialize, Serialize};
use spektrafilm_core::profile::Profile;

use crate::recipe::{
    AnalogTextureParams, BokehStyle, ChromaticAberrationParams, CropAspectPreset,
    DarkroomToningParams, DefectPolarity, DoubleExposureMode, DoubleExposureParams,
    FrameAspectRatio, FrameColorMode, FrameFitMode, LightLeakEdge, LightLeakParams,
    LightLeakStyle, OpticalColorFilter, PaperFrameParams, PaperFrameStyle, PaperSurfaceFinish,
    ScannerFxParams, ScratchDustParams, SplitzerMode, StudioRecipe, VintageBokehParams,
    WorkflowMode,
};

/// Rich metadata for a film or print profile, safe to serialize across GUI, CLI, MCP, and Android FFI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileSummary {
    pub id: String,
    pub display_name: String,
    pub film_type: String,
    pub channel_model: String,
    pub usage: String,
    pub support: String,
    pub stage: String,
    pub target_print: Option<String>,
    pub development_times: Vec<f64>,
    pub is_positive: bool,
    pub is_bw: bool,
    pub is_paper_or_print: bool,
    pub is_user_override: bool,
    pub is_approximate: bool,
    pub antihalation: String,
}

impl ProfileSummary {
    pub fn from_profile(id: String, prof: &Profile, is_user_override: bool) -> Self {
        let display_name = prof
            .info
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| prettify_profile_id(&id));
        let is_paper_or_print = prof.is_paper() || prof.is_printing();
        Self {
            id,
            display_name,
            film_type: prof.info.film_type.clone(),
            channel_model: prof.info.channel_model.clone(),
            usage: prof.info.usage.clone(),
            support: prof.info.support.clone(),
            stage: prof.info.stage.clone(),
            target_print: prof.info.target_print.clone(),
            development_times: prof.data.development_time.clone(),
            is_positive: prof.is_positive(),
            is_bw: prof.is_bw(),
            is_paper_or_print,
            is_user_override,
            is_approximate: prof.is_approximate(),
            antihalation: prof.info.antihalation.clone(),
        }
    }

    pub fn badge_key(&self) -> &'static str {
        if self.is_paper_or_print {
            if self.support.eq_ignore_ascii_case("paper") {
                "paper"
            } else {
                "cine_print"
            }
        } else if self.is_bw && self.is_positive {
            "bw_slide"
        } else if self.is_bw {
            "bw"
        } else if self.is_positive {
            "slide"
        } else if self.usage.eq_ignore_ascii_case("cinema")
            || self.usage.eq_ignore_ascii_case("cine")
            || self.id.contains("vision3")
            || self.id.contains("verita")
            || self.id.contains("eterna")
            || self.id.contains("exr_")
            || self.id.contains("f64d")
            || self.id.contains("reala_500d")
        {
            "cinema"
        } else {
            "negative"
        }
    }

    pub fn category_key(&self) -> &'static str {
        if self.is_paper_or_print {
            "paper_print"
        } else if self.is_bw {
            "bw"
        } else if self.is_positive {
            "slide"
        } else if self.usage.eq_ignore_ascii_case("cinema")
            || self.usage.eq_ignore_ascii_case("cine")
            || self.id.contains("vision3")
            || self.id.contains("verita")
            || self.id.contains("eterna")
            || self.id.contains("exr_")
            || self.id.contains("f64d")
            || self.id.contains("reala_500d")
        {
            "cinema"
        } else {
            "color_negative"
        }
    }

    pub fn badge(&self) -> &'static str {
        if self.is_paper_or_print {
            if self.support.eq_ignore_ascii_case("paper") {
                "PAPIER"
            } else {
                "KINO-PRINT"
            }
        } else if self.is_bw && self.is_positive {
            "S/W DIA"
        } else if self.is_bw {
            "S/W"
        } else if self.is_positive {
            "DIA"
        } else if self.usage.eq_ignore_ascii_case("cinema")
            || self.usage.eq_ignore_ascii_case("cine")
            || self.id.contains("vision3")
            || self.id.contains("verita")
            || self.id.contains("eterna")
            || self.id.contains("exr_")
            || self.id.contains("f64d")
            || self.id.contains("reala_500d")
        {
            "KINO"
        } else {
            "NEGATIV"
        }
    }

    pub fn category(&self) -> &'static str {
        if self.is_paper_or_print {
            "Papier & Print"
        } else if self.is_bw {
            "Schwarz-Weiß"
        } else if self.is_positive {
            "Dia / Positiv"
        } else if self.usage.eq_ignore_ascii_case("cinema")
            || self.usage.eq_ignore_ascii_case("cine")
            || self.id.contains("vision3")
            || self.id.contains("verita")
            || self.id.contains("eterna")
            || self.id.contains("exr_")
            || self.id.contains("f64d")
            || self.id.contains("reala_500d")
        {
            "Kino (Motion Picture)"
        } else {
            "Farbnegativ"
        }
    }
}

pub fn prettify_profile_id(id: &str) -> String {
    id.split('_')
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Physical analog film gauge presets (long edge in mm, governing grain, halation, scatter, and optical MTF).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilmFormatPreset {
    pub id: String,
    pub label: String,
    pub short_label: String,
    pub width_mm: f32,
    /// Authentic optical film-plane lens softness in µm for small-format lenses (0.0 for 35mm+).
    #[serde(default)]
    pub recommended_lens_blur_um: f32,
    pub aspect_hint: String,
    pub description: String,
}

pub fn film_format_presets() -> Vec<FilmFormatPreset> {
    vec![
        FilmFormatPreset {
            id: "8mm".into(),
            label: "8mm (Regular 8)".into(),
            short_label: "8mm".into(),
            width_mm: 4.8,
            recommended_lens_blur_um: 5.5,
            aspect_hint: "4:3".into(),
            description: "Klassischer Normal-8-Schmalfilm — weiche Schmalfilm-Optik, grobe Farbwolken & starke Halation.".into(),
        },
        FilmFormatPreset {
            id: "super8".into(),
            label: "Super 8".into(),
            short_label: "Super 8".into(),
            width_mm: 5.79,
            recommended_lens_blur_um: 4.5,
            aspect_hint: "4:3".into(),
            description: "Kodak Super-8-Format (5,79 mm Bildbreite) — ausgeprägtes Cine-Korn & weiche Mikrokontraste.".into(),
        },
        FilmFormatPreset {
            id: "16mm".into(),
            label: "16mm Cine".into(),
            short_label: "16mm".into(),
            width_mm: 10.26,
            recommended_lens_blur_um: 3.0,
            aspect_hint: "4:3".into(),
            description: "Standard-16mm-Film (10,26 mm) — authentische Dokumentarfilm-Textur & organische Auflösung.".into(),
        },
        FilmFormatPreset {
            id: "super16".into(),
            label: "Super 16".into(),
            short_label: "Super 16".into(),
            width_mm: 12.52,
            recommended_lens_blur_um: 2.2,
            aspect_hint: "1.66:1".into(),
            description: "Super-16-Kinoformat (12,52 mm) — beliebter Indie-Film-Look mit sichtbarer Struktur.".into(),
        },
        FilmFormatPreset {
            id: "half35".into(),
            label: "35mm Halbformat".into(),
            short_label: "Halb".into(),
            width_mm: 24.0,
            recommended_lens_blur_um: 1.0,
            aspect_hint: "3:4".into(),
            description: "Halbformat 18×24 mm (Olympus Pen / Pentax 17) — lebendiges Korn & Kompaktkamera-Charakter.".into(),
        },
        FilmFormatPreset {
            id: "super35".into(),
            label: "Super 35 (Cine)".into(),
            short_label: "Super 35".into(),
            width_mm: 24.89,
            recommended_lens_blur_um: 0.6,
            aspect_hint: "1.85:1".into(),
            description: "Kino-35mm (24,89 mm, 4-perf / 3-perf) — klassischer Hollywood-Kinolook.".into(),
        },
        FilmFormatPreset {
            id: "35mm".into(),
            label: "35mm Kleinbild".into(),
            short_label: "35mm".into(),
            width_mm: 36.0,
            recommended_lens_blur_um: 0.0,
            aspect_hint: "3:2".into(),
            description: "Standard-Kleinbild 24×36 mm — ausgewogene analoge Schärfe & feines Korn.".into(),
        },
        FilmFormatPreset {
            id: "mf645".into(),
            label: "Mittelformat 6×4,5 / 6×6".into(),
            short_label: "6×6".into(),
            width_mm: 56.0,
            recommended_lens_blur_um: 0.0,
            aspect_hint: "1:1 / 4:3".into(),
            description: "120er Rollfilm (56 mm) — feinere Körnung & ruhige Tonwertübergänge.".into(),
        },
        FilmFormatPreset {
            id: "mf67".into(),
            label: "Mittelformat 6×7".into(),
            short_label: "6×7".into(),
            width_mm: 70.0,
            recommended_lens_blur_um: 0.0,
            aspect_hint: "7:6".into(),
            description: "Mamiya RZ67 / Pentax 67 Format (70 mm) — hohe Detailtiefe & sanfte Textur.".into(),
        },
        FilmFormatPreset {
            id: "mf69".into(),
            label: "Mittelformat 6×9".into(),
            short_label: "6×9".into(),
            width_mm: 84.0,
            recommended_lens_blur_um: 0.0,
            aspect_hint: "3:2".into(),
            description: "Fuji GW690 Format (84 mm) — extrem feines Korn bei voller 3:2-Proportion.".into(),
        },
        FilmFormatPreset {
            id: "lf45".into(),
            label: "Großformat 4×5\"".into(),
            short_label: "4×5\"".into(),
            width_mm: 120.0,
            recommended_lens_blur_um: 0.0,
            aspect_hint: "5:4".into(),
            description: "Planfilm 4×5 Zoll (120 mm) — minimalstes Korn & maximale Auflösung.".into(),
        },
        FilmFormatPreset {
            id: "lf810".into(),
            label: "Großformat 8×10\"".into(),
            short_label: "8×10\"".into(),
            width_mm: 240.0,
            recommended_lens_blur_um: 0.0,
            aspect_hint: "5:4".into(),
            description: "Planfilm 8×10 Zoll (240 mm) — nahezu kornfreier Kontaktabzug-Charakter.".into(),
        },
    ]
}

/// Curated lab scanner simulation presets combining optical blur, USM sharpening, glare, and scan light noise.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannerPreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub lens_blur: f32,
    pub unsharp_mask: [f32; 2],
    pub white_correction: bool,
    pub black_correction: bool,
    pub white_level: f32,
    pub black_level: f32,
    pub glare_active: bool,
    pub glare_percent: f32,
    pub glare_roughness: f32,
    pub glare_blur: f32,
    pub scanner_fx: ScannerFxParams,
}

pub fn scanner_presets() -> Vec<ScannerPreset> {
    vec![
        ScannerPreset {
            id: "neutral".into(),
            label: "Neutral (Spektrafilm Standard)".into(),
            description: "Physikalischer Referenz-Scan ohne zusätzliches Scanner-Rauschen.".into(),
            lens_blur: 0.0,
            unsharp_mask: [0.7, 0.7],
            white_correction: false,
            black_correction: false,
            white_level: 0.98,
            black_level: 0.01,
            glare_active: true,
            glare_percent: 0.03,
            glare_roughness: 0.7,
            glare_blur: 0.5,
            scanner_fx: ScannerFxParams::default(),
        },
        ScannerPreset {
            id: "noritsu".into(),
            label: "Noritsu HS-1800".into(),
            description: "Klarer Labor-Scan mit feiner USM-Kante, sauberem Schwarzpunkt und minimalem Photon-Rauschen.".into(),
            lens_blur: 0.15,
            unsharp_mask: [0.65, 0.85],
            white_correction: false,
            black_correction: false,
            white_level: 0.985,
            black_level: 0.008,
            glare_active: true,
            glare_percent: 0.02,
            glare_roughness: 0.6,
            glare_blur: 0.4,
            scanner_fx: ScannerFxParams {
                preset_id: "noritsu".into(),
                light_noise_amount: 0.05,
                shadow_noise_amount: 0.04,
                chroma_noise_ratio: 0.35,
                seed: 1337,
            },
        },
        ScannerPreset {
            id: "frontier".into(),
            label: "Fujifilm Frontier SP-3000".into(),
            description: "Kontrastreicher Minilab-Scan mit markanter Mikroschärfe, leichtem Streulicht und organischem Scan-Rauschen.".into(),
            lens_blur: 0.25,
            unsharp_mask: [0.85, 1.05],
            white_correction: false,
            black_correction: false,
            white_level: 0.99,
            black_level: 0.012,
            glare_active: true,
            glare_percent: 0.045,
            glare_roughness: 0.85,
            glare_blur: 0.6,
            scanner_fx: ScannerFxParams {
                preset_id: "frontier".into(),
                light_noise_amount: 0.09,
                shadow_noise_amount: 0.08,
                chroma_noise_ratio: 0.25,
                seed: 1337,
            },
        },
        ScannerPreset {
            id: "flextight".into(),
            label: "Hasselblad Flextight X5".into(),
            description: "Virtueller Trommelscanner — gestochen scharfe Optik ohne künstliche Überschärfung.".into(),
            lens_blur: 0.0,
            unsharp_mask: [0.45, 0.35],
            white_correction: false,
            black_correction: false,
            white_level: 0.99,
            black_level: 0.005,
            glare_active: true,
            glare_percent: 0.01,
            glare_roughness: 0.4,
            glare_blur: 0.3,
            scanner_fx: ScannerFxParams {
                preset_id: "flextight".into(),
                light_noise_amount: 0.025,
                shadow_noise_amount: 0.02,
                chroma_noise_ratio: 0.2,
                seed: 1337,
            },
        },
        ScannerPreset {
            id: "flatbed".into(),
            label: "Flachbett-Scanner (Epson V850)".into(),
            description: "Weichere Glasplatten-Optik, sichtbares Streulicht und leichtes Schattenrauschen.".into(),
            lens_blur: 0.70,
            unsharp_mask: [1.1, 0.55],
            white_correction: false,
            black_correction: false,
            white_level: 0.97,
            black_level: 0.018,
            glare_active: true,
            glare_percent: 0.075,
            glare_roughness: 0.95,
            glare_blur: 0.9,
            scanner_fx: ScannerFxParams {
                preset_id: "flatbed".into(),
                light_noise_amount: 0.14,
                shadow_noise_amount: 0.14,
                chroma_noise_ratio: 0.45,
                seed: 1337,
            },
        },
        ScannerPreset {
            id: "telecine".into(),
            label: "16mm / 8mm Telecine Scan".into(),
            description: "Authentischer Schmalfilm-Abtaster mit weicher Optik, spürbarem Lichtrauschen und filmischem Glare.".into(),
            lens_blur: 0.60,
            unsharp_mask: [0.9, 0.35],
            white_correction: false,
            black_correction: false,
            white_level: 0.96,
            black_level: 0.02,
            glare_active: true,
            glare_percent: 0.09,
            glare_roughness: 1.1,
            glare_blur: 0.8,
            scanner_fx: ScannerFxParams {
                preset_id: "telecine".into(),
                light_noise_amount: 0.22,
                shadow_noise_amount: 0.20,
                chroma_noise_ratio: 0.40,
                seed: 1337,
            },
        },
    ]
}

impl ScannerPreset {
    pub fn apply_to_recipe(&self, recipe: &mut StudioRecipe) {
        recipe.runtime.scanner.lens_blur = self.lens_blur;
        recipe.runtime.scanner.unsharp_mask = self.unsharp_mask;
        recipe.runtime.scanner.white_correction = self.white_correction;
        recipe.runtime.scanner.black_correction = self.black_correction;
        recipe.runtime.scanner.white_level = self.white_level;
        recipe.runtime.scanner.black_level = self.black_level;
        recipe.runtime.film_render.glare.active = self.glare_active;
        recipe.runtime.film_render.glare.percent = self.glare_percent;
        recipe.runtime.film_render.glare.roughness = self.glare_roughness;
        recipe.runtime.film_render.glare.blur = self.glare_blur;
        recipe.runtime.print_render.glare.active = self.glare_active;
        recipe.runtime.print_render.glare.percent = self.glare_percent;
        recipe.runtime.print_render.glare.roughness = self.glare_roughness;
        recipe.runtime.print_render.glare.blur = self.glare_blur;
        recipe.scanner_fx = self.scanner_fx.clone();
    }
}

/// Curated vintage lens bokeh presets (Helios 44-2, Petzval 85, Trioplan, Anamorphic, Fast 50mm f/1.1).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BokehPreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub params: VintageBokehParams,
}

pub fn bokeh_presets() -> Vec<BokehPreset> {
    vec![
        BokehPreset {
            id: "off".into(),
            label: "Aus".into(),
            description: "Kein zusätzliches Vintage-/Swirly-Bokeh (Originalschärfe des Fotos).".into(),
            params: VintageBokehParams {
                active: false,
                ..VintageBokehParams::default()
            },
        },
        BokehPreset {
            id: "helios_44_2".into(),
            label: "Helios 44-2 (58mm Swirl)".into(),
            description: "Klassischer Biotar/Helios-Katzenaugen-Swirl mit scharfem Kern und deutlicher Rand-Vignettierung.".into(),
            params: VintageBokehParams {
                active: true,
                style: BokehStyle::HeliosSwirl,
                focus_radius: 0.22,
                falloff: 0.34,
                blur_strength: 0.018,
                swirl_amount: 0.85,
                ring_strength: 0.22,
                highlight_boost: 0.80,
                anamorphic_squeeze: 1.0,
                optical_vignette: 0.16,
                ..VintageBokehParams::default()
            },
        },
        BokehPreset {
            id: "petzval_85".into(),
            label: "Petzval 85mm f/2.2".into(),
            description: "Starke Bildfeldwölbung mit kleinem süßem Zentrum und dramatischem Swirl bis in die Ecken.".into(),
            params: VintageBokehParams {
                active: true,
                style: BokehStyle::Petzval,
                focus_radius: 0.16,
                falloff: 0.28,
                blur_strength: 0.022,
                swirl_amount: 0.96,
                ring_strength: 0.30,
                highlight_boost: 0.95,
                anamorphic_squeeze: 1.0,
                optical_vignette: 0.22,
                ..VintageBokehParams::default()
            },
        },
        BokehPreset {
            id: "trioplan_100".into(),
            label: "Trioplan 100mm (Seifenblasen)".into(),
            description: "Meyer-Optik Seifenblasen-Bokeh mit scharf umrandeten, hellen Lichtringen.".into(),
            params: VintageBokehParams {
                active: true,
                style: BokehStyle::SoapBubble,
                focus_radius: 0.24,
                falloff: 0.30,
                blur_strength: 0.017,
                swirl_amount: 0.35,
                ring_strength: 0.92,
                highlight_boost: 1.25,
                anamorphic_squeeze: 1.0,
                optical_vignette: 0.08,
                ..VintageBokehParams::default()
            },
        },
        BokehPreset {
            id: "anamorphic_2x".into(),
            label: "Anamorph 2× Oval".into(),
            description: "Kino-Anamorphot mit vertikal ovalen Bokeh-Scheiben und sanftem Randabfall.".into(),
            params: VintageBokehParams {
                active: true,
                style: BokehStyle::Anamorphic,
                focus_radius: 0.25,
                falloff: 0.34,
                blur_strength: 0.016,
                swirl_amount: 0.42,
                ring_strength: 0.12,
                highlight_boost: 0.85,
                anamorphic_squeeze: 1.85,
                optical_vignette: 0.14,
                ..VintageBokehParams::default()
            },
        },
        BokehPreset {
            id: "fast_50_f11".into(),
            label: "Fast 50mm f/1.1 Vintage".into(),
            description: "Cremige sphärische Aberration mit weichem Glühen und moderatem Katzenaugen-Bokeh.".into(),
            params: VintageBokehParams {
                active: true,
                style: BokehStyle::SoftVintage,
                focus_radius: 0.26,
                falloff: 0.36,
                blur_strength: 0.015,
                swirl_amount: 0.52,
                ring_strength: -0.35,
                highlight_boost: 0.55,
                anamorphic_squeeze: 1.0,
                optical_vignette: 0.18,
                ..VintageBokehParams::default()
            },
        },
    ]
}

impl BokehPreset {
    pub fn apply_to_recipe(&self, recipe: &mut StudioRecipe) {
        // Preserve user's chosen focus point, depth source, and depth plane when switching lens styles
        let prev_fx = recipe.vintage_bokeh.focus_x;
        let prev_fy = recipe.vintage_bokeh.focus_y;
        let prev_src = recipe.vintage_bokeh.depth_source;
        let prev_depth = recipe.vintage_bokeh.focus_depth;
        let prev_inv = recipe.vintage_bokeh.invert_depth;
        recipe.vintage_bokeh = self.params.clone();
        recipe.vintage_bokeh.focus_x = prev_fx;
        recipe.vintage_bokeh.focus_y = prev_fy;
        recipe.vintage_bokeh.depth_source = prev_src;
        recipe.vintage_bokeh.focus_depth = prev_depth;
        recipe.vintage_bokeh.invert_depth = prev_inv;
    }
}

/// Curated realistic Chromatic Aberration presets.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaPreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub params: ChromaticAberrationParams,
}

pub fn ca_presets() -> Vec<CaPreset> {
    vec![
        CaPreset {
            id: "neutral".into(),
            label: "Aus".into(),
            description: "Keine zusätzliche chromatische Aberration.".into(),
            params: ChromaticAberrationParams {
                active: false,
                preset_id: "neutral".into(),
                ..ChromaticAberrationParams::default()
            },
        },
        CaPreset {
            id: "subtle_vintage".into(),
            label: "Dezent (Vintage)".into(),
            description: "Feine spektrale Randdispersion wie bei vergüteten 70er-Jahre Festbrennweiten.".into(),
            params: ChromaticAberrationParams {
                active: true,
                preset_id: "subtle_vintage".into(),
                lateral_strength: 0.24,
                red_cyan: 0.80,
                blue_yellow: -0.90,
                radial_power: 2.2,
                axial_strength: 0.18,
                axial_threshold: 0.52,
                axial_purple_green: -0.20,
                center_x: 0.5,
                center_y: 0.5,
            },
        },
        CaPreset {
            id: "helios_m42".into(),
            label: "Helios / M42 Klassik".into(),
            description: "Charakteristische M42-Randdispersion mit spürbarem Rot/Cyan- und Blau/Gelb-Saum.".into(),
            params: ChromaticAberrationParams {
                active: true,
                preset_id: "helios_m42".into(),
                lateral_strength: 0.45,
                red_cyan: 0.90,
                blue_yellow: -1.0,
                radial_power: 2.0,
                axial_strength: 0.34,
                axial_threshold: 0.45,
                axial_purple_green: -0.30,
                center_x: 0.5,
                center_y: 0.5,
            },
        },
        CaPreset {
            id: "fast50_loca".into(),
            label: "Fast 50mm f/1.1 (Purple Fringe)".into(),
            description: "Ausgeprägte longitudinale Aberration (LoCA) an harten Spitzlichtern & Kontrastkanten.".into(),
            params: ChromaticAberrationParams {
                active: true,
                preset_id: "fast50_loca".into(),
                lateral_strength: 0.28,
                red_cyan: 0.70,
                blue_yellow: -0.85,
                radial_power: 2.1,
                axial_strength: 0.72,
                axial_threshold: 0.38,
                axial_purple_green: -0.55,
                center_x: 0.5,
                center_y: 0.5,
            },
        },
        CaPreset {
            id: "lomo_heavy".into(),
            label: "Lomo / Kompaktkamera".into(),
            description: "Kräftige, leicht dezentrierte Lomo-Dispersion bis tief ins Bildfeld.".into(),
            params: ChromaticAberrationParams {
                active: true,
                preset_id: "lomo_heavy".into(),
                lateral_strength: 0.78,
                red_cyan: 1.0,
                blue_yellow: -1.0,
                radial_power: 1.65,
                axial_strength: 0.48,
                axial_threshold: 0.42,
                axial_purple_green: -0.15,
                center_x: 0.47,
                center_y: 0.52,
            },
        },
    ]
}

impl CaPreset {
    pub fn apply_to_recipe(&self, recipe: &mut StudioRecipe) {
        recipe.chromatic_aberration = self.params.clone();
    }
}

/// Curated camera light-leak presets (pre-film additive spectral stray light).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LightLeakPreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub params: LightLeakParams,
}

pub fn light_leak_presets() -> Vec<LightLeakPreset> {
    vec![
        LightLeakPreset {
            id: "off".into(),
            label: "Aus".into(),
            description: "Keine Kamera-Lichtlecks.".into(),
            params: LightLeakParams {
                active: false,
                preset_id: "off".into(),
                ..LightLeakParams::default()
            },
        },
        LightLeakPreset {
            id: "backdoor_right".into(),
            label: "Rückwand Rechts".into(),
            description: "Klassischer orangeroter Lichteinfall durch poröse Schaumdichtung am rechten Rand.".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "backdoor_right".into(),
                edge: LightLeakEdge::Right,
                intensity: 0.72,
                position: 0.48,
                width: 0.28,
                warmth: -0.25,
                flare_spread: 0.30,
                organic_roughness: 0.58,
                seed: 4207,
                auto_randomize_seed: true,
                ..LightLeakParams::default()
            },
        },
        LightLeakPreset {
            id: "hinge_left".into(),
            label: "Scharnier-Balken".into(),
            description: "Vertikaler feuriger Lichtstreifen vom Rückwand-Scharnier (klassischer 35mm-Look).".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "hinge_left".into(),
                edge: LightLeakEdge::VerticalHingeBand,
                intensity: 0.85,
                position: 0.16,
                width: 0.18,
                warmth: -0.45,
                flare_spread: 0.38,
                organic_roughness: 0.45,
                seed: 7319,
                auto_randomize_seed: true,
                ..LightLeakParams::default()
            },
        },
        LightLeakPreset {
            id: "sprocket_burn".into(),
            label: "Perforation Oben/Unten".into(),
            description: "Rhythmischer Lichteinfall durch die Filmperforation am oberen und unteren Rand.".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "sprocket_burn".into(),
                edge: LightLeakEdge::SprocketEdge,
                intensity: 0.65,
                position: 0.5,
                width: 0.22,
                warmth: 0.15,
                flare_spread: 0.25,
                organic_roughness: 0.50,
                seed: 2089,
                auto_randomize_seed: true,
                ..LightLeakParams::default()
            },
        },
        LightLeakPreset {
            id: "warm_corner".into(),
            label: "Goldene Ecke".into(),
            description: "Weicher bernstein-goldener Lichtschleier aus der oberen linken Ecke.".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "warm_corner".into(),
                edge: LightLeakEdge::CornerTopLeft,
                intensity: 0.62,
                position: 0.35,
                width: 0.42,
                warmth: 0.45,
                flare_spread: 0.45,
                organic_roughness: 0.65,
                seed: 5511,
                auto_randomize_seed: true,
                ..LightLeakParams::default()
            },
        },
        LightLeakPreset {
            id: "cinema_cloud".into(),
            label: "Kino-Wolke (Subtil)".into(),
            description: "Sanfter, organischer Rot-Amber-Streulichtschleier am unteren Bildrand.".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "cinema_cloud".into(),
                edge: LightLeakEdge::Bottom,
                intensity: 0.48,
                position: 0.62,
                width: 0.34,
                warmth: -0.60,
                flare_spread: 0.55,
                organic_roughness: 0.80,
                seed: 8821,
                auto_randomize_seed: true,
                ..LightLeakParams::default()
            },
        },
        LightLeakPreset {
            id: "cinema_door_drift".into(),
            label: "Dichtungs-Drift (Video)".into(),
            description: "Dynamisch atmender und gleitender Streulichteinfall einer lockeren Super-8-/16mm-Kameradichtung.".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "cinema_door_drift".into(),
                style: LightLeakStyle::ClassicWarm,
                edge: LightLeakEdge::Right,
                intensity: 0.78,
                position: 0.48,
                width: 0.30,
                warmth: -0.25,
                flare_spread: 0.36,
                organic_roughness: 0.65,
                seed: 6143,
                auto_randomize_seed: true,
                motion_mode: crate::recipe::LightLeakMotionMode::DoorSealDrift,
                motion_speed: 1.0,
                motion_amount: 0.80,
                motion_phase_sec: 0.0,
                drift_offset: [0.0, 0.0],
            },
        },
        LightLeakPreset {
            id: "cinema_film_burn".into(),
            label: "Film-Burn (Video)".into(),
            description: "Intermittierende, feurige Lichtblitze wie am Anfang oder Ende einer 16mm-/Super-8-Rolle.".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "cinema_film_burn".into(),
                style: LightLeakStyle::ClassicWarm,
                edge: LightLeakEdge::VerticalHingeBand,
                intensity: 0.95,
                position: 0.22,
                width: 0.26,
                warmth: -0.35,
                flare_spread: 0.45,
                organic_roughness: 0.62,
                seed: 9421,
                auto_randomize_seed: true,
                motion_mode: crate::recipe::LightLeakMotionMode::FilmBurnFlash,
                motion_speed: 1.15,
                motion_amount: 0.90,
                motion_phase_sec: 0.0,
                drift_offset: [0.0, 0.0],
            },
        },
        LightLeakPreset {
            id: "white_burn".into(),
            label: "Weiß-Überbelichtung".into(),
            description: "Starke grelle Start-/Endbelichtung einer 35mm-Rolle (DxO-inspiriertes Weiß-Burn).".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "white_burn".into(),
                style: LightLeakStyle::WhiteOverexposure,
                edge: LightLeakEdge::Left,
                intensity: 0.92,
                position: 0.42,
                width: 0.34,
                warmth: 0.65,
                flare_spread: 0.50,
                organic_roughness: 0.55,
                seed: 3107,
                auto_randomize_seed: true,
                ..LightLeakParams::default()
            },
        },
        LightLeakPreset {
            id: "sprocket_flare".into(),
            label: "Perforations-Glühen".into(),
            description: "Periodische, feurige Lichtkegel durch die Transportperforation am oberen und unteren Rand.".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "sprocket_flare".into(),
                style: LightLeakStyle::SprocketHoles,
                edge: LightLeakEdge::SprocketEdge,
                intensity: 0.85,
                position: 0.50,
                width: 0.24,
                warmth: -0.20,
                flare_spread: 0.35,
                organic_roughness: 0.42,
                seed: 4417,
                auto_randomize_seed: true,
                ..LightLeakParams::default()
            },
        },
        LightLeakPreset {
            id: "prism_rainbow".into(),
            label: "Prisma-Spektrum".into(),
            description: "Spektrale 6-Band-Lichtbrechung (Karmesin → Koralle → Amber → Gelb → Rosé → Kobalt).".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "prism_rainbow".into(),
                style: LightLeakStyle::PrismSpectrum,
                edge: LightLeakEdge::CornerTopLeft,
                intensity: 0.68,
                position: 0.30,
                width: 0.46,
                warmth: 0.0,
                flare_spread: 0.52,
                organic_roughness: 0.48,
                seed: 6701,
                auto_randomize_seed: true,
                ..LightLeakParams::default()
            },
        },
        LightLeakPreset {
            id: "soft_haze".into(),
            label: "Sanfter Dunst".into(),
            description: "Großflächiger, dezenter Streulicht-Schleier für nostalgische Low-Contrast-Looks.".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "soft_haze".into(),
                style: LightLeakStyle::SoftHaze,
                edge: LightLeakEdge::Top,
                intensity: 0.56,
                position: 0.50,
                width: 0.58,
                warmth: 0.25,
                flare_spread: 0.68,
                organic_roughness: 0.72,
                seed: 5119,
                auto_randomize_seed: true,
                ..LightLeakParams::default()
            },
        },
        LightLeakPreset {
            id: "corner_flash".into(),
            label: "Ecken-Blitz".into(),
            description: "Harter diagonaler Lichteinfall aus der unteren rechten Ecke.".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "corner_flash".into(),
                style: LightLeakStyle::ClassicWarm,
                edge: LightLeakEdge::CornerBottomRight,
                intensity: 0.88,
                position: 0.65,
                width: 0.36,
                warmth: -0.35,
                flare_spread: 0.42,
                organic_roughness: 0.52,
                seed: 8011,
                auto_randomize_seed: true,
                ..LightLeakParams::default()
            },
        },
        LightLeakPreset {
            id: "dual_burn".into(),
            label: "Doppel-Brand (Prisma)".into(),
            description: "Kräftiges vertikales Lichtband mit prismatischer Farbstreuung.".into(),
            params: LightLeakParams {
                active: true,
                preset_id: "dual_burn".into(),
                style: LightLeakStyle::PrismSpectrum,
                edge: LightLeakEdge::VerticalHingeBand,
                intensity: 0.82,
                position: 0.72,
                width: 0.22,
                warmth: 0.10,
                flare_spread: 0.45,
                organic_roughness: 0.60,
                seed: 9923,
                auto_randomize_seed: true,
                ..LightLeakParams::default()
            },
        },
    ]
}

impl LightLeakPreset {
    pub fn apply_to_recipe(&self, recipe: &mut StudioRecipe) {
        let keep_auto = recipe.analog_defects.light_leaks.auto_randomize_seed;
        let prev_seed = recipe.analog_defects.light_leaks.seed;
        recipe.analog_defects.light_leaks = self.params.clone();
        recipe.analog_defects.light_leaks.auto_randomize_seed = keep_auto;
        if keep_auto {
            recipe.analog_defects.light_leaks.seed = crate::recipe::fresh_random_seed();
        } else {
            recipe.analog_defects.light_leaks.seed = prev_seed;
        }
    }
}

/// Curated procedural film scratches, dust & hair presets.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScratchPreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub params: ScratchDustParams,
}

pub fn scratch_presets() -> Vec<ScratchPreset> {
    vec![
        ScratchPreset {
            id: "off".into(),
            label: "Aus".into(),
            description: "Sauberer Film ohne Kratzer oder Staub.".into(),
            params: ScratchDustParams {
                active: false,
                preset_id: "off".into(),
                ..ScratchDustParams::default()
            },
        },
        ScratchPreset {
            id: "light_archive".into(),
            label: "Leicht Archiviert".into(),
            description: "Sehr dezenter Archiv-Staub und einzelne feine Härchen.".into(),
            params: ScratchDustParams {
                active: true,
                preset_id: "light_archive".into(),
                polarity: DefectPolarity::Auto,
                scratch_density: 0.10,
                scratch_intensity: 0.35,
                scratch_width: 0.80,
                emulsion_color_scratches: 0.30,
                dust_density: 0.28,
                hair_fibers: 0.18,
                seed: 9183,
                auto_randomize_seed: true,
            },
        },
        ScratchPreset {
            id: "pocket_35mm".into(),
            label: "Taschen-Negativ 35mm".into(),
            description: "Authentische Filmpatronen-Längskratzer inkl. farbiger Emulsionsritzer und Staub.".into(),
            params: ScratchDustParams {
                active: true,
                preset_id: "pocket_35mm".into(),
                polarity: DefectPolarity::Auto,
                scratch_density: 0.36,
                scratch_intensity: 0.58,
                scratch_width: 1.0,
                emulsion_color_scratches: 0.55,
                dust_density: 0.42,
                hair_fibers: 0.25,
                seed: 31415,
                auto_randomize_seed: true,
            },
        },
        ScratchPreset {
            id: "projector_8mm".into(),
            label: "8mm Projektor".into(),
            description: "Deutliche vertikale Filmtransport-Kratzer, Staubkörner und Fussel wie aus dem Projektor.".into(),
            params: ScratchDustParams {
                active: true,
                preset_id: "projector_8mm".into(),
                polarity: DefectPolarity::Mixed,
                scratch_density: 0.65,
                scratch_intensity: 0.72,
                scratch_width: 1.35,
                emulsion_color_scratches: 0.50,
                dust_density: 0.62,
                hair_fibers: 0.48,
                seed: 80085,
                auto_randomize_seed: true,
            },
        },
        ScratchPreset {
            id: "heavy_worn".into(),
            label: "Stark Vernutzt".into(),
            description: "Kräftige Kratzer, Emulsionsschäden und dichter Fundstück-Staub.".into(),
            params: ScratchDustParams {
                active: true,
                preset_id: "heavy_worn".into(),
                polarity: DefectPolarity::Mixed,
                scratch_density: 0.88,
                scratch_intensity: 0.82,
                scratch_width: 1.55,
                emulsion_color_scratches: 0.65,
                dust_density: 0.80,
                hair_fibers: 0.65,
                seed: 64209,
                auto_randomize_seed: true,
            },
        },
    ]
}

impl ScratchPreset {
    pub fn apply_to_recipe(&self, recipe: &mut StudioRecipe) {
        let keep_auto = recipe.analog_defects.scratches.auto_randomize_seed;
        let prev_seed = recipe.analog_defects.scratches.seed;
        recipe.analog_defects.scratches = self.params.clone();
        recipe.analog_defects.scratches.auto_randomize_seed = keep_auto;
        if keep_auto {
            recipe.analog_defects.scratches.seed = crate::recipe::fresh_random_seed();
        } else {
            recipe.analog_defects.scratches.seed = prev_seed;
        }
    }
}

/// Curated physical photo-paper frame/border presets including Polaroid 600 & Instax Mini/Square/Wide.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperFramePreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub params: PaperFrameParams,
}

pub fn frame_presets() -> Vec<PaperFramePreset> {
    vec![
        PaperFramePreset {
            id: "off".into(),
            label: "Aus".into(),
            description: "Kein Fotopapier-Rahmen (randloses Bild).".into(),
            params: PaperFrameParams {
                active: false,
                preset_id: "off".into(),
                ..PaperFrameParams::default()
            },
        },
        PaperFramePreset {
            id: "classic_paper".into(),
            label: "Klassisch Fotopapier".into(),
            description: "Feiner Dunkelkammer-Abzugsrand im echten Papierweiß-Ton des gewählten Fotopapiers.".into(),
            params: PaperFrameParams {
                active: true,
                preset_id: "classic_paper".into(),
                style: PaperFrameStyle::Classic,
                aspect_ratio: FrameAspectRatio::Original,
                fit_mode: FrameFitMode::Contain,
                border_thickness: 0.055,
                bottom_chin_extra: 0.0,
                color_mode: FrameColorMode::SelectedPaper,
                custom_color_srgb: [246, 243, 236],
                paper_texture: 0.38,
                inner_bevel: 0.30,
                surface_finish: PaperSurfaceFinish::BarytaFiber,
                seed: 5191,
            },
        },
        PaperFramePreset {
            id: "gallery_baryta".into(),
            label: "Galerie Baryt 4:5".into(),
            description: "Breiter Ausstellungs-Abzug auf Baryt-Papier im klassischen 4:5-Rahmen mit leichtem Unterrand.".into(),
            params: PaperFrameParams {
                active: true,
                preset_id: "gallery_baryta".into(),
                style: PaperFrameStyle::Classic,
                aspect_ratio: FrameAspectRatio::Ratio4x5,
                fit_mode: FrameFitMode::Contain,
                border_thickness: 0.11,
                bottom_chin_extra: 0.04,
                color_mode: FrameColorMode::SelectedPaper,
                custom_color_srgb: [247, 244, 236],
                paper_texture: 0.52,
                inner_bevel: 0.42,
                surface_finish: PaperSurfaceFinish::BarytaFiber,
                seed: 5203,
            },
        },
        PaperFramePreset {
            id: "polaroid_600".into(),
            label: "Polaroid 600 / SX-70".into(),
            description: "Ikonisches Polaroid-Sofortbild (88,9 × 106,7 mm) mit 1:1-Bildfenster, breitem Unterrand und Glanzpapier.".into(),
            params: PaperFrameParams {
                active: true,
                preset_id: "polaroid_600".into(),
                style: PaperFrameStyle::Classic,
                aspect_ratio: FrameAspectRatio::Polaroid600,
                fit_mode: FrameFitMode::Cover,
                border_thickness: 0.063,
                bottom_chin_extra: 0.190,
                color_mode: FrameColorMode::PaperTinted,
                custom_color_srgb: [248, 245, 237],
                paper_texture: 0.45,
                inner_bevel: 0.72,
                surface_finish: PaperSurfaceFinish::InstantGloss,
                seed: 6001,
            },
        },
        PaperFramePreset {
            id: "instax_mini".into(),
            label: "Instax Mini".into(),
            description: "Fujifilm Instax Mini Kreditkarten-Format (54 × 86 mm) mit hochkantem 46 × 62 mm Bildfenster.".into(),
            params: PaperFrameParams {
                active: true,
                preset_id: "instax_mini".into(),
                style: PaperFrameStyle::Classic,
                aspect_ratio: FrameAspectRatio::InstaxMini,
                fit_mode: FrameFitMode::Cover,
                border_thickness: 0.087,
                bottom_chin_extra: 0.260,
                color_mode: FrameColorMode::CustomColor,
                custom_color_srgb: [250, 250, 248],
                paper_texture: 0.32,
                inner_bevel: 0.65,
                surface_finish: PaperSurfaceFinish::InstantGloss,
                seed: 7101,
            },
        },
        PaperFramePreset {
            id: "instax_square".into(),
            label: "Instax Square".into(),
            description: "Fujifilm Instax Square (72 × 86 mm) mit quadratischem 62 × 62 mm Bildfenster.".into(),
            params: PaperFrameParams {
                active: true,
                preset_id: "instax_square".into(),
                style: PaperFrameStyle::Classic,
                aspect_ratio: FrameAspectRatio::InstaxSquare,
                fit_mode: FrameFitMode::Cover,
                border_thickness: 0.081,
                bottom_chin_extra: 0.210,
                color_mode: FrameColorMode::CustomColor,
                custom_color_srgb: [250, 250, 248],
                paper_texture: 0.32,
                inner_bevel: 0.65,
                surface_finish: PaperSurfaceFinish::InstantGloss,
                seed: 7202,
            },
        },
        PaperFramePreset {
            id: "instax_wide".into(),
            label: "Instax Wide".into(),
            description: "Fujifilm Instax Wide (108 × 86 mm) im breiten Querformat mit klassischem Sofortbild-Unterrand.".into(),
            params: PaperFrameParams {
                active: true,
                preset_id: "instax_wide".into(),
                style: PaperFrameStyle::Classic,
                aspect_ratio: FrameAspectRatio::InstaxWide,
                fit_mode: FrameFitMode::Cover,
                border_thickness: 0.072,
                bottom_chin_extra: 0.210,
                color_mode: FrameColorMode::CustomColor,
                custom_color_srgb: [250, 250, 248],
                paper_texture: 0.32,
                inner_bevel: 0.62,
                surface_finish: PaperSurfaceFinish::InstantGloss,
                seed: 7303,
            },
        },
        PaperFramePreset {
            id: "museum_black".into(),
            label: "Museum Schwarz".into(),
            description: "Tiefschwarzes Baumwoll-Passepartout für dramatische S/W- und Dia-Präsentation.".into(),
            params: PaperFrameParams {
                active: true,
                preset_id: "museum_black".into(),
                style: PaperFrameStyle::Classic,
                aspect_ratio: FrameAspectRatio::Original,
                fit_mode: FrameFitMode::Contain,
                border_thickness: 0.075,
                bottom_chin_extra: 0.0,
                color_mode: FrameColorMode::CustomColor,
                custom_color_srgb: [20, 21, 23],
                paper_texture: 0.42,
                inner_bevel: 0.48,
                surface_finish: PaperSurfaceFinish::MatteCotton,
                seed: 8404,
            },
        },
        PaperFramePreset {
            id: "xpan_panoramic".into(),
            label: "XPan Panorama 65:24".into(),
            description: "Hasselblad XPan / Fujifilm TX-1 Panorama-Ausschnitt (24 × 65 mm) auf Barytpapier.".into(),
            params: PaperFrameParams {
                active: true,
                preset_id: "xpan_panoramic".into(),
                style: PaperFrameStyle::Classic,
                aspect_ratio: FrameAspectRatio::XPan,
                fit_mode: FrameFitMode::Cover,
                border_thickness: 0.065,
                bottom_chin_extra: 0.0,
                color_mode: FrameColorMode::SelectedPaper,
                custom_color_srgb: [246, 243, 236],
                paper_texture: 0.42,
                inner_bevel: 0.35,
                surface_finish: PaperSurfaceFinish::BarytaFiber,
                seed: 6524,
            },
        },
        PaperFramePreset {
            id: "negative_carrier".into(),
            label: "Negativbühne (Gefeilt)".into(),
            description: "Schwarzer Metall-Negativhalter des Vergrößerers mit leicht unregelmäßigem Lichtrand.".into(),
            params: PaperFrameParams {
                active: true,
                preset_id: "negative_carrier".into(),
                style: PaperFrameStyle::NegativeCarrier,
                aspect_ratio: FrameAspectRatio::Original,
                fit_mode: FrameFitMode::Contain,
                border_thickness: 0.048,
                bottom_chin_extra: 0.0,
                color_mode: FrameColorMode::CustomColor,
                custom_color_srgb: [18, 19, 22],
                paper_texture: 0.30,
                inner_bevel: 0.72,
                surface_finish: PaperSurfaceFinish::MatteCotton,
                seed: 3501,
            },
        },
        PaperFramePreset {
            id: "film_strip_35mm".into(),
            label: "35mm Filmstreifen".into(),
            description: "Dunkler 35mm-Filmträger mit Transportperforation auf dem Leuchttisch.".into(),
            params: PaperFrameParams {
                active: true,
                preset_id: "film_strip_35mm".into(),
                style: PaperFrameStyle::FilmStrip35mm,
                aspect_ratio: FrameAspectRatio::Original,
                fit_mode: FrameFitMode::Contain,
                border_thickness: 0.042,
                bottom_chin_extra: 0.085,
                color_mode: FrameColorMode::CustomColor,
                custom_color_srgb: [16, 14, 12],
                paper_texture: 0.22,
                inner_bevel: 0.35,
                surface_finish: PaperSurfaceFinish::InstantGloss,
                seed: 3535,
            },
        },
        PaperFramePreset {
            id: "slide_mount".into(),
            label: "Diarahmen (5×5 cm)".into(),
            description: "Klassischer Dia-Papprahmen mit abgerundetem Bildfenster und geprägtem Rand.".into(),
            params: PaperFrameParams {
                active: true,
                preset_id: "slide_mount".into(),
                style: PaperFrameStyle::SlideMount,
                aspect_ratio: FrameAspectRatio::Original,
                fit_mode: FrameFitMode::Contain,
                border_thickness: 0.095,
                bottom_chin_extra: 0.0,
                color_mode: FrameColorMode::CustomColor,
                custom_color_srgb: [232, 227, 214],
                paper_texture: 0.45,
                inner_bevel: 0.65,
                surface_finish: PaperSurfaceFinish::MatteCotton,
                seed: 5050,
            },
        },
    ]
}

/// Curated DxO-inspired physical texture & environmental aging presets.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TexturePreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub params: AnalogTextureParams,
}

pub fn texture_presets() -> Vec<TexturePreset> {
    vec![
        TexturePreset {
            id: "off".into(),
            label: "Aus".into(),
            description: "Keine Papier- oder Alterungstexturen.".into(),
            params: AnalogTextureParams::default(),
        },
        TexturePreset {
            id: "water_rings".into(),
            label: "Wasserflecken".into(),
            description: "Getrocknete Mineral-Wassertropfenringe aus der Filmwässerung.".into(),
            params: AnalogTextureParams {
                active: true,
                preset_id: "water_rings".into(),
                water_stains: 0.72,
                chemical_stains: 0.12,
                paper_creases: 0.0,
                paper_grain: 0.15,
                seed: 1021,
                auto_randomize_seed: true,
            },
        },
        TexturePreset {
            id: "chemical_drag".into(),
            label: "Chemie-Schlieren".into(),
            description: "Ungleichmäßige Entwickler-Flecken und Bromid-Zieher.".into(),
            params: AnalogTextureParams {
                active: true,
                preset_id: "chemical_drag".into(),
                water_stains: 0.10,
                chemical_stains: 0.75,
                paper_creases: 0.0,
                paper_grain: 0.22,
                seed: 2049,
                auto_randomize_seed: true,
            },
        },
        TexturePreset {
            id: "folded_paper".into(),
            label: "Knicke & Falten".into(),
            description: "Helle Knickfalten eines alten Dunkelkammer-Abzugs.".into(),
            params: AnalogTextureParams {
                active: true,
                preset_id: "folded_paper".into(),
                water_stains: 0.0,
                chemical_stains: 0.15,
                paper_creases: 0.78,
                paper_grain: 0.35,
                seed: 3083,
                auto_randomize_seed: true,
            },
        },
        TexturePreset {
            id: "baryta_fiber".into(),
            label: "Baryt-Papierfaser".into(),
            description: "Feine Baumwoll-/Barytfaser-Struktur mit sanftem Randabrieb.".into(),
            params: AnalogTextureParams {
                active: true,
                preset_id: "baryta_fiber".into(),
                water_stains: 0.0,
                chemical_stains: 0.0,
                paper_creases: 0.0,
                paper_grain: 0.72,
                seed: 4111,
                auto_randomize_seed: true,
            },
        },
        TexturePreset {
            id: "wet_plate".into(),
            label: "Kollodium-Rand".into(),
            description: "Kräftiger Nassplatten-Randverschleiß mit organischen Chemie-Spuren.".into(),
            params: AnalogTextureParams {
                active: true,
                preset_id: "wet_plate".into(),
                water_stains: 0.38,
                chemical_stains: 0.65,
                paper_creases: 0.10,
                paper_grain: 0.85,
                seed: 5179,
                auto_randomize_seed: true,
            },
        },
        TexturePreset {
            id: "vintage_archive".into(),
            label: "Archiv-Patina".into(),
            description: "Dezente Kombination aus Faserpapier, sanften Wasser- und Lagerungsspuren.".into(),
            params: AnalogTextureParams {
                active: true,
                preset_id: "vintage_archive".into(),
                water_stains: 0.32,
                chemical_stains: 0.28,
                paper_creases: 0.24,
                paper_grain: 0.48,
                seed: 6221,
                auto_randomize_seed: true,
            },
        },
        TexturePreset {
            id: "damaged_print".into(),
            label: "Fundstück-Abzug".into(),
            description: "Stark gealterter Dachboden-Abzug mit Falten, Chemie- und Wasserflecken.".into(),
            params: AnalogTextureParams {
                active: true,
                preset_id: "damaged_print".into(),
                water_stains: 0.68,
                chemical_stains: 0.62,
                paper_creases: 0.72,
                paper_grain: 0.78,
                seed: 7297,
                auto_randomize_seed: true,
            },
        },
    ]
}

impl TexturePreset {
    pub fn apply_to_recipe(&self, recipe: &mut StudioRecipe) {
        let keep_auto = recipe.analog_defects.textures.auto_randomize_seed;
        let prev_seed = recipe.analog_defects.textures.seed;
        recipe.analog_defects.textures = self.params.clone();
        recipe.analog_defects.textures.auto_randomize_seed = keep_auto;
        if keep_auto && self.params.active {
            recipe.analog_defects.textures.seed = crate::recipe::fresh_random_seed();
        } else {
            recipe.analog_defects.textures.seed = prev_seed;
        }
    }
}

/// Curated pointwise darkroom chemical toning / split-toning presets.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToningPreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub params: DarkroomToningParams,
}

pub fn toning_presets() -> Vec<ToningPreset> {
    vec![
        ToningPreset {
            id: "off".into(),
            label: "Aus".into(),
            description: "Keine chemische Papier-Tonung.".into(),
            params: DarkroomToningParams::default(),
        },
        ToningPreset {
            id: "sepia_warm".into(),
            label: "Sepia (Klassik)".into(),
            description: "Warme Schwefel-/Sepia-Tonung mit tiefen Bernstein-Mitteltönen.".into(),
            params: DarkroomToningParams {
                active: true,
                preset_id: "sepia_warm".into(),
                strength: 0.72,
                shadow_tint: [0.95, 0.72, 0.44],
                highlight_tint: [1.14, 1.01, 0.80],
            },
        },
        ToningPreset {
            id: "selenium_cool".into(),
            label: "Selen (Kühl)".into(),
            description: "Subtile Selen-Baryt-Tonung mit tiefen kühlen Schatten und klarem Weiß.".into(),
            params: DarkroomToningParams {
                active: true,
                preset_id: "selenium_cool".into(),
                strength: 0.55,
                shadow_tint: [0.84, 0.82, 0.98],
                highlight_tint: [1.02, 1.00, 1.04],
            },
        },
        ToningPreset {
            id: "cyanotype".into(),
            label: "Cyanotypie".into(),
            description: "Historischer Eisenblaudruck in tiefem Preußischblau.".into(),
            params: DarkroomToningParams {
                active: true,
                preset_id: "cyanotype".into(),
                strength: 0.88,
                shadow_tint: [0.22, 0.52, 1.12],
                highlight_tint: [0.86, 0.98, 1.15],
            },
        },
        ToningPreset {
            id: "platinum_neutral".into(),
            label: "Platin-Palladium".into(),
            description: "Edler, leicht warmer Platin-Abzug mit samtiger Tonwertbreite.".into(),
            params: DarkroomToningParams {
                active: true,
                preset_id: "platinum_neutral".into(),
                strength: 0.60,
                shadow_tint: [0.96, 0.92, 0.84],
                highlight_tint: [1.06, 1.03, 0.96],
            },
        },
        ToningPreset {
            id: "gold_warm".into(),
            label: "Gold-Toner".into(),
            description: "Warme Goldchlorid-Tonung für leuchtende Porträt- und Aktabzüge.".into(),
            params: DarkroomToningParams {
                active: true,
                preset_id: "gold_warm".into(),
                strength: 0.62,
                shadow_tint: [1.04, 0.86, 0.56],
                highlight_tint: [1.14, 1.06, 0.88],
            },
        },
        ToningPreset {
            id: "split_blue_amber".into(),
            label: "Split-Tone Blau/Amber".into(),
            description: "Kühle tiefblaue Schatten kombiniert mit warmem Papierlicht.".into(),
            params: DarkroomToningParams {
                active: true,
                preset_id: "split_blue_amber".into(),
                strength: 0.68,
                shadow_tint: [0.66, 0.82, 1.14],
                highlight_tint: [1.16, 1.02, 0.78],
            },
        },
    ]
}

impl ToningPreset {
    pub fn apply_to_recipe(&self, recipe: &mut StudioRecipe) {
        recipe.darkroom_toning = self.params.clone();
    }
}

/// Shared catalog descriptor for real photography and cinema crop aspect presets.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CropAspectInfo {
    pub preset: CropAspectPreset,
    pub id: String,
    pub i18n_key: String,
    pub ratio: Option<f64>,
}

pub fn crop_aspect_presets() -> Vec<CropAspectInfo> {
    CropAspectPreset::ALL
        .iter()
        .copied()
        .map(|preset| CropAspectInfo {
            preset,
            id: preset.id().to_string(),
            i18n_key: preset.i18n_key().to_string(),
            ratio: preset.landscape_ratio(),
        })
        .collect()
}

impl PaperFramePreset {
    pub fn apply_to_recipe(&self, recipe: &mut StudioRecipe) {
        recipe.paper_frame = self.params.clone();
    }
}

/// Built-in curated starter looks demonstrating different film gauges, slide films, cinema stocks, and AI-art workflows.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StarterLook {
    pub id: String,
    pub label: String,
    pub subtitle: String,
    pub recipe: StudioRecipe,
}

pub fn starter_looks() -> Vec<StarterLook> {
    let mut portra = StudioRecipe::default();
    portra.name = "Portra 400 — Warm Print".into();
    portra.film_profile = "kodak_portra_400".into();
    portra.runtime.camera.film_format_mm = 36.0;
    portra.runtime.enlarger.y_filter_shift = 4.0;

    let mut provia = StudioRecipe::default();
    provia.name = "Provia 100F — Diafilm 35mm".into();
    provia.film_profile = "fujifilm_provia_100f".into();
    provia.scan_film = true;
    provia.runtime.camera.film_format_mm = 36.0;
    provia.runtime.scanner.white_correction = true;
    provia.runtime.scanner.black_correction = true;

    let mut velvia = StudioRecipe::default();
    velvia.name = "Velvia 100 — Vivid Slide".into();
    velvia.film_profile = "fujifilm_velvia_100".into();
    velvia.scan_film = true;
    velvia.runtime.camera.film_format_mm = 56.0;
    velvia.runtime.scanner.white_correction = true;
    velvia.runtime.scanner.black_correction = true;

    let mut super8 = StudioRecipe::default();
    super8.name = "Super 8 — Vintage Vision3 500T".into();
    super8.film_profile = "kodak_vision3_500t".into();
    super8.print_profile = Some("kodak_2383".into());
    super8.runtime.camera.film_format_mm = 5.79;
    super8.runtime.film_render.halation.halation_amount = 1.6;
    super8.runtime.camera.diffusion_filter.active = true;
    super8.runtime.camera.diffusion_filter.filter_family = "black_pro_mist".into();
    super8.runtime.camera.diffusion_filter.strength = 0.25;
    if let Some(telecine) = scanner_presets().into_iter().find(|p| p.id == "telecine") {
        telecine.apply_to_recipe(&mut super8);
    }

    let mut super16 = StudioRecipe::default();
    super16.name = "Super 16mm — Indie Kino 250D".into();
    super16.film_profile = "kodak_vision3_250d".into();
    super16.print_profile = Some("kodak_2383".into());
    super16.runtime.camera.film_format_mm = 12.52;
    super16.runtime.film_render.halation.halation_amount = 1.3;
    super16.runtime.camera.diffusion_filter.active = true;
    super16.runtime.camera.diffusion_filter.filter_family = "glimmerglass".into();
    super16.runtime.camera.diffusion_filter.strength = 0.25;
    if let Some(noritsu) = scanner_presets().into_iter().find(|p| p.id == "noritsu") {
        noritsu.apply_to_recipe(&mut super16);
    }

    let mut ai_analog = StudioRecipe::default();
    ai_analog.name = "KI-Kunst → 35mm Analog".into();
    ai_analog.mode = WorkflowMode::Spektrafilm;
    ai_analog.film_profile = "kodak_portra_800".into();
    ai_analog.runtime.camera.film_format_mm = 36.0;
    ai_analog.preconditioning.softening_sigma = 0.75;
    ai_analog.preconditioning.highlight_headroom = 0.45;
    ai_analog.runtime.camera.lens_blur_um = 4.0;
    ai_analog.runtime.camera.diffusion_filter.active = true;
    ai_analog.runtime.camera.diffusion_filter.filter_family = "black_pro_mist".into();
    ai_analog.runtime.camera.diffusion_filter.strength = 0.25;
    ai_analog.runtime.film_render.halation.halation_amount = 1.25;
    if let Some(frontier) = scanner_presets().into_iter().find(|p| p.id == "frontier") {
        frontier.apply_to_recipe(&mut ai_analog);
    }

    let mut bw_doublex = StudioRecipe::default();
    bw_doublex.name = "Double-X 5222 — Klassik S/W".into();
    bw_doublex.film_profile = "kodak_doublex".into();
    bw_doublex.print_profile = Some("kodak_2302".into());
    bw_doublex.runtime.camera.film_format_mm = 36.0;

    let mut mf_ektar = StudioRecipe::default();
    mf_ektar.name = "Mittelformat 6×7 — Ektar 100".into();
    mf_ektar.film_profile = "kodak_ektar_100".into();
    mf_ektar.runtime.camera.film_format_mm = 70.0;
    if let Some(flex) = scanner_presets().into_iter().find(|p| p.id == "flextight") {
        flex.apply_to_recipe(&mut mf_ektar);
    }

    let mut helios_portra = StudioRecipe::default();
    helios_portra.name = "Helios 44-2 Swirl — Portra 400".into();
    helios_portra.film_profile = "kodak_portra_400".into();
    helios_portra.runtime.camera.film_format_mm = 36.0;
    if let Some(p) = bokeh_presets().into_iter().find(|p| p.id == "helios_44_2") {
        p.apply_to_recipe(&mut helios_portra);
    }
    if let Some(p) = ca_presets().into_iter().find(|p| p.id == "helios_m42") {
        p.apply_to_recipe(&mut helios_portra);
    }

    let mut trioplan_provia = StudioRecipe::default();
    trioplan_provia.name = "Trioplan Seifenblasen — Provia Dia".into();
    trioplan_provia.film_profile = "fujifilm_provia_100f".into();
    trioplan_provia.scan_film = true;
    trioplan_provia.runtime.camera.film_format_mm = 36.0;
    if let Some(p) = bokeh_presets().into_iter().find(|p| p.id == "trioplan_100") {
        p.apply_to_recipe(&mut trioplan_provia);
    }
    if let Some(p) = ca_presets().into_iter().find(|p| p.id == "subtle_vintage") {
        p.apply_to_recipe(&mut trioplan_provia);
    }

    let mut proj_8mm = StudioRecipe::default();
    proj_8mm.name = "8mm Projektor — Leak & Kratzer".into();
    proj_8mm.film_profile = "kodak_vision3_500t".into();
    proj_8mm.print_profile = Some("kodak_2383".into());
    proj_8mm.runtime.camera.film_format_mm = 4.8;
    if let Some(telecine) = scanner_presets().into_iter().find(|p| p.id == "telecine") {
        telecine.apply_to_recipe(&mut proj_8mm);
    }
    if let Some(p) = light_leak_presets().into_iter().find(|p| p.id == "hinge_left") {
        p.apply_to_recipe(&mut proj_8mm);
    }
    if let Some(p) = scratch_presets().into_iter().find(|p| p.id == "projector_8mm") {
        p.apply_to_recipe(&mut proj_8mm);
    }
    if let Some(p) = ca_presets().into_iter().find(|p| p.id == "lomo_heavy") {
        p.apply_to_recipe(&mut proj_8mm);
    }

    // Instant Film Starter Looks (Polaroid 600, Polaroid SX-70 Warm, Instax Mini / Square / Wide)
    let mut pol_600 = StudioRecipe::default();
    pol_600.name = "Polaroid 600 — Sofortbild".into();
    pol_600.film_profile = "kodak_portra_400nc".into();
    pol_600.print_profile = Some("kodak_portra_endura".into());
    pol_600.runtime.camera.film_format_mm = 28.0;
    pol_600.runtime.camera.lens_blur_um = 4.2;
    pol_600.runtime.camera.diffusion_filter.active = true;
    pol_600.runtime.camera.diffusion_filter.filter_family = "black_pro_mist".into();
    pol_600.runtime.camera.diffusion_filter.strength = 0.22;
    pol_600.runtime.enlarger.preflash_exposure = 0.045;
    pol_600.runtime.enlarger.y_filter_shift = 5.0;
    pol_600.runtime.enlarger.m_filter_shift = -4.0;
    pol_600.runtime.print_render.density_curves_morph.active = true;
    pol_600.runtime.print_render.density_curves_morph.gamma_factor = 0.90;
    pol_600.runtime.print_render.density_curves_morph.developer_exhaustion = 0.22;
    if let Some(p) = frame_presets().into_iter().find(|p| p.id == "polaroid_600") {
        p.apply_to_recipe(&mut pol_600);
    }

    let mut pol_sx70 = StudioRecipe::default();
    pol_sx70.name = "Polaroid SX-70 — Warm Vintage".into();
    pol_sx70.film_profile = "kodak_gold_200".into();
    pol_sx70.print_profile = Some("kodak_ektacolor_edge".into());
    pol_sx70.runtime.camera.film_format_mm = 26.0;
    pol_sx70.runtime.camera.lens_blur_um = 5.0;
    pol_sx70.runtime.camera.diffusion_filter.active = true;
    pol_sx70.runtime.camera.diffusion_filter.filter_family = "glimmerglass".into();
    pol_sx70.runtime.camera.diffusion_filter.strength = 0.30;
    pol_sx70.runtime.enlarger.preflash_exposure = 0.06;
    pol_sx70.runtime.enlarger.y_filter_shift = 10.0;
    pol_sx70.runtime.enlarger.m_filter_shift = -2.0;
    pol_sx70.runtime.print_render.density_curves_morph.active = true;
    pol_sx70.runtime.print_render.density_curves_morph.gamma_factor = 0.86;
    pol_sx70.runtime.print_render.density_curves_morph.developer_exhaustion = 0.30;
    if let Some(p) = frame_presets().into_iter().find(|p| p.id == "polaroid_600") {
        p.apply_to_recipe(&mut pol_sx70);
    }

    let mut instax_mini = StudioRecipe::default();
    instax_mini.name = "Instax Mini — Crisp Gloss".into();
    instax_mini.film_profile = "fujifilm_c200".into();
    instax_mini.print_profile = Some("fujifilm_crystal_archive_typeii".into());
    instax_mini.runtime.camera.film_format_mm = 30.0;
    instax_mini.runtime.camera.lens_blur_um = 2.5;
    instax_mini.runtime.enlarger.preflash_exposure = 0.025;
    instax_mini.runtime.enlarger.y_filter_shift = -2.0;
    instax_mini.runtime.enlarger.m_filter_shift = -2.5;
    instax_mini.runtime.print_render.density_curves_morph.active = true;
    instax_mini.runtime.print_render.density_curves_morph.gamma_factor = 1.08;
    if let Some(p) = frame_presets().into_iter().find(|p| p.id == "instax_mini") {
        p.apply_to_recipe(&mut instax_mini);
    }

    let mut instax_sq = StudioRecipe::default();
    instax_sq.name = "Instax Square — Pastel Pop".into();
    instax_sq.film_profile = "fujifilm_pro_400h".into();
    instax_sq.print_profile = Some("fujifilm_crystal_archive_typeii".into());
    instax_sq.runtime.camera.film_format_mm = 32.0;
    instax_sq.runtime.camera.lens_blur_um = 2.0;
    instax_sq.runtime.enlarger.preflash_exposure = 0.035;
    instax_sq.runtime.enlarger.y_filter_shift = 2.0;
    instax_sq.runtime.enlarger.m_filter_shift = -3.0;
    if let Some(p) = frame_presets().into_iter().find(|p| p.id == "instax_square") {
        p.apply_to_recipe(&mut instax_sq);
    }

    let mut instax_wide = StudioRecipe::default();
    instax_wide.name = "Instax Wide — Reise-Sofortbild".into();
    instax_wide.film_profile = "fujifilm_superia_200".into();
    instax_wide.print_profile = Some("fujifilm_crystal_archive_typeii".into());
    instax_wide.runtime.camera.film_format_mm = 34.0;
    instax_wide.runtime.camera.lens_blur_um = 2.2;
    instax_wide.runtime.enlarger.preflash_exposure = 0.02;
    if let Some(p) = frame_presets().into_iter().find(|p| p.id == "instax_wide") {
        p.apply_to_recipe(&mut instax_wide);
    }

    vec![
        StarterLook {
            id: "portra_warm".into(),
            label: "Portra 400 Warm".into(),
            subtitle: "35mm · Farbnegativ · Warm".into(),
            recipe: portra,
        },
        StarterLook {
            id: "provia_slide".into(),
            label: "Provia 100F Dia".into(),
            subtitle: "35mm · Positiv / Dia".into(),
            recipe: provia,
        },
        StarterLook {
            id: "velvia_slide".into(),
            label: "Velvia 100 Vivid".into(),
            subtitle: "6×6 · Positiv / Dia".into(),
            recipe: velvia,
        },
        StarterLook {
            id: "super8_cine".into(),
            label: "Super 8 Vintage".into(),
            subtitle: "Super 8 · Vision3 500T · Telecine".into(),
            recipe: super8,
        },
        StarterLook {
            id: "super16_indie".into(),
            label: "Super 16mm Kino".into(),
            subtitle: "Super 16 · Vision3 250D · Glimmerglass".into(),
            recipe: super16,
        },
        StarterLook {
            id: "ai_to_analog".into(),
            label: "KI-Kunst → Analog".into(),
            subtitle: "35mm · Portra 800 · Entschärfung + Glow".into(),
            recipe: ai_analog,
        },
        StarterLook {
            id: "doublex_bw".into(),
            label: "Double-X 5222 S/W".into(),
            subtitle: "35mm · Kino Schwarz-Weiß".into(),
            recipe: bw_doublex,
        },
        StarterLook {
            id: "mf67_ektar".into(),
            label: "6×7 Ektar Flextight".into(),
            subtitle: "Mittelformat 6×7 · Ultra-fein".into(),
            recipe: mf_ektar,
        },
        StarterLook {
            id: "helios_portra".into(),
            label: "Helios 44-2 Swirl".into(),
            subtitle: "35mm · Portra 400 · Swirly Bokeh + M42 CA".into(),
            recipe: helios_portra,
        },
        StarterLook {
            id: "trioplan_provia".into(),
            label: "Trioplan Seifenblasen".into(),
            subtitle: "35mm · Provia Dia · Bubble Bokeh".into(),
            recipe: trioplan_provia,
        },
        StarterLook {
            id: "projector_8mm_defects".into(),
            label: "8mm Projektor FX".into(),
            subtitle: "8mm · Vision3 · Light Leak + Kratzer".into(),
            recipe: proj_8mm,
        },
        StarterLook {
            id: "polaroid_600_classic".into(),
            label: "Polaroid 600 Sofortbild".into(),
            subtitle: "1:1 Rahmen · Sanfte Schatten · Glanzpapier".into(),
            recipe: pol_600,
        },
        StarterLook {
            id: "polaroid_sx70_warm".into(),
            label: "Polaroid SX-70 Warm".into(),
            subtitle: "1:1 Rahmen · Vintage Gold · Weiche Optik".into(),
            recipe: pol_sx70,
        },
        StarterLook {
            id: "instax_mini_gloss".into(),
            label: "Instax Mini Glossy".into(),
            subtitle: "54×86 mm · Fuji Crisp · Sofortbild".into(),
            recipe: instax_mini,
        },
        StarterLook {
            id: "instax_square_pastel".into(),
            label: "Instax Square Pastel".into(),
            subtitle: "72×86 mm · Pro 400H · Luftiges Pastell".into(),
            recipe: instax_sq,
        },
        StarterLook {
            id: "instax_wide_travel".into(),
            label: "Instax Wide".into(),
            subtitle: "108×86 mm · Querformat · Sofortbild".into(),
            recipe: instax_wide,
        },
    ]
}

/// Curated physical Halation + SDR Highlight-Boost presets so halation works immediately on JPG/PNG & RAW.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HalationPreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub active: bool,
    pub halation_amount: f64,
    pub halation_spatial_scale: f64,
    pub scatter_amount: f64,
    pub scatter_spatial_scale: f64,
    pub halation_strength: [f64; 3],
    pub boost_ev: f32,
    pub protect_ev: f32,
}

impl HalationPreset {
    pub fn apply_to_recipe(&self, recipe: &mut StudioRecipe) {
        let h = &mut recipe.runtime.film_render.halation;
        h.active = self.active;
        h.halation_amount = self.halation_amount;
        h.halation_spatial_scale = self.halation_spatial_scale;
        h.scatter_amount = self.scatter_amount;
        h.scatter_spatial_scale = self.scatter_spatial_scale;
        h.halation_strength = self.halation_strength;
        h.boost_ev = self.boost_ev;
        h.protect_ev = self.protect_ev;
    }
}

pub fn halation_presets() -> Vec<HalationPreset> {
    vec![
        HalationPreset {
            id: "off".into(),
            label: "Aus".into(),
            description: "Deaktiviert Lichthof, Emulsions-Streuung und Spitzlicht-Boost.".into(),
            active: false,
            halation_amount: 0.0,
            halation_spatial_scale: 1.0,
            scatter_amount: 0.0,
            scatter_spatial_scale: 1.0,
            halation_strength: [0.05, 0.015, 0.0],
            boost_ev: 0.0,
            protect_ev: 2.2,
        },
        HalationPreset {
            id: "subtle".into(),
            label: "Subtil (Modern)".into(),
            description: "Dezente Lichthof-Wärme wie bei modernen Filmen mit starker Antihalationsschicht (Portra / Ektar).".into(),
            active: true,
            halation_amount: 1.2,
            halation_spatial_scale: 1.8,
            scatter_amount: 1.0,
            scatter_spatial_scale: 1.0,
            halation_strength: [0.070, 0.020, 0.0],
            boost_ev: 1.2,
            protect_ev: 2.1,
        },
        HalationPreset {
            id: "classic".into(),
            label: "Klassisch 35mm".into(),
            description: "Authentischer roter Lichthof um helle Lampen, Fenster und Sonnenreflexe (Gold / Ultramax Look).".into(),
            active: true,
            halation_amount: 2.0,
            halation_spatial_scale: 3.0,
            scatter_amount: 1.0,
            scatter_spatial_scale: 1.0,
            halation_strength: [0.125, 0.034, 0.0],
            boost_ev: 2.0,
            protect_ev: 1.9,
        },
        HalationPreset {
            id: "cinestill".into(),
            label: "CineStill (Ohne Remjet)".into(),
            description: "Ikonischer breiter rot-oranger Kino-Lichthof ohne Remjet-Schutzschicht (CineStill 800T / 400D).".into(),
            active: true,
            halation_amount: 2.6,
            halation_spatial_scale: 4.8,
            scatter_amount: 1.0,
            scatter_spatial_scale: 1.0,
            halation_strength: [0.220, 0.058, 0.004],
            boost_ev: 3.0,
            protect_ev: 1.6,
        },
        HalationPreset {
            id: "neon".into(),
            label: "Stark / Nachtlicht".into(),
            description: "Kräftiges Glühen für Neonlichter, Scheinwerfer und kontrastreiche SDR-JPGs.".into(),
            active: true,
            halation_amount: 3.2,
            halation_spatial_scale: 5.8,
            scatter_amount: 1.1,
            scatter_spatial_scale: 1.1,
            halation_strength: [0.280, 0.078, 0.008],
            boost_ev: 3.5,
            protect_ev: 1.4,
        },
    ]
}

/// Embedded upstream + Negs per-stock RMS granularity table (`data/presets/grain.toml`).
const GRAIN_PRESETS_TOML: &str = include_str!("../../../data/presets/grain.toml");

fn parse_grain_rms_table() -> std::collections::HashMap<String, [f64; 3]> {
    let mut map = std::collections::HashMap::new();
    let mut current_section: Option<String> = None;
    for raw_line in GRAIN_PRESETS_TOML.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec = line[1..line.len() - 1].trim().to_string();
            current_section = Some(sec);
            continue;
        }
        if let Some(ref sec) = current_section {
            if let Some(rest) = line.strip_prefix("rms_granularity") {
                if let Some(eq_idx) = rest.find('=') {
                    let val = rest[eq_idx + 1..].trim();
                    if let (Some(l), Some(r)) = (val.find('['), val.rfind(']')) {
                        let nums: Vec<f64> = val[l + 1..r]
                            .split(',')
                            .filter_map(|s| s.trim().parse::<f64>().ok())
                            .filter(|v| v.is_finite() && *v > 0.0)
                            .collect();
                        if !nums.is_empty() {
                            let last = *nums.last().unwrap();
                            map.insert(
                                sec.clone(),
                                [
                                    nums[0],
                                    nums.get(1).copied().unwrap_or(last),
                                    nums.get(2).copied().unwrap_or(last),
                                ],
                            );
                        }
                    }
                }
            }
        }
    }
    map
}

/// Look up datasheet diffuse RMS granularity (`[R, G, B]`) for a film stock ID from `grain.toml`.
pub fn stock_rms_granularity(stock_id: &str) -> Option<[f64; 3]> {
    static TABLE: std::sync::LazyLock<std::collections::HashMap<String, [f64; 3]>> =
        std::sync::LazyLock::new(parse_grain_rms_table);
    TABLE.get(stock_id).copied()
}

/// Apply authentic per-stock physical defaults (positive slide scan routing, stock RMS granularity,
/// multi-sublayer emulsion, and antihalation baseline) when a user selects a film stock.
pub fn apply_stock_physical_defaults(recipe: &mut StudioRecipe, summary: &ProfileSummary) {
    recipe.film_profile = summary.id.clone();
    recipe.film_active = true;
    recipe.print_profile = None;
    recipe.runtime.film_render.development_time = None;

    // 1. Positive / slide film routing (prevents negative-paper inversion)
    if summary.is_positive {
        recipe.scan_film = true;
        recipe.force_print_positive = false;
    } else {
        recipe.scan_film = false;
    }

    // 2. Per-stock physical grain crystal area from datasheet RMS granularity
    let gr = &mut recipe.runtime.film_render.grain;
    gr.sublayers_active = true;
    gr.n_sub_layers = 3;
    if let Some(rms) = stock_rms_granularity(&summary.id) {
        let rms_mean = if summary.is_bw {
            rms[0]
        } else {
            (rms[0] + rms[1] + rms[2]) / 3.0
        };
        let base_area = if summary.is_bw {
            (0.18 * (rms_mean / 10.0).powf(1.25)).clamp(0.06, 0.85)
        } else {
            (0.16 * (rms_mean / 4.5).powf(1.35)).clamp(0.06, 0.70)
        };
        gr.agx_particle_area_um2 = (base_area * 100.0).round() / 100.0;
        if summary.is_bw {
            gr.agx_particle_scale = [1.2, 1.2, 1.2];
        } else {
            let r_ratio = (rms[0] / rms_mean.max(0.5)).clamp(0.6, 2.2);
            let g_ratio = (rms[1] / rms_mean.max(0.5)).clamp(0.6, 2.2);
            let b_ratio = (rms[2] / rms_mean.max(0.5)).clamp(0.6, 2.5);
            gr.agx_particle_scale = [1.4 * r_ratio, 1.4 * g_ratio, 2.4 * b_ratio];
        }
    }

    // 3. Per-stock antihalation physical baseline
    let hal = &mut recipe.runtime.film_render.halation;
    if hal.active {
        match summary.antihalation.to_ascii_lowercase().as_str() {
            "no" | "none" => {
                // CineStill 800T / 400D (remjet removed): signature bold red halation
                hal.halation_amount = 2.6;
                hal.halation_spatial_scale = 4.5;
                hal.halation_strength = [0.22, 0.058, 0.004];
                hal.boost_ev = 2.8;
                hal.protect_ev = 1.7;
            }
            "weak" => {
                hal.halation_amount = 1.7;
                hal.halation_spatial_scale = 2.6;
                hal.halation_strength = [0.10, 0.028, 0.0];
                hal.boost_ev = 1.7;
                hal.protect_ev = 2.0;
            }
            _ => {
                // "strong" modern antihalation (Portra, Ektar, Acros, T-Max): subtle warm glow
                hal.halation_amount = 1.1;
                hal.halation_spatial_scale = 1.8;
                hal.halation_strength = [0.065, 0.018, 0.0];
                hal.boost_ev = 1.1;
                hal.protect_ev = 2.1;
            }
        }
    }
}

/// Curated physically-based Double Exposure presets across In-Camera, Negative Sandwich & Split-Print.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoubleExposurePreset {
    pub id: String,
    pub label: String,
    pub description: String,
    pub mode: DoubleExposureMode,
    pub exp1_ev: f32,
    pub exp2_ev: f32,
    pub sdr_highlight_expand: f32,
    pub intermittency_decay: f32,
    pub reciprocity_p: f32,
    pub clayden_desensitize: f32,
    pub pre_flash_fog: f32,
    pub redscale_exp2: f32,
    pub exp1_filter: OpticalColorFilter,
    pub exp1_filter_strength: f32,
    pub exp2_filter: OpticalColorFilter,
    pub exp2_filter_strength: f32,
    pub filter_factor_comp: bool,
    pub sandwich_density_balance: f32,
    pub sandwich_base_layers: f32,
    pub darkroom_enlarger_comp_ev: f32,
    pub paper_split_ratio: f32,
    pub splitzer_mode: SplitzerMode,
    pub splitzer_position: f32,
    pub splitzer_feather: f32,
    pub flip_horizontal: bool,
    pub exp2_softness_sigma: f32,
}

pub fn double_exposure_presets() -> Vec<DoubleExposurePreset> {
    vec![
        DoubleExposurePreset {
            id: "classic_in_camera".to_string(),
            label: "In-Camera -1 EV".to_string(),
            description: "Authentische lineare Photonen-Addition (−1 EV pro Aufnahme) vor H&D-Kurve & Halation.".to_string(),
            mode: DoubleExposureMode::InCameraEmulsion,
            exp1_ev: -1.0,
            exp2_ev: -1.0,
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
            sandwich_density_balance: 1.0,
            sandwich_base_layers: 1.5,
            darkroom_enlarger_comp_ev: 1.0,
            paper_split_ratio: 0.5,
            splitzer_mode: SplitzerMode::Off,
            splitzer_position: 0.5,
            splitzer_feather: 0.08,
            flip_horizontal: false,
            exp2_softness_sigma: 0.0,
        },
        DoubleExposurePreset {
            id: "silhouette_fill".to_string(),
            label: "Silhouette Fill".to_string(),
            description: "Starke Basisbelichtung mit sanfter 2. Belichtung in den Schatten (−0.5 / −1.4 EV + Clayden).".to_string(),
            mode: DoubleExposureMode::InCameraEmulsion,
            exp1_ev: -0.5,
            exp2_ev: -1.4,
            sdr_highlight_expand: 0.45,
            intermittency_decay: 0.12,
            reciprocity_p: 0.96,
            clayden_desensitize: 0.35,
            pre_flash_fog: 0.0,
            redscale_exp2: 0.0,
            exp1_filter: OpticalColorFilter::None,
            exp1_filter_strength: 0.85,
            exp2_filter: OpticalColorFilter::None,
            exp2_filter_strength: 0.85,
            filter_factor_comp: true,
            sandwich_density_balance: 1.0,
            sandwich_base_layers: 1.5,
            darkroom_enlarger_comp_ev: 1.0,
            paper_split_ratio: 0.5,
            splitzer_mode: SplitzerMode::Off,
            splitzer_position: 0.5,
            splitzer_feather: 0.08,
            flip_horizontal: false,
            exp2_softness_sigma: 0.0,
        },
        DoubleExposurePreset {
            id: "red_cyan_gels".to_string(),
            label: "Red / Cyan Gels".to_string(),
            description: "Spektrale Farbfilter-Doppelbelichtung (Rot #25 vs. Cyan) auf gemeinsamer Emulsion.".to_string(),
            mode: DoubleExposureMode::InCameraEmulsion,
            exp1_ev: -0.8,
            exp2_ev: -0.8,
            sdr_highlight_expand: 0.30,
            intermittency_decay: 0.06,
            reciprocity_p: 1.0,
            clayden_desensitize: 0.0,
            pre_flash_fog: 0.0,
            redscale_exp2: 0.0,
            exp1_filter: OpticalColorFilter::Red25,
            exp1_filter_strength: 0.92,
            exp2_filter: OpticalColorFilter::Cyan,
            exp2_filter_strength: 0.92,
            filter_factor_comp: true,
            sandwich_density_balance: 1.0,
            sandwich_base_layers: 1.5,
            darkroom_enlarger_comp_ev: 1.0,
            paper_split_ratio: 0.5,
            splitzer_mode: SplitzerMode::Off,
            splitzer_position: 0.5,
            splitzer_feather: 0.08,
            flip_horizontal: false,
            exp2_softness_sigma: 0.0,
        },
        DoubleExposurePreset {
            id: "redscale_film_swap".to_string(),
            label: "Redscale Film-Swap".to_string(),
            description: "Zeitversetzter Film-Swap mit sublatenter Regression und rückseitiger Redscale-Belichtung.".to_string(),
            mode: DoubleExposureMode::InCameraEmulsion,
            exp1_ev: -0.9,
            exp2_ev: -0.6,
            sdr_highlight_expand: 0.40,
            intermittency_decay: 0.28,
            reciprocity_p: 0.92,
            clayden_desensitize: 0.12,
            pre_flash_fog: 0.012,
            redscale_exp2: 0.85,
            exp1_filter: OpticalColorFilter::Cool82C,
            exp1_filter_strength: 0.45,
            exp2_filter: OpticalColorFilter::None,
            exp2_filter_strength: 0.0,
            filter_factor_comp: true,
            sandwich_density_balance: 1.0,
            sandwich_base_layers: 1.5,
            darkroom_enlarger_comp_ev: 1.0,
            paper_split_ratio: 0.5,
            splitzer_mode: SplitzerMode::Off,
            splitzer_position: 0.5,
            splitzer_feather: 0.08,
            flip_horizontal: true,
            exp2_softness_sigma: 0.6,
        },
        DoubleExposurePreset {
            id: "splitzer_vertical".to_string(),
            label: "Splitzer 50/50".to_string(),
            description: "Halbkreis-Blende vor dem Objektiv für weiche mechanische Bildteilung auf einem Negativ.".to_string(),
            mode: DoubleExposureMode::InCameraEmulsion,
            exp1_ev: -0.1,
            exp2_ev: -0.1,
            sdr_highlight_expand: 0.25,
            intermittency_decay: 0.04,
            reciprocity_p: 1.0,
            clayden_desensitize: 0.0,
            pre_flash_fog: 0.0,
            redscale_exp2: 0.0,
            exp1_filter: OpticalColorFilter::None,
            exp1_filter_strength: 0.85,
            exp2_filter: OpticalColorFilter::None,
            exp2_filter_strength: 0.85,
            filter_factor_comp: true,
            sandwich_density_balance: 1.0,
            sandwich_base_layers: 1.5,
            darkroom_enlarger_comp_ev: 1.0,
            paper_split_ratio: 0.5,
            splitzer_mode: SplitzerMode::LeftRight,
            splitzer_position: 0.5,
            splitzer_feather: 0.14,
            flip_horizontal: false,
            exp2_softness_sigma: 0.0,
        },
        DoubleExposurePreset {
            id: "harris_duotone".to_string(),
            label: "Harris Orange / Blue".to_string(),
            description: "Klassisches Harris-Shutter-Prinzip mit Orange #21 & Blau 80A auf einem Frame.".to_string(),
            mode: DoubleExposureMode::InCameraEmulsion,
            exp1_ev: -0.85,
            exp2_ev: -0.85,
            sdr_highlight_expand: 0.30,
            intermittency_decay: 0.05,
            reciprocity_p: 1.0,
            clayden_desensitize: 0.0,
            pre_flash_fog: 0.0,
            redscale_exp2: 0.0,
            exp1_filter: OpticalColorFilter::Orange21,
            exp1_filter_strength: 0.88,
            exp2_filter: OpticalColorFilter::Blue80A,
            exp2_filter_strength: 0.90,
            filter_factor_comp: true,
            sandwich_density_balance: 1.0,
            sandwich_base_layers: 1.5,
            darkroom_enlarger_comp_ev: 1.0,
            paper_split_ratio: 0.5,
            splitzer_mode: SplitzerMode::Off,
            splitzer_position: 0.5,
            splitzer_feather: 0.08,
            flip_horizontal: false,
            exp2_softness_sigma: 0.0,
        },
        DoubleExposurePreset {
            id: "darkroom_sandwich".to_string(),
            label: "Negativ-Sandwich".to_string(),
            description: "Beer-Lambert-Dichtestapelung zweier entwickelter Negative (D₁ + D₂) im Vergrößerer.".to_string(),
            mode: DoubleExposureMode::NegativeSandwich,
            exp1_ev: -0.4,
            exp2_ev: -0.4,
            sdr_highlight_expand: 0.20,
            intermittency_decay: 0.0,
            reciprocity_p: 1.0,
            clayden_desensitize: 0.0,
            pre_flash_fog: 0.0,
            redscale_exp2: 0.0,
            exp1_filter: OpticalColorFilter::None,
            exp1_filter_strength: 0.85,
            exp2_filter: OpticalColorFilter::None,
            exp2_filter_strength: 0.85,
            filter_factor_comp: true,
            sandwich_density_balance: 1.0,
            sandwich_base_layers: 1.5,
            darkroom_enlarger_comp_ev: 1.15,
            paper_split_ratio: 0.5,
            splitzer_mode: SplitzerMode::Off,
            splitzer_position: 0.5,
            splitzer_feather: 0.08,
            flip_horizontal: false,
            exp2_softness_sigma: 0.0,
        },
        DoubleExposurePreset {
            id: "darkroom_split_print".to_string(),
            label: "Papier Split-Print".to_string(),
            description: "Zwei Vergrößerer-Belichtungen additiv auf einem Fotopapier (Schatten dominieren).".to_string(),
            mode: DoubleExposureMode::PaperSplitPrint,
            exp1_ev: 0.0,
            exp2_ev: 0.0,
            sdr_highlight_expand: 0.20,
            intermittency_decay: 0.0,
            reciprocity_p: 1.0,
            clayden_desensitize: 0.0,
            pre_flash_fog: 0.005,
            redscale_exp2: 0.0,
            exp1_filter: OpticalColorFilter::None,
            exp1_filter_strength: 0.85,
            exp2_filter: OpticalColorFilter::None,
            exp2_filter_strength: 0.85,
            filter_factor_comp: true,
            sandwich_density_balance: 1.0,
            sandwich_base_layers: 1.5,
            darkroom_enlarger_comp_ev: -0.9,
            paper_split_ratio: 0.5,
            splitzer_mode: SplitzerMode::Off,
            splitzer_position: 0.5,
            splitzer_feather: 0.08,
            flip_horizontal: false,
            exp2_softness_sigma: 0.0,
        },
    ]
}

pub fn apply_double_exposure_preset(params: &mut DoubleExposureParams, preset_id: &str) -> bool {
    let Some(p) = double_exposure_presets().into_iter().find(|p| p.id == preset_id) else {
        return false;
    };
    params.preset_id = p.id;
    params.mode = p.mode;
    params.exp1_ev = p.exp1_ev;
    params.exp2_ev = p.exp2_ev;
    params.sdr_highlight_expand = p.sdr_highlight_expand;
    params.intermittency_decay = p.intermittency_decay;
    params.reciprocity_p = p.reciprocity_p;
    params.clayden_desensitize = p.clayden_desensitize;
    params.pre_flash_fog = p.pre_flash_fog;
    params.redscale_exp2 = p.redscale_exp2;
    params.exp1_filter = p.exp1_filter;
    params.exp1_filter_strength = p.exp1_filter_strength;
    params.exp2_filter = p.exp2_filter;
    params.exp2_filter_strength = p.exp2_filter_strength;
    params.filter_factor_comp = p.filter_factor_comp;
    params.sandwich_density_balance = p.sandwich_density_balance;
    params.sandwich_base_layers = p.sandwich_base_layers;
    params.darkroom_enlarger_comp_ev = p.darkroom_enlarger_comp_ev;
    params.paper_split_ratio = p.paper_split_ratio;
    params.splitzer_mode = p.splitzer_mode;
    params.splitzer_position = p.splitzer_position;
    params.splitzer_feather = p.splitzer_feather;
    params.flip_horizontal = p.flip_horizontal;
    params.exp2_softness_sigma = p.exp2_softness_sigma;
    true
}
