use egui::{ComboBox, RichText, Ui};
use spektrafilm_lut::LutColorSpace;
use spektrafilm_studio::{LutPlacement, WorkflowMode};

use crate::components::{accent_button, pill_button, section_card, studio_slider_f32};
use crate::panels::PanelAction;
use crate::state::StudioAppState;

pub fn show(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let theme = state.theme.clone();
    let mut action = PanelAction::None;
    let mut changed = false;

    section_card(
        ui,
        &theme,
        "Lumix S9 / LUMIX Lab LUT (.cube / .vlt)",
        Some("Nutze deine eigenen Kamera-LUTs in voller Originalauflösung ohne LUMIX-Lab-Downscaling."),
        |ui| {
            if state.recipe.mode == WorkflowMode::Spektrafilm {
                ui.label(
                    RichText::new("Du bist aktuell im reinen Spektrafilm-Modus. Aktiviere oben 'Film + LUT' oder 'LUT + Optik', um deine Lumix-LUT einzubinden:")
                        .small()
                        .color(theme.c_muted()),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    if pill_button(ui, &theme, "Zu 'Film + LUT' wechseln", false).clicked() {
                        state.set_mode(WorkflowMode::SpektrafilmPlusLut);
                    }
                    if pill_button(ui, &theme, "Zu 'LUT + Optik' wechseln", false).clicked() {
                        state.set_mode(WorkflowMode::LutPlusAnalogOptics);
                    }
                });
            } else {
                let lut_label = state
                    .recipe
                    .lut
                    .lut_name
                    .as_deref()
                    .or(state.recipe.lut.lut_id.as_deref())
                    .unwrap_or("— Keine LUT gewählt —");
                ui.label(RichText::new("Aktive LUT").small().color(theme.c_muted()));
                ComboBox::from_id_salt("active_lut_combo")
                    .selected_text(lut_label)
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(state.recipe.lut.lut_id.is_none(), "Keine")
                            .clicked()
                        {
                            state.recipe.lut.lut_id = None;
                            state.recipe.lut.lut_name = None;
                            changed = true;
                        }
                        for l in &state.luts {
                            if ui
                                .selectable_label(
                                    state.recipe.lut.lut_id.as_deref() == Some(l.id.as_str()),
                                    format!("{} ({}³)", l.display_name, l.size),
                                )
                                .clicked()
                            {
                                state.recipe.lut.lut_id = Some(l.id.clone());
                                state.recipe.lut.lut_name = Some(l.display_name.clone());
                                state.recipe.lut.input_space = l.detected_space;
                                changed = true;
                            }
                        }
                    });

                ui.add_space(4.0);
                let mut pct = state.recipe.lut.strength * 100.0;
                if studio_slider_f32(
                    ui,
                    &theme,
                    "LUT-Stärke",
                    &mut pct,
                    0.0..=100.0,
                    100.0,
                    0,
                    " %",
                    "Mischt deine Lumix-LUT stufenlos im linearen Arbeitsfarbraum ein.",
                ) {
                    state.recipe.lut.strength = pct / 100.0;
                    changed = true;
                }

                ui.label(RichText::new("LUT-Eingangsraum").small().color(theme.c_muted()));
                ComboBox::from_id_salt("lut_input_space_combo")
                    .selected_text(match state.recipe.lut.input_space {
                        LutColorSpace::Srgb => "Standard / sRGB",
                        LutColorSpace::AdobeRgb => "Adobe RGB (1998)",
                        LutColorSpace::VLog => "Panasonic V-Log",
                    })
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        changed |= ui
                            .selectable_value(
                                &mut state.recipe.lut.input_space,
                                LutColorSpace::Srgb,
                                "Standard / sRGB",
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut state.recipe.lut.input_space,
                                LutColorSpace::AdobeRgb,
                                "Adobe RGB (1998)",
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut state.recipe.lut.input_space,
                                LutColorSpace::VLog,
                                "Panasonic V-Log",
                            )
                            .changed();
                    });

                if state.recipe.mode == WorkflowMode::SpektrafilmPlusLut {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Reihenfolge:");
                        if pill_button(
                            ui,
                            &theme,
                            "Nach Film",
                            state.recipe.lut.placement == LutPlacement::PostFilm,
                        )
                        .clicked()
                        {
                            state.recipe.lut.placement = LutPlacement::PostFilm;
                            changed = true;
                        }
                        if pill_button(
                            ui,
                            &theme,
                            "Vor Film",
                            state.recipe.lut.placement == LutPlacement::PreFilm,
                        )
                        .clicked()
                        {
                            state.recipe.lut.placement = LutPlacement::PreFilm;
                            changed = true;
                        }
                    });
                }
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if accent_button(ui, &theme, ".cube / .vlt importieren…", true).clicked() {
                    action = PanelAction::ImportLutDialog;
                }
            });
        },
    );

    section_card(
        ui,
        &theme,
        "Lumix S9 Kamera-LUT backen",
        Some("Exportiert deinen aktuellen Analogfilm-Farblook als 33³ .cube-Datei für Real-Time LUT auf deiner Lumix S9."),
        |ui| {
            if pill_button(ui, &theme, "S9 .cube Export öffnen…", false).clicked() {
                action = PanelAction::OpenS9LutExportDialog;
            }
        },
    );

    if changed {
        state.mark_dirty();
    }
    action
}
