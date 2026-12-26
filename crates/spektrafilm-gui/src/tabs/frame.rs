use egui::{ComboBox, RichText, Ui};
use spektrafilm_studio::{
    FrameAspectRatio, FrameColorMode, FrameFitMode, PaperSurfaceFinish, frame_presets,
};

use crate::components::{pill_button, section_card, studio_slider_f32};
use crate::state::StudioAppState;

const ASPECT_OPTIONS: &[(FrameAspectRatio, &str)] = &[
    (FrameAspectRatio::Original, "Original-Format"),
    (FrameAspectRatio::Ratio1x1, "1:1 (Quadrat)"),
    (FrameAspectRatio::Ratio4x5, "4:5 (Portrait / Galerie)"),
    (FrameAspectRatio::Ratio5x4, "5:4 (Querformat 4×5\")"),
    (FrameAspectRatio::Ratio3x2, "3:2 (Kleinbild)"),
    (FrameAspectRatio::Ratio2x3, "2:3 (Hochkant)"),
    (FrameAspectRatio::Ratio4x3, "4:3 (Mittelformat / 8mm)"),
    (FrameAspectRatio::Ratio16x9, "16:9 (Kino)"),
    (FrameAspectRatio::Polaroid600, "Polaroid 600 / SX-70 (88,9×106,7 mm)"),
    (FrameAspectRatio::InstaxMini, "Instax Mini (54×86 mm)"),
    (FrameAspectRatio::InstaxSquare, "Instax Square (72×86 mm)"),
    (FrameAspectRatio::InstaxWide, "Instax Wide (108×86 mm)"),
];

const QUICK_COLORS: &[(&str, [u8; 3])] = &[
    ("Warmweiß", [247, 244, 236]),
    ("Reinweiß", [250, 250, 248]),
    ("Creme", [242, 235, 220]),
    ("Baryt Elfenbein", [238, 234, 225]),
    ("Schiefer", [42, 44, 48]),
    ("Schwarz", [20, 21, 23]),
];

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let mut changed = false;

    // 1. Curated Paper Frame & Instant Film Presets (Polaroid / Instax / Baryta)
    section_card(
        ui,
        &theme,
        "Fotopapier-Rahmen & Sofortbild",
        Some("Simulierter Abzugsrand aus dem gewählten Fotopapier oder als Polaroid / Instax Sofortbild (100% Fotoauflösung)."),
        |ui| {
            let presets = frame_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                for preset in &presets {
                    let active = state.recipe.paper_frame.preset_id == preset.id
                        && state.recipe.paper_frame.active == preset.params.active;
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
            let pf = &mut state.recipe.paper_frame;
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut pf.active, "Rahmen aktiv").changed() {
                    if pf.active && pf.preset_id == "off" {
                        pf.preset_id = "custom".to_string();
                    }
                    changed = true;
                }
                if pill_button(ui, &theme, "Vorschau-Schatten", state.theme.canvas_card_shadow)
                    .on_hover_text("Plastischen Karten-Schatten um das Bild in der Vorschau ein-/ausschalten (nicht im Export)")
                    .clicked()
                {
                    state.theme.canvas_card_shadow = !state.theme.canvas_card_shadow;
                    state.theme_dirty = true;
                }
            });
        },
    );

    if state.recipe.paper_frame.active {
        // 2. Format, Fit Mode & Border Geometry
        section_card(
            ui,
            &theme,
            "Seitenformat & Randdicke",
            Some("Das Foto selbst wird nie herunterskaliert — Cover beschneidet mittig 1:1, Contain passt unbeschnitten ein."),
            |ui| {
                let pf = &mut state.recipe.paper_frame;
                let cur_aspect = ASPECT_OPTIONS
                    .iter()
                    .find(|(a, _)| *a == pf.aspect_ratio)
                    .map(|(_, l)| *l)
                    .unwrap_or("Original-Format");

                ComboBox::from_id_salt("frame_aspect_combo")
                    .selected_text(cur_aspect)
                    .truncate()
                    .width((ui.available_width() - 12.0).clamp(120.0, 340.0))
                    .show_ui(ui, |ui| {
                        for &(ar, label) in ASPECT_OPTIONS {
                            if ui.selectable_label(pf.aspect_ratio == ar, label).clicked() {
                                pf.aspect_ratio = ar;
                                pf.preset_id = "custom".to_string();
                                // Automatically initialize iconic bottom chin when picking instant formats
                                match ar {
                                    FrameAspectRatio::Polaroid600 => {
                                        pf.fit_mode = FrameFitMode::Cover;
                                        pf.border_thickness = 0.063;
                                        pf.bottom_chin_extra = 0.190;
                                        pf.surface_finish = PaperSurfaceFinish::InstantGloss;
                                    }
                                    FrameAspectRatio::InstaxMini => {
                                        pf.fit_mode = FrameFitMode::Cover;
                                        pf.border_thickness = 0.087;
                                        pf.bottom_chin_extra = 0.260;
                                        pf.surface_finish = PaperSurfaceFinish::InstantGloss;
                                    }
                                    FrameAspectRatio::InstaxSquare => {
                                        pf.fit_mode = FrameFitMode::Cover;
                                        pf.border_thickness = 0.081;
                                        pf.bottom_chin_extra = 0.210;
                                        pf.surface_finish = PaperSurfaceFinish::InstantGloss;
                                    }
                                    FrameAspectRatio::InstaxWide => {
                                        pf.fit_mode = FrameFitMode::Cover;
                                        pf.border_thickness = 0.072;
                                        pf.bottom_chin_extra = 0.210;
                                        pf.surface_finish = PaperSurfaceFinish::InstantGloss;
                                    }
                                    _ => {}
                                }
                                changed = true;
                            }
                        }
                    });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    ui.label(RichText::new("Einpassung:").small().color(theme.c_muted()));
                    if pill_button(ui, &theme, "Einpassen (Ganz)", pf.fit_mode == FrameFitMode::Contain)
                        .on_hover_text("Behält 100% des Fotos unbeschnitten im Rahmen")
                        .clicked()
                    {
                        pf.fit_mode = FrameFitMode::Contain;
                        pf.preset_id = "custom".to_string();
                        changed = true;
                    }
                    if pill_button(ui, &theme, "Zuschneiden (Fenster)", pf.fit_mode == FrameFitMode::Cover)
                        .on_hover_text("Beschneidet mittig exakt auf das Bildfenster (Standard für Polaroid/Instax)")
                        .clicked()
                    {
                        pf.fit_mode = FrameFitMode::Cover;
                        pf.preset_id = "custom".to_string();
                        changed = true;
                    }
                });

                ui.add_space(6.0);
                let mut thick_pct = pf.border_thickness * 100.0;
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Randdicke (Seite & Oben)",
                    &mut thick_pct,
                    0.0..=35.0,
                    5.5,
                    1,
                    " %",
                    "Rahmenbreite relativ zur kurzen Kante des Fotos.",
                ) {
                    pf.border_thickness = (thick_pct / 100.0).clamp(0.0, 0.35);
                    pf.preset_id = "custom".to_string();
                    changed = true;
                }

                let mut chin_pct = pf.bottom_chin_extra * 100.0;
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Unterer Zusatzrand (Sofortbild / Galerie)",
                    &mut chin_pct,
                    0.0..=35.0,
                    0.0,
                    1,
                    " %",
                    "Verbreitert den unteren Rand für Polaroid-, Instax- oder Ausstellungs-Optik.",
                ) {
                    pf.bottom_chin_extra = (chin_pct / 100.0).clamp(0.0, 0.35);
                    pf.preset_id = "custom".to_string();
                    changed = true;
                }
            },
        );

        // 3. Paper Material, Color & Surface Texture
        section_card(
            ui,
            &theme,
            "Fotopapier-Farbe & Oberfläche",
            Some("Nutzt den echten gemessenen Papierweiß-Ton aus dem aktiven Fotopapier (Tab Labor) oder eine freie Farbe."),
            |ui| {
                let pf = &mut state.recipe.paper_frame;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    for (mode, label) in [
                        (FrameColorMode::SelectedPaper, "Gewähltes Fotopapier"),
                        (FrameColorMode::PaperTinted, "Papier getönt"),
                        (FrameColorMode::CustomColor, "Freie Farbe"),
                    ] {
                        if pill_button(ui, &theme, label, pf.color_mode == mode).clicked() {
                            pf.color_mode = mode;
                            pf.preset_id = "custom".to_string();
                            changed = true;
                        }
                    }
                });

                if pf.color_mode != FrameColorMode::SelectedPaper {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Rahmenfarbe:").small().color(theme.c_muted()));
                        if ui.color_edit_button_srgb(&mut pf.custom_color_srgb).changed() {
                            pf.preset_id = "custom".to_string();
                            changed = true;
                        }
                        for &(name, rgb) in QUICK_COLORS {
                            if pill_button(ui, &theme, name, pf.custom_color_srgb == rgb).clicked() {
                                pf.custom_color_srgb = rgb;
                                pf.preset_id = "custom".to_string();
                                changed = true;
                            }
                        }
                    });
                } else {
                    let active_paper = state
                        .recipe
                        .print_profile
                        .as_deref()
                        .and_then(|id| state.print_catalog.iter().find(|p| p.id == id))
                        .map(|p| p.display_name.clone())
                        .unwrap_or_else(|| "Auto (passendes Fotopapier zum Film)".to_string());
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("Papier-Basis: {active_paper}"))
                            .small()
                            .color(theme.c_secondary()),
                    );
                }

                ui.add_space(6.0);
                ui.label(RichText::new("Papier-Oberfläche").small().color(theme.c_muted()));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    for (finish, label) in [
                        (PaperSurfaceFinish::BarytaFiber, "Baryt-Faser"),
                        (PaperSurfaceFinish::RcPearl, "PE-Perle"),
                        (PaperSurfaceFinish::InstantGloss, "Sofortbild-Glanz"),
                        (PaperSurfaceFinish::MatteCotton, "Baumwoll-Matt"),
                    ] {
                        if pill_button(ui, &theme, label, pf.surface_finish == finish).clicked() {
                            pf.surface_finish = finish;
                            pf.preset_id = "custom".to_string();
                            changed = true;
                        }
                    }
                });

                ui.add_space(6.0);
                if studio_slider_f32(
                    ui,
                    &theme,
                    "Papierstruktur / Faser",
                    &mut pf.paper_texture,
                    0.0..=1.0,
                    0.35,
                    2,
                    "",
                    "Feine physikalische Papierkorn- und Fasermikrostruktur im Rand.",
                ) {
                    pf.preset_id = "custom".to_string();
                    changed = true;
                }

                if studio_slider_f32(
                    ui,
                    &theme,
                    "Vertiefte Bildfenster-Kante",
                    &mut pf.inner_bevel,
                    0.0..=1.0,
                    0.35,
                    2,
                    "",
                    "Plastischer Schatten- und Lichtkanten-Übergang zwischen Papierrahmen und Foto.",
                ) {
                    pf.preset_id = "custom".to_string();
                    changed = true;
                }
            },
        );
    }

    if changed {
        state.mark_dirty();
    }
}
