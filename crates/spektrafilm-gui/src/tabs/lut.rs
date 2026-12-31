use egui::{ComboBox, RichText, Ui};
use spektrafilm_lut::LutColorSpace;
use spektrafilm_studio::{LutPlacement, WorkflowMode, tr};

use crate::components::{accent_button, pill_button, section_card, segmented_tabs, studio_slider_f32};
use crate::panels::PanelAction;
use crate::state::StudioAppState;
use crate::theme::ModuleAccent;

pub fn show(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let theme = state.theme.clone();
    let lang = state.lang();
    let mut action = PanelAction::None;
    let mut changed = false;

    let modes = [
        (WorkflowMode::Spektrafilm, tr(lang, "app.mode_spektrafilm")),
        (WorkflowMode::SpektrafilmPlusLut, tr(lang, "app.mode_film_lut")),
        (WorkflowMode::LutPlusAnalogOptics, tr(lang, "app.mode_lut_optics")),
    ];
    let seg_items: Vec<(&str, bool)> = modes
        .iter()
        .map(|(m, lbl)| (*lbl, state.recipe.mode == *m))
        .collect();
    if let Some(idx) = segmented_tabs(ui, &theme, ModuleAccent::ScanLut.color(), &seg_items, true) {
        state.set_mode(modes[idx].0);
    }
    ui.add_space(6.0);

    section_card(
        ui,
        &theme,
        tr(lang, "lut.card_main_title"),
        Some(tr(lang, "lut.card_main_sub")),
        |ui| {
            if state.recipe.mode == WorkflowMode::Spektrafilm {
                ui.label(
                    RichText::new(tr(lang, "lut.spektra_mode_hint"))
                        .small()
                        .color(theme.c_muted()),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    if pill_button(ui, &theme, tr(lang, "lut.switch_film_lut"), false).clicked() {
                        state.set_mode(WorkflowMode::SpektrafilmPlusLut);
                    }
                    if pill_button(ui, &theme, tr(lang, "lut.switch_lut_optics"), false).clicked() {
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
                    .unwrap_or(tr(lang, "lut.none_selected"));
                ui.label(RichText::new(tr(lang, "lut.active_label")).small().color(theme.c_muted()));
                ComboBox::from_id_salt("active_lut_combo")
                    .selected_text(lut_label)
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(state.recipe.lut.lut_id.is_none(), tr(lang, "lut.none"))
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
                    tr(lang, "lut.strength"),
                    &mut pct,
                    0.0..=100.0,
                    100.0,
                    0,
                    " %",
                    tr(lang, "lut.strength_tip"),
                ) {
                    state.recipe.lut.strength = pct / 100.0;
                    changed = true;
                }

                ui.label(RichText::new(tr(lang, "lut.input_space")).small().color(theme.c_muted()));
                ComboBox::from_id_salt("lut_input_space_combo")
                    .selected_text(match state.recipe.lut.input_space {
                        LutColorSpace::Srgb => tr(lang, "lut.space_srgb"),
                        LutColorSpace::AdobeRgb => tr(lang, "lut.space_adobe_rgb"),
                        LutColorSpace::VLog => tr(lang, "lut.space_vlog"),
                        other => other.display_name(),
                    })
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        for sp in [
                            LutColorSpace::DisplayP3,
                            LutColorSpace::SLog3,
                            LutColorSpace::CLog3,
                            LutColorSpace::NLog,
                            LutColorSpace::FLog2,
                            LutColorSpace::AppleLog,
                        ] {
                            changed |= ui
                                .selectable_value(
                                    &mut state.recipe.lut.input_space,
                                    sp,
                                    sp.display_name(),
                                )
                                .changed();
                        }
                        changed |= ui
                            .selectable_value(
                                &mut state.recipe.lut.input_space,
                                LutColorSpace::Srgb,
                                tr(lang, "lut.space_srgb"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut state.recipe.lut.input_space,
                                LutColorSpace::AdobeRgb,
                                tr(lang, "lut.space_adobe_rgb"),
                            )
                            .changed();
                        changed |= ui
                            .selectable_value(
                                &mut state.recipe.lut.input_space,
                                LutColorSpace::VLog,
                                tr(lang, "lut.space_vlog"),
                            )
                            .changed();
                    });

                if state.recipe.mode == WorkflowMode::SpektrafilmPlusLut {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr(lang, "lut.order_label"));
                        if pill_button(
                            ui,
                            &theme,
                            tr(lang, "lut.order_post"),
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
                            tr(lang, "lut.order_pre"),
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
                if accent_button(ui, &theme, tr(lang, "lut.import_btn"), true).clicked() {
                    action = PanelAction::ImportLutDialog;
                }
            });
        },
    );

    section_card(
        ui,
        &theme,
        tr(lang, "lut.bake_card_title"),
        Some(tr(lang, "lut.bake_card_sub")),
        |ui| {
            if pill_button(ui, &theme, tr(lang, "lut.bake_btn"), false).clicked() {
                action = PanelAction::OpenS9LutExportDialog;
            }
        },
    );

    if changed {
        state.mark_dirty();
    }
    action
}
