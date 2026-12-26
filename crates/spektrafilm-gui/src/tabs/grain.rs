use egui::Ui;

use crate::components::{section_card, studio_slider_f32, studio_slider_f64};
use crate::state::StudioAppState;

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let mut changed = false;

    section_card(
        ui,
        &theme,
        "Physikalisches Silberhalogenid- & Farbwolken-Korn",
        Some("Echtes dichteabhängiges AgX-Kornmodell — reagiert automatisch auf das gewählte Filmformat (8mm–8×10\")."),
        |ui| {
            let gr = &mut state.recipe.runtime.film_render.grain;
            changed |= ui.checkbox(&mut gr.active, "Filmkorn aktiv").changed();

            if gr.active {
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "AgX-Kristallgröße",
                    &mut gr.agx_particle_area_um2,
                    0.04..=1.5,
                    0.2,
                    2,
                    " µm²",
                    "Physikalische Fläche der Silberhalogenid-Kristalle (0.10 = fein ISO 100, 0.25 = ISO 400, 0.6+ = grob ISO 1600/3200).",
                );

                // Grain color saturation (monochrome Frontier-style vs authentic RGB dye-clouds)
                let mut chroma_pct = state.recipe.grain_style.color_saturation * 100.0;
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Korn-Farbsättigung (Chroma)",
                    &mut chroma_pct,
                    0.0..=150.0,
                    100.0,
                    0,
                    " %",
                    "0 % = reines Monochrom-Korn (wie Frontier-Scanner); 100 % = authentische R/G/B-Farbwolken.",
                ) {
                    state.recipe.grain_style.color_saturation = chroma_pct / 100.0;
                    changed = true;
                }

                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Korn-Weichheit (Clump-Blur)",
                    &mut gr.blur,
                    0.0..=2.0,
                    0.75,
                    2,
                    " px",
                    "Verschmilzt Bilddetails & Korn organisch zu einer durchgehenden Emulsionsschicht.",
                );

                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Farbwolken-Weichheit (8mm/16mm)",
                    &mut gr.blur_dye_clouds_um,
                    0.0..=4.0,
                    1.6,
                    2,
                    " µm",
                    "Physikalische Farbstoffwolken-Größe — skaliert automatisch mit 1/Filmformat für echten 8mm/16mm-Look.",
                );

                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Acutance-Schärfung (Mult-USM)",
                    &mut gr.mult_usm[1],
                    0.0..=2.5,
                    1.1,
                    2,
                    "×",
                    "Chemische Kanten-Rückgewinnung (Darktable-Paar zum Clump-Blur) für organische analoge Schärfe.",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Acutance-Radius",
                    &mut gr.mult_usm[0],
                    0.2..=2.0,
                    0.7,
                    2,
                    " px",
                    "Radius der multiplikativen Emulsions-Unscharfmaske.",
                );

                changed |= ui
                    .checkbox(&mut gr.sublayers_active, "Emulsions-Sublayers (Fein/Mittel/Grob)")
                    .changed();
                if gr.sublayers_active {
                    let mut sub = gr.n_sub_layers as f32;
                    if studio_slider_f32(
                        ui,
                        &theme,
                        "Sublayer-Anzahl",
                        &mut sub,
                        1.0..=3.0,
                        1.0,
                        0,
                        "",
                        "Mehrere überlagerte Kristallschichten für noch organischere Textur.",
                    ) {
                        gr.n_sub_layers = sub.round().clamp(1.0, 3.0) as u32;
                        changed = true;
                    }
                }
            }
        },
    );

    if state.recipe.runtime.film_render.grain.active {
        section_card(
            ui,
            &theme,
            "Korn-Verteilung, Mikrostruktur & RGB-Kanäle",
            Some("Feinabstimmung von Schatten-/Lichter-Korn und Kanal-Gewichtung."),
            |ui| {
                let gr = &mut state.recipe.runtime.film_render.grain;

                // Master uniformity convenience slider (adjusts all 3 channels proportionally)
                let mut avg_u = ((gr.uniformity[0] + gr.uniformity[1] + gr.uniformity[2]) / 3.0) as f32;
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Uniformität (Lichter-Ruhe)",
                    &mut avg_u,
                    0.50..=1.0,
                    0.976,
                    3,
                    "",
                    "Höhere Werte lassen dichte Lichter glatter wirken; niedrigere Werte bringen mehr Korn in helle Flächen.",
                ) {
                    gr.uniformity = [avg_u as f64; 3];
                    changed = true;
                }

                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Mikrostruktur-Stärke",
                    &mut gr.micro_structure[0],
                    0.0..=1.0,
                    0.2,
                    2,
                    "",
                    "Organisches Klumpen (Clumping) kleiner Korngruppen.",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Mikrostruktur-Größe",
                    &mut gr.micro_structure[1],
                    5.0..=100.0,
                    30.0,
                    0,
                    " µm",
                    "Räumliche Skala der Korn-Cluster.",
                );

                egui::CollapsingHeader::new("Pro-Kanal Skalierung (R / G / B)")
                    .default_open(false)
                    .show(ui, |ui| {
                        changed |= studio_slider_f64(ui, &theme, "Rot-Schicht (Cyan)", &mut gr.agx_particle_scale[0], 0.2..=5.0, 1.6, 2, "×", "");
                        changed |= studio_slider_f64(ui, &theme, "Grün-Schicht (Magenta)", &mut gr.agx_particle_scale[1], 0.2..=5.0, 1.6, 2, "×", "");
                        changed |= studio_slider_f64(ui, &theme, "Blau-Schicht (Gelb)", &mut gr.agx_particle_scale[2], 0.2..=6.0, 3.2, 2, "×", "");
                    });
            },
        );
    }

    if changed {
        state.mark_dirty();
    }
}
