use egui::{RichText, Ui};
use spektrafilm_studio::{
    DefectPolarity, LightLeakEdge, fresh_random_seed, light_leak_presets, scratch_presets,
};

use crate::components::{pill_button, section_card, studio_slider_f32};
use crate::state::StudioAppState;

const LEAK_EDGES: &[(LightLeakEdge, &str)] = &[
    (LightLeakEdge::Right, "Rechts"),
    (LightLeakEdge::Left, "Links"),
    (LightLeakEdge::Top, "Oben"),
    (LightLeakEdge::Bottom, "Unten"),
    (LightLeakEdge::CornerTopLeft, "Ecke OL"),
    (LightLeakEdge::CornerBottomRight, "Ecke UR"),
    (LightLeakEdge::VerticalHingeBand, "Scharnier"),
    (LightLeakEdge::SprocketEdge, "Perforation"),
];

const POLARITIES: &[(DefectPolarity, &str)] = &[
    (DefectPolarity::Auto, "Auto (Film)"),
    (DefectPolarity::Bright, "Hell (Negativ)"),
    (DefectPolarity::Dark, "Dunkel (Dia)"),
    (DefectPolarity::Mixed, "Gemischt"),
];

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let mut changed = false;

    // 1. Pre-Film Spectral Camera Light Leaks
    section_card(
        ui,
        &theme,
        "Kamera Light Leaks (Vor dem Film)",
        Some("Additives spektrales Streulicht im linearen Raum — durchläuft echte Filmkurve & Halation."),
        |ui| {
            let presets = light_leak_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &presets {
                    let active = state.recipe.analog_defects.light_leaks.preset_id == preset.id
                        && state.recipe.analog_defects.light_leaks.active == preset.params.active;
                    if pill_button(ui, &theme, &preset.label, active)
                        .on_hover_text(&preset.description)
                        .clicked()
                    {
                        preset.apply_to_recipe(&mut state.recipe);
                        changed = true;
                    }
                }
            });

            ui.add_space(6.0);
            let ll = &mut state.recipe.analog_defects.light_leaks;
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut ll.active, "Light Leaks aktiv").changed() {
                    if ll.active && ll.preset_id == "off" {
                        ll.preset_id = "custom".to_string();
                    }
                    changed = true;
                }
                if ll.active {
                    if pill_button(ui, &theme, "Neu würfeln", false)
                        .on_hover_text("Erzeugt eine neue zufällige Wolken- & Neigungs-Variation")
                        .clicked()
                    {
                        ll.seed = fresh_random_seed();
                        changed = true;
                    }
                    if ui
                        .checkbox(&mut ll.auto_randomize_seed, "Zufällig je Bild")
                        .on_hover_text("Würfelt für jedes neue Foto und jeden Batch-Export automatisch einen neuen Seed")
                        .changed()
                    {
                        changed = true;
                    }
                }
            });

            if ll.active {
                ui.add_space(4.0);
                ui.label(RichText::new("Kameradichtung / Position").small().color(theme.c_muted()));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    for &(edge, label) in LEAK_EDGES {
                        if pill_button(ui, &theme, label, ll.edge == edge).clicked() {
                            ll.edge = edge;
                            ll.preset_id = "custom".to_string();
                            changed = true;
                        }
                    }
                });
                ui.add_space(4.0);

                if studio_slider_f32(
                    ui,
                    &theme,
                    "Intensität",
                    &mut ll.intensity,
                    0.0..=2.0,
                    0.55,
                    2,
                    "",
                    "Stärke des linearen Lichteinfalls vor der Filmentwicklung.",
                ) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Position entlang Kante",
                    &mut ll.position,
                    0.0..=1.0,
                    0.5,
                    2,
                    "",
                    "Verschiebt den Schwerpunkt des Lichtlecks entlang der gewählten Kante/Scharnierachse.",
                ) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Breite / Eindringtiefe",
                    &mut ll.width,
                    0.05..=0.85,
                    0.28,
                    2,
                    "",
                    "Wie weit das Streulicht ins Bildfeld hineinreicht.",
                ) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Farbtemperatur (Rot ↔ Gold)",
                    &mut ll.warmth,
                    -1.0..=1.0,
                    -0.15,
                    2,
                    "",
                    "-1.0 = Tiefrot durch den Filmträger von hinten, 0.0 = feuriges Amber, +1.0 = warmes Gold.",
                ) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Streulicht-Saum",
                    &mut ll.flare_spread,
                    0.0..=1.0,
                    0.25,
                    2,
                    "",
                    "Weicher sekundärer Streulicht-Schleier über dem Hauptleck.",
                ) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Organische Wolken",
                    &mut ll.organic_roughness,
                    0.0..=1.0,
                    0.55,
                    2,
                    "",
                    "Unregelmäßige mehrstufige FBM-Lichtwolken statt gleichmäßiger Verläufe.",
                ) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }
            }
        },
    );

    // 2. Post-Film Procedural Emulsion Scratches, Dust & Hair Fibers
    section_card(
        ui,
        &theme,
        "Film-Kratzer, Staub & Fussel",
        Some("Globale Vektor-Defekte nach der Entwicklung — 100% kachelnahtfrei im Vollexport."),
        |ui| {
            let presets = scratch_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &presets {
                    let active = state.recipe.analog_defects.scratches.preset_id == preset.id
                        && state.recipe.analog_defects.scratches.active == preset.params.active;
                    if pill_button(ui, &theme, &preset.label, active)
                        .on_hover_text(&preset.description)
                        .clicked()
                    {
                        preset.apply_to_recipe(&mut state.recipe);
                        changed = true;
                    }
                }
            });

            ui.add_space(6.0);
            let sc = &mut state.recipe.analog_defects.scratches;
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut sc.active, "Kratzer & Staub aktiv").changed() {
                    if sc.active && sc.preset_id == "off" {
                        sc.preset_id = "custom".to_string();
                    }
                    changed = true;
                }
                if sc.active {
                    if pill_button(ui, &theme, "Neu würfeln", false)
                        .on_hover_text("Erzeugt eine neue zufällige Verteilung von Kratzern, Staub und Fusseln")
                        .clicked()
                    {
                        sc.seed = fresh_random_seed();
                        changed = true;
                    }
                    if ui
                        .checkbox(&mut sc.auto_randomize_seed, "Zufällig je Bild")
                        .on_hover_text("Jedes neu geladene Foto / Preset / Batch-Bild bekommt individuelle Kratzer & Staub")
                        .changed()
                    {
                        changed = true;
                    }
                }
            });

            if sc.active {
                ui.add_space(4.0);
                ui.label(RichText::new("Polarität (Negativ = hell · Dia = dunkel)").small().color(theme.c_muted()));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    for &(pol, label) in POLARITIES {
                        if pill_button(ui, &theme, label, sc.polarity == pol).clicked() {
                            sc.polarity = pol;
                            sc.preset_id = "custom".to_string();
                            changed = true;
                        }
                    }
                });
                ui.add_space(4.0);

                if studio_slider_f32(
                    ui,
                    &theme,
                    "Kratzer-Dichte",
                    &mut sc.scratch_density,
                    0.0..=1.0,
                    0.30,
                    2,
                    "",
                    "Anzahl vertikaler Filmtransport-Kratzer und gebogener Handhabungs-Ritzer.",
                ) {
                    sc.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Kratzer-Stärke",
                    &mut sc.scratch_intensity,
                    0.0..=1.0,
                    0.55,
                    2,
                    "",
                    "Deckkraft der Kratzer, Staubkörner und Fussel.",
                ) {
                    sc.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Kratzer-Breite",
                    &mut sc.scratch_width,
                    0.25..=2.5,
                    1.0,
                    2,
                    "×",
                    "Auflösungsunabhängige Strichstärke relativ zur Bildgröße.",
                ) {
                    sc.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Farb-Emulsionskratzer",
                    &mut sc.emulsion_color_scratches,
                    0.0..=1.0,
                    0.45,
                    2,
                    "",
                    "Anteil schichttiefenabhängiger Cyan/Rot/Gelb-Kratzer (bei S/W-Filmen automatisch monochrom).",
                ) {
                    sc.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Staub-Dichte",
                    &mut sc.dust_density,
                    0.0..=1.0,
                    0.35,
                    2,
                    "",
                    "Unregelmäßige organische Staubkörner auf Film oder Scannerglas.",
                ) {
                    sc.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Härchen / Fussel",
                    &mut sc.hair_fibers,
                    0.0..=1.0,
                    0.20,
                    2,
                    "",
                    "Feine gebogene Mikrofasern und Fussel.",
                ) {
                    sc.preset_id = "custom".to_string();
                    changed = true;
                }
            }
        },
    );

    if changed {
        state.mark_dirty();
    }
}
