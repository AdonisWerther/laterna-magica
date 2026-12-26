use egui::{ComboBox, RichText, Ui};
use spektrafilm_studio::{
    DepthSource, WorkflowMode, bokeh_presets, ca_presets, halation_presets, tr, tr_catalog, tr_fmt,
};

use crate::components::{pill_button, section_card, studio_slider_f32, studio_slider_f64};
use crate::panels::PanelAction;
use crate::state::StudioAppState;

const DIFFUSION_FAMILIES: &[(&str, &str)] = &[
    ("black_pro_mist", "optics.diff_black_pro_mist"),
    ("pro_mist", "optics.diff_pro_mist"),
    ("glimmerglass", "optics.diff_glimmerglass"),
    ("cinebloom", "optics.diff_cinebloom"),
];

pub fn show(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let theme = state.theme.clone();
    let lang = state.lang();
    let mut changed = false;
    let mut action = PanelAction::None;

    if state.recipe.mode == WorkflowMode::LutPlusAnalogOptics {
        section_card(ui, &theme, tr(lang, "optics.exp_card_title"), None, |ui| {
            changed |= studio_slider_f32(
                ui,
                &theme,
                tr(lang, "optics.exp_label"),
                &mut state.recipe.runtime.camera.exposure_compensation_ev,
                -3.0..=3.0,
                0.0,
                2,
                " EV",
                tr(lang, "optics.exp_tip"),
            );
        });
    }

    // 1. Halation & Emulsion Scatter
    section_card(
        ui,
        &theme,
        tr(lang, "optics.hal_card_title"),
        Some(tr(lang, "optics.hal_card_sub")),
        |ui| {
            let h_presets = halation_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &h_presets {
                    let h = &state.recipe.runtime.film_render.halation;
                    let selected = if preset.active {
                        h.active
                            && (h.halation_amount - preset.halation_amount).abs() < 0.05
                            && (h.halation_spatial_scale - preset.halation_spatial_scale).abs() < 0.1
                    } else {
                        !h.active
                    };
                    let lbl = tr_catalog(lang, &format!("catalog.halation.{}.label", preset.id), &preset.label);
                    let desc = tr_catalog(lang, &format!("catalog.halation.{}.desc", preset.id), &preset.description);
                    if pill_button(ui, &theme, &lbl, selected)
                        .on_hover_text(&desc)
                        .clicked()
                    {
                        preset.apply_to_recipe(&mut state.recipe);
                        changed = true;
                    }
                }
            });
            ui.add_space(6.0);

            let hal = &mut state.recipe.runtime.film_render.halation;
            changed |= ui.checkbox(&mut hal.active, tr(lang, "optics.hal_active")).changed();
            if hal.active {
                changed |= studio_slider_f64(ui, &theme, tr(lang, "optics.hal_amount"), &mut hal.halation_amount, 0.0..=4.0, 1.5, 2, "×", tr(lang, "optics.hal_amount_tip"));
                changed |= studio_slider_f64(ui, &theme, tr(lang, "optics.hal_radius"), &mut hal.halation_spatial_scale, 0.2..=6.0, 2.2, 2, "×", tr(lang, "optics.hal_radius_tip"));
                changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.hal_boost"), &mut hal.boost_ev, 0.0..=4.0, 1.2, 2, " EV", tr(lang, "optics.hal_boost_tip"));
                changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.hal_protect"), &mut hal.protect_ev, 0.5..=5.0, 2.2, 2, " EV", tr(lang, "optics.hal_protect_tip"));
                changed |= studio_slider_f64(ui, &theme, tr(lang, "optics.hal_scatter"), &mut hal.scatter_amount, 0.0..=2.5, 1.0, 2, "×", tr(lang, "optics.hal_scatter_tip"));
                changed |= studio_slider_f64(ui, &theme, tr(lang, "optics.hal_scatter_radius"), &mut hal.scatter_spatial_scale, 0.2..=3.0, 1.0, 2, "×", tr(lang, "optics.hal_scatter_radius_tip"));

                egui::CollapsingHeader::new(tr(lang, "optics.hal_advanced"))
                    .id_salt("optics_hal_adv")
                    .default_open(false)
                    .show(ui, |ui| {
                        changed |= studio_slider_f64(ui, &theme, tr(lang, "optics.hal_red"), &mut hal.halation_strength[0], 0.0..=0.35, 0.085, 3, "", tr(lang, "optics.hal_red_tip"));
                        changed |= studio_slider_f64(ui, &theme, tr(lang, "optics.hal_green"), &mut hal.halation_strength[1], 0.0..=0.18, 0.024, 3, "", tr(lang, "optics.hal_green_tip"));
                        changed |= studio_slider_f64(ui, &theme, tr(lang, "optics.hal_blue"), &mut hal.halation_strength[2], 0.0..=0.10, 0.0, 3, "", tr(lang, "optics.hal_blue_tip"));
                        changed |= studio_slider_f64(ui, &theme, tr(lang, "optics.hal_bounce"), &mut hal.halation_bounce_decay, 0.1..=0.95, 0.5, 2, "", tr(lang, "optics.hal_bounce_tip"));
                        changed |= ui.checkbox(&mut hal.halation_renormalize, tr(lang, "optics.hal_renorm")).changed();
                    });
            }
        },
    );

    // 2. Physical Camera Diffusion Filter
    section_card(
        ui,
        &theme,
        tr(lang, "optics.diff_card_title"),
        Some(tr(lang, "optics.diff_card_sub")),
        |ui| {
            let df = &mut state.recipe.runtime.camera.diffusion_filter;
            changed |= ui.checkbox(&mut df.active, tr(lang, "optics.diff_active")).changed();
            if df.active {
                let current_key = DIFFUSION_FAMILIES
                    .iter()
                    .find(|(id, _)| *id == df.filter_family)
                    .map(|(_, k)| *k)
                    .unwrap_or("optics.diff_black_pro_mist");
                ui.label(RichText::new(tr(lang, "optics.diff_type")).small().color(theme.c_muted()));
                ComboBox::from_id_salt("camera_diff_filter_combo")
                    .selected_text(tr(lang, current_key))
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        for &(id, key) in DIFFUSION_FAMILIES {
                            if ui.selectable_label(df.filter_family == id, tr(lang, key)).clicked() {
                                df.filter_family = id.to_string();
                                changed = true;
                            }
                        }
                    });
                ui.add_space(4.0);
                changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.diff_strength"), &mut df.strength, 0.05..=2.0, 0.5, 2, "", tr(lang, "optics.diff_strength_tip"));
                changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.diff_warmth"), &mut df.halo_warmth, -1.0..=1.5, 0.0, 2, "", tr(lang, "optics.diff_warmth_tip"));
                changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.diff_scale"), &mut df.spatial_scale, 0.3..=2.5, 1.0, 2, "×", tr(lang, "optics.diff_scale_tip"));

                egui::CollapsingHeader::new(tr(lang, "optics.diff_advanced"))
                    .id_salt("optics_diff_adv")
                    .default_open(false)
                    .show(ui, |ui| {
                        changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.diff_core"), &mut df.core_intensity, 0.0..=2.0, 1.0, 2, "×", "");
                        changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.diff_halo"), &mut df.halo_intensity, 0.0..=2.0, 1.0, 2, "×", "");
                        changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.diff_bloom"), &mut df.bloom_intensity, 0.0..=2.0, 1.0, 2, "×", "");
                    });
            }
        },
    );

    // 3. Lens Optics, UV/IR Spectral Filters & Digital/AI Pre-Conditioning
    section_card(
        ui,
        &theme,
        tr(lang, "optics.lens_card_title"),
        Some(tr(lang, "optics.lens_card_sub")),
        |ui| {
            changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.lens_blur"), &mut state.recipe.runtime.camera.lens_blur_um, 0.0..=25.0, 0.0, 1, " µm", tr(lang, "optics.lens_blur_tip"));
            changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.pre_blur"), &mut state.recipe.preconditioning.softening_sigma, 0.0..=2.5, 0.0, 2, " px", tr(lang, "optics.pre_blur_tip"));
            changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.headroom"), &mut state.recipe.preconditioning.highlight_headroom, 0.0..=1.0, 0.0, 2, "", tr(lang, "optics.headroom_tip"));

            egui::CollapsingHeader::new(tr(lang, "optics.uv_ir_header"))
                .id_salt("optics_uv_ir")
                .default_open(false)
                .show(ui, |ui| {
                    changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.uv_strength"), &mut state.recipe.runtime.camera.filter_uv[0], 0.0..=1.0, 0.0, 2, "", tr(lang, "optics.uv_strength_tip"));
                    changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.uv_cutoff"), &mut state.recipe.runtime.camera.filter_uv[1], 360.0..=450.0, 410.0, 0, " nm", tr(lang, "optics.uv_cutoff_tip"));
                    changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.ir_strength"), &mut state.recipe.runtime.camera.filter_ir[0], 0.0..=1.0, 0.0, 2, "", tr(lang, "optics.ir_strength_tip"));
                    changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.ir_cutoff"), &mut state.recipe.runtime.camera.filter_ir[1], 620.0..=720.0, 675.0, 0, " nm", tr(lang, "optics.ir_cutoff_tip"));
                });
        },
    );

    // 4. Vintage & Swirly Bokeh
    section_card(
        ui,
        &theme,
        tr(lang, "optics.bokeh_card_title"),
        Some(tr(lang, "optics.bokeh_card_sub")),
        |ui| {
            let b_presets = bokeh_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &b_presets {
                    let selected = if preset.params.active {
                        state.recipe.vintage_bokeh.active
                            && state.recipe.vintage_bokeh.style == preset.params.style
                    } else {
                        !state.recipe.vintage_bokeh.active
                    };
                    let lbl = tr_catalog(lang, &format!("catalog.bokeh.{}.label", preset.id), &preset.label);
                    let desc = tr_catalog(lang, &format!("catalog.bokeh.{}.desc", preset.id), &preset.description);
                    if pill_button(ui, &theme, &lbl, selected)
                        .on_hover_text(&desc)
                        .clicked()
                    {
                        preset.apply_to_recipe(&mut state.recipe);
                        if !state.recipe.vintage_bokeh.active {
                            state.focus_pick_mode = false;
                        }
                        changed = true;
                    }
                }
            });

            ui.add_space(6.0);
            let bk = &mut state.recipe.vintage_bokeh;
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut bk.active, tr(lang, "optics.bokeh_active")).changed() {
                    if !bk.active {
                        state.focus_pick_mode = false;
                    }
                    changed = true;
                }
                if bk.active {
                    let pick_lbl = if state.focus_pick_mode {
                        tr(lang, "optics.focus_pick_active")
                    } else {
                        tr(lang, "optics.focus_pick_btn")
                    };
                    if pill_button(ui, &theme, pick_lbl, state.focus_pick_mode)
                        .on_hover_text(tr(lang, "optics.focus_pick_tip"))
                        .clicked()
                    {
                        state.focus_pick_mode = !state.focus_pick_mode;
                    }
                }
            });

            if bk.active {
                ui.checkbox(&mut state.show_focus_overlay, tr(lang, "optics.focus_overlay_cb"));
                ui.add_space(4.0);

                changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_strength"), &mut bk.blur_strength, 0.0..=0.04, 0.016, 3, "", tr(lang, "optics.bokeh_strength_tip"));
                changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_swirl"), &mut bk.swirl_amount, 0.0..=1.0, 0.78, 2, "", tr(lang, "optics.bokeh_swirl_tip"));
                changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_ring"), &mut bk.ring_strength, -0.5..=1.0, 0.15, 2, "", tr(lang, "optics.bokeh_ring_tip"));
                changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_highlight"), &mut bk.highlight_boost, 0.0..=2.0, 0.65, 2, "", tr(lang, "optics.bokeh_highlight_tip"));
                changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_focus_radius"), &mut bk.focus_radius, 0.0..=0.85, 0.24, 2, "", tr(lang, "optics.bokeh_focus_radius_tip"));
                changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_falloff"), &mut bk.falloff, 0.05..=0.90, 0.32, 2, "", tr(lang, "optics.bokeh_falloff_tip"));

                if bk.depth_source == DepthSource::ExternalMap {
                    changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_focus_depth"), &mut bk.focus_depth, 0.0..=1.0, 0.35, 2, "", tr(lang, "optics.bokeh_focus_depth_tip"));
                    changed |= ui.checkbox(&mut bk.invert_depth, tr(lang, "optics.bokeh_invert_depth")).changed();
                } else {
                    changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_focus_x"), &mut bk.focus_x, 0.0..=1.0, 0.5, 2, "", tr(lang, "optics.bokeh_focus_x_tip"));
                    changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_focus_y"), &mut bk.focus_y, 0.0..=1.0, 0.5, 2, "", tr(lang, "optics.bokeh_focus_y_tip"));
                }

                egui::CollapsingHeader::new(tr(lang, "optics.bokeh_advanced"))
                    .id_salt("optics_bokeh_adv")
                    .default_open(false)
                    .show(ui, |ui| {
                        changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_zone_aspect"), &mut bk.zone_aspect, 0.3..=3.0, 1.0, 2, "", tr(lang, "optics.bokeh_zone_aspect_tip"));
                        changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_zone_angle"), &mut bk.zone_angle_deg, -90.0..=90.0, 0.0, 0, "°", tr(lang, "optics.bokeh_zone_angle_tip"));
                        changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_anamorphic"), &mut bk.anamorphic_squeeze, 1.0..=2.2, 1.0, 2, "×", tr(lang, "optics.bokeh_anamorphic_tip"));
                        changed |= studio_slider_f32(ui, &theme, tr(lang, "optics.bokeh_vignette"), &mut bk.optical_vignette, 0.0..=0.6, 0.12, 2, "", tr(lang, "optics.bokeh_vignette_tip"));

                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if pill_button(ui, &theme, tr(lang, "optics.depth_load_btn"), false).clicked() {
                                action = PanelAction::LoadDepthMapDialog;
                            }
                            if state.depth_map_name.is_some()
                                && pill_button(ui, &theme, tr(lang, "optics.depth_clear_btn"), false).clicked()
                            {
                                action = PanelAction::ClearDepthMap;
                            }
                        });
                        if let Some(ref name) = state.depth_map_name {
                            ui.label(
                                RichText::new(tr_fmt(lang, "optics.depth_active_label", &[("name", name)]))
                                    .small()
                                    .color(theme.c_accent()),
                            );
                        } else {
                            ui.label(
                                RichText::new(tr(lang, "optics.depth_hint"))
                                    .small()
                                    .color(theme.c_muted()),
                            );
                        }
                    });
            }
        },
    );

    // 5. Realistic Chromatic Aberration
    section_card(
        ui,
        &theme,
        tr(lang, "optics.ca_card_title"),
        Some(tr(lang, "optics.ca_card_sub")),
        |ui| {
            let c_presets = ca_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &c_presets {
                    let active = state.recipe.chromatic_aberration.preset_id == preset.id
                        && state.recipe.chromatic_aberration.active == preset.params.active;
                    let lbl = tr_catalog(lang, &format!("catalog.ca.{}.label", preset.id), &preset.label);
                    let desc = tr_catalog(lang, &format!("catalog.ca.{}.desc", preset.id), &preset.description);
                    if pill_button(ui, &theme, &lbl, active)
                        .on_hover_text(&desc)
                        .clicked()
                    {
                        preset.apply_to_recipe(&mut state.recipe);
                        changed = true;
                    }
                }
            });

            ui.add_space(6.0);
            let ca = &mut state.recipe.chromatic_aberration;
            if ui.checkbox(&mut ca.active, tr(lang, "optics.ca_active")).changed() {
                if ca.active && ca.preset_id == "neutral" {
                    ca.preset_id = "custom".to_string();
                }
                changed = true;
            }
            if ca.active {
                if studio_slider_f32(ui, &theme, tr(lang, "optics.ca_lateral"), &mut ca.lateral_strength, 0.0..=1.0, 0.35, 2, "", tr(lang, "optics.ca_lateral_tip")) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "optics.ca_red_cyan"), &mut ca.red_cyan, -1.0..=1.0, 0.85, 2, "", tr(lang, "optics.ca_red_cyan_tip")) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "optics.ca_blue_yellow"), &mut ca.blue_yellow, -1.0..=1.0, -0.95, 2, "", tr(lang, "optics.ca_blue_yellow_tip")) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "optics.ca_radial_power"), &mut ca.radial_power, 1.0..=3.0, 2.0, 2, "", tr(lang, "optics.ca_radial_power_tip")) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "optics.ca_axial"), &mut ca.axial_strength, 0.0..=1.0, 0.25, 2, "", tr(lang, "optics.ca_axial_tip")) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "optics.ca_threshold"), &mut ca.axial_threshold, 0.15..=0.95, 0.45, 2, "", tr(lang, "optics.ca_threshold_tip")) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "optics.ca_balance"), &mut ca.axial_purple_green, -1.0..=1.0, -0.25, 2, "", tr(lang, "optics.ca_balance_tip")) {
                    ca.preset_id = "custom".to_string();
                    changed = true;
                }

                egui::CollapsingHeader::new(tr(lang, "optics.ca_center_header"))
                    .id_salt("optics_ca_center")
                    .default_open(false)
                    .show(ui, |ui| {
                        if studio_slider_f32(ui, &theme, tr(lang, "optics.ca_center_x"), &mut ca.center_x, 0.3..=0.7, 0.5, 2, "", "") {
                            ca.preset_id = "custom".to_string();
                            changed = true;
                        }
                        if studio_slider_f32(ui, &theme, tr(lang, "optics.ca_center_y"), &mut ca.center_y, 0.3..=0.7, 0.5, 2, "", "") {
                            ca.preset_id = "custom".to_string();
                            changed = true;
                        }
                    });
            }
        },
    );

    if changed {
        state.mark_dirty();
    }
    action
}
