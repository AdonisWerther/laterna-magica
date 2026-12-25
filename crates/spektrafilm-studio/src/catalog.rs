use serde::{Deserialize, Serialize};
use spektrafilm_core::profile::Profile;

use crate::recipe::{ScannerFxParams, StudioRecipe, WorkflowMode};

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
            || self.id.contains("vision3")
            || self.id.contains("verita")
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
            || self.id.contains("vision3")
            || self.id.contains("verita")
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
            aspect_hint: "4:3".into(),
            description: "Klassischer Normal-8-Schmalfilm — sehr grobes Korn, starke Halation & organischer Vintage-Look.".into(),
        },
        FilmFormatPreset {
            id: "super8".into(),
            label: "Super 8".into(),
            short_label: "Super 8".into(),
            width_mm: 5.79,
            aspect_hint: "4:3".into(),
            description: "Kodak Super-8-Format (5,79 mm Bildbreite) — ausgeprägtes Cine-Korn & weiche Mikrokontraste.".into(),
        },
        FilmFormatPreset {
            id: "16mm".into(),
            label: "16mm Cine".into(),
            short_label: "16mm".into(),
            width_mm: 10.26,
            aspect_hint: "4:3".into(),
            description: "Standard-16mm-Film (10,26 mm) — authentische Dokumentarfilm-Textur.".into(),
        },
        FilmFormatPreset {
            id: "super16".into(),
            label: "Super 16".into(),
            short_label: "Super 16".into(),
            width_mm: 12.52,
            aspect_hint: "1.66:1".into(),
            description: "Super-16-Kinoformat (12,52 mm) — beliebter Indie-Film-Look mit sichtbarer Struktur.".into(),
        },
        FilmFormatPreset {
            id: "half35".into(),
            label: "35mm Halbformat".into(),
            short_label: "Halb".into(),
            width_mm: 24.0,
            aspect_hint: "3:4".into(),
            description: "Halbformat 18×24 mm (Olympus Pen / Pentax 17) — lebendiges Korn bei guter Schärfe.".into(),
        },
        FilmFormatPreset {
            id: "super35".into(),
            label: "Super 35 (Cine)".into(),
            short_label: "Super 35".into(),
            width_mm: 24.89,
            aspect_hint: "1.85:1".into(),
            description: "Kino-35mm (24,89 mm, 4-perf / 3-perf) — klassischer Hollywood-Kinolook.".into(),
        },
        FilmFormatPreset {
            id: "35mm".into(),
            label: "35mm Kleinbild".into(),
            short_label: "35mm".into(),
            width_mm: 36.0,
            aspect_hint: "3:2".into(),
            description: "Standard-Kleinbild 24×36 mm — ausgewogene analoge Schärfe & feines Korn.".into(),
        },
        FilmFormatPreset {
            id: "mf645".into(),
            label: "Mittelformat 6×4,5 / 6×6".into(),
            short_label: "6×6".into(),
            width_mm: 56.0,
            aspect_hint: "1:1 / 4:3".into(),
            description: "120er Rollfilm (56 mm) — feinere Körnung & ruhige Tonwertübergänge.".into(),
        },
        FilmFormatPreset {
            id: "mf67".into(),
            label: "Mittelformat 6×7".into(),
            short_label: "6×7".into(),
            width_mm: 70.0,
            aspect_hint: "7:6".into(),
            description: "Mamiya RZ67 / Pentax 67 Format (70 mm) — hohe Detailtiefe & sanfte Textur.".into(),
        },
        FilmFormatPreset {
            id: "mf69".into(),
            label: "Mittelformat 6×9".into(),
            short_label: "6×9".into(),
            width_mm: 84.0,
            aspect_hint: "3:2".into(),
            description: "Fuji GW690 Format (84 mm) — extrem feines Korn bei voller 3:2-Proportion.".into(),
        },
        FilmFormatPreset {
            id: "lf45".into(),
            label: "Großformat 4×5\"".into(),
            short_label: "4×5\"".into(),
            width_mm: 120.0,
            aspect_hint: "5:4".into(),
            description: "Planfilm 4×5 Zoll (120 mm) — minimalstes Korn & maximale Auflösung.".into(),
        },
        FilmFormatPreset {
            id: "lf810".into(),
            label: "Großformat 8×10\"".into(),
            short_label: "8×10\"".into(),
            width_mm: 240.0,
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
    ]
}
