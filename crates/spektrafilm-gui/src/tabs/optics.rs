use egui::{ComboBox, Ui};
use spektrafilm_studio::WorkflowMode;

use crate::components::{section_card, studio_slider_f32, studio_slider_f64};
use crate::state::StudioAppState;

const DIFFUSION_FAMILIES: &[(&str, &str)] = &[
    ("black_pro_mist", "Tiffen Black Pro Mist"),
    ("pro_mist", "Tiffen Pro Mist (Weicher)"),
    ("glimmerglass", "Tiffen Glimmerglass (Kristallin)"),
    ("cinebloom", "Moment CineBloom (Warm/Weit)"),
];

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let mut changed = false;

    if state.recipe.mode == WorkflowMode::LutPlusAnalogOptics {
        section_card(ui, &theme, "Belichtung (LUT + Optik)", None, |ui| {
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Belichtung",
                &mut state.recipe.runtime.camera.exposure_compensation_ev,
                -3.0..=3.0,
                0.0,
                2,
                " EV",
                "Lineare Belichtungskorrektur vor der Lumix-LUT.",
            );
        });
    }

    // 1. Halation & Emulsion Scatter
    section_card(
        ui,
        &theme,
        "Halation (Lichthof) & Emulsions-Streuung",
        Some("Rückreflexion heller Lichtquellen an der Filmträger-Schicht (roter/oranger Lichthof)."),
        |ui| {
            let hal = &mut state.recipe.runtime.film_render.halation;
            changed |= ui.checkbox(&mut hal.active, "Halation & Streuung aktiv").changed();
            if hal.active {
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Halation-Stärke",
                    &mut hal.halation_amount,
                    0.0..=3.0,
                    1.0,
                    2,
                    "×",
                    "Intensität der rötlichen Lichthöfe um helle Lichter (z.B. CineStill/Vision3 Look).",
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Halation-Radius",
                    &mut hal.halation_spatial_scale,
                    0.2..=3.0,
                    1.0,
                    2,
                    "×",
                    "Ausdehnung des Lichthofs relativ zum gewählten Filmformat.",
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Emulsions-Streuung (Scatter)",
                    &mut hal.scatter_amount,
                    0.0..=2.5,
                    1.0,
                    2,
                    "×",
                    "Feine Lichtstreuung direkt innerhalb der Emulsionsschicht.",
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Scatter-Radius",
                    &mut hal.scatter_spatial_scale,
                    0.2..=3.0,
                    1.0,
                    2,
                    "×",
                    "Räumliche Breite der inneren Emulsionsstreuung.",
                );

                egui::CollapsingHeader::new("Feinabstimmung (R/G/B, Bounces & Highlight-Boost)")
                    .default_open(false)
                    .show(ui, |ui| {
                        changed |= studio_slider_f64(
                            ui,
                            &theme,
                            "Rot-Anteil (R)",
                            &mut hal.halation_strength[0],
                            0.0..=0.25,
                            0.05,
                            3,
                            "",
                            "Stärke der roten Lichthof-Komponente.",
                        );
                        changed |= studio_slider_f64(
                            ui,
                            &theme,
                            "Grün-Anteil (G)",
                            &mut hal.halation_strength[1],
                            0.0..=0.15,
                            0.015,
                            3,
                            "",
                            "Stärke der grünen/gelblichen Lichthof-Komponente.",
                        );
                        changed |= studio_slider_f64(
                            ui,
                            &theme,
                            "Blau-Anteil (B)",
                            &mut hal.halation_strength[2],
                            0.0..=0.10,
                            0.0,
                            3,
                            "",
                            "Stärke der blauen Lichthof-Komponente.",
                        );
                        changed |= studio_slider_f32(
                            ui,
                            &theme,
                            "Highlight-Boost",
                            &mut hal.boost_ev,
                            0.0..=3.0,
                            0.0,
                            2,
                            " EV",
                            "Verstärkt sehr helle Spitzlichter für dramatischeres Glühen.",
                        );
                        changed |= studio_slider_f32(
                            ui,
                            &theme,
                            "Highlight-Schutzgrenze",
                            &mut hal.protect_ev,
                            1.0..=8.0,
                            4.0,
                            1,
                            " EV",
                            "Schützt extrem helle Bereiche vor Übersteuerung durch Boost.",
                        );
                        changed |= studio_slider_f64(
                            ui,
                            &theme,
                            "Bounce-Abfall",
                            &mut hal.halation_bounce_decay,
                            0.1..=0.95,
                            0.5,
                            2,
                            "",
                            "Abklingfaktor bei mehrfachen Träger-Reflexionen.",
                        );
                        changed |= ui
                            .checkbox(&mut hal.halation_renormalize, "Energie-Erhaltung (Renormalize)")
                            .changed();
                    });
            }
        },
    );

    // 2. Physical Camera Diffusion Filter (4 real filter families!)
    section_card(
        ui,
        &theme,
        "Kamera-Diffusionsfilter (Mist / Glow)",
        Some("Physikalische 2D-PSF-Simulation realer Vorsatzfilter vor dem Objektiv."),
        |ui| {
            let df = &mut state.recipe.runtime.camera.diffusion_filter;
            changed |= ui.checkbox(&mut df.active, "Diffusionsfilter aktiv").changed();
            if df.active {
                let current_name = DIFFUSION_FAMILIES
                    .iter()
                    .find(|(id, _)| *id == df.filter_family)
                    .map(|(_, l)| *l)
                    .unwrap_or("Tiffen Black Pro Mist");
                ComboBox::from_label("Filtertyp")
                    .selected_text(current_name)
                    .width(210.0)
                    .show_ui(ui, |ui| {
                        for &(id, label) in DIFFUSION_FAMILIES {
                            if ui.selectable_label(df.filter_family == id, label).clicked() {
                                df.filter_family = id.to_string();
                                changed = true;
                            }
                        }
                    });
                ui.add_space(4.0);
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Filterstärke (Stop)",
                    &mut df.strength,
                    0.05..=2.0,
                    0.5,
                    2,
                    "",
                    "Typische Werte: 0.125 (1/8), 0.25 (1/4), 0.5 (1/2), 1.0 (1), 2.0 (2).",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Halo-Wärme",
                    &mut df.halo_warmth,
                    -1.0..=1.5,
                    0.0,
                    2,
                    "",
                    "Positive Werte verschieben den äußeren Glow ins Warme/Goldene.",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Räumliche Skalierung",
                    &mut df.spatial_scale,
                    0.3..=2.5,
                    1.0,
                    2,
                    "×",
                    "Vergrößert oder verkleinert den Diffusions-Halo.",
                );

                egui::CollapsingHeader::new("Core / Halo / Bloom Feintuning")
                    .default_open(false)
                    .show(ui, |ui| {
                        changed |= studio_slider_f32(ui, &theme, "Core-Intensität", &mut df.core_intensity, 0.0..=2.0, 1.0, 2, "×", "");
                        changed |= studio_slider_f32(ui, &theme, "Halo-Intensität", &mut df.halo_intensity, 0.0..=2.0, 1.0, 2, "×", "");
                        changed |= studio_slider_f32(ui, &theme, "Bloom-Intensität", &mut df.bloom_intensity, 0.0..=2.0, 1.0, 2, "×", "");
                    });
            }
        },
    );

    // 3. Lens Optics, UV/IR Spectral Filters & Digital/AI Pre-Conditioning
    section_card(
        ui,
        &theme,
        "Objektiv-Optik & KI-Kunst / S24 Glättung",
        Some("Nimmt überschärften Smartphone-JPGs und KI-Grafiken die digitale Härte."),
        |ui| {
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Objektiv-Weichheit (Filmebene)",
                &mut state.recipe.runtime.camera.lens_blur_um,
                0.0..=25.0,
                0.0,
                1,
                " µm",
                "Physikalische Objektiv-MTF-Weichheit in Mikrometern auf dem Film (perfekt für Vintage-Look).",
            );
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Digitale Entschärfung (Pre-Blur)",
                &mut state.recipe.preconditioning.softening_sigma,
                0.0..=2.5,
                0.0,
                2,
                " px",
                "Glättet digitale Überschärfung von Samsung S24 JPGs oder KI-Bildern vor der Filmentwicklung.",
            );
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Spitzlicht-Schutz (Headroom)",
                &mut state.recipe.preconditioning.highlight_headroom,
                0.0..=1.0,
                0.0,
                2,
                "",
                "Komprimiert harte digitale Spitzlichter weich in den analogen Schulterbereich.",
            );

            egui::CollapsingHeader::new("Spektrale UV / IR Vorsatzfilter")
                .default_open(false)
                .show(ui, |ui| {
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "UV-Filter Stärke",
                        &mut state.recipe.runtime.camera.filter_uv[0],
                        0.0..=1.0,
                        0.0,
                        2,
                        "",
                        "Blockt kurzwelliges UV-Licht (reduziert Blaustich bei Dunst).",
                    );
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "UV-Grenze",
                        &mut state.recipe.runtime.camera.filter_uv[1],
                        360.0..=450.0,
                        410.0,
                        0,
                        " nm",
                        "Wellenlängen-Cutoff des UV-Sperrfilters.",
                    );
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "IR-Filter Stärke",
                        &mut state.recipe.runtime.camera.filter_ir[0],
                        0.0..=1.0,
                        0.0,
                        2,
                        "",
                        "Blockt langwelliges Rot/Nah-Infrarot.",
                    );
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "IR-Grenze",
                        &mut state.recipe.runtime.camera.filter_ir[1],
                        620.0..=720.0,
                        675.0,
                        0,
                        " nm",
                        "Wellenlängen-Cutoff des IR-Sperrfilters.",
                    );
                });
        },
    );

    if changed {
        state.mark_dirty();
    }
}
