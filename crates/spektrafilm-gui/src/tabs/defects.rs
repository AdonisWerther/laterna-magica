use egui::{RichText, Ui};
use spektrafilm_studio::{
    DefectPolarity, LightLeakEdge, LightLeakMotionMode, fresh_random_seed, light_leak_presets,
    scratch_presets, tr, tr_catalog,
};

use crate::components::{pill_button, section_card, studio_slider_f32};
use crate::state::StudioAppState;

const LEAK_EDGES: &[(LightLeakEdge, &str)] = &[
    (LightLeakEdge::Right, "defects.edge_right"),
    (LightLeakEdge::Left, "defects.edge_left"),
    (LightLeakEdge::Top, "defects.edge_top"),
    (LightLeakEdge::Bottom, "defects.edge_bottom"),
    (LightLeakEdge::CornerTopLeft, "defects.edge_tl"),
    (LightLeakEdge::CornerBottomRight, "defects.edge_br"),
    (LightLeakEdge::VerticalHingeBand, "defects.edge_hinge"),
    (LightLeakEdge::SprocketEdge, "defects.edge_sprocket"),
];

const LEAK_MOTION_MODES: &[(LightLeakMotionMode, &str)] = &[
    (LightLeakMotionMode::Static, "defects.leak_motion_static"),
    (LightLeakMotionMode::DoorSealDrift, "defects.leak_motion_drift"),
    (LightLeakMotionMode::ReelPulse, "defects.leak_motion_pulse"),
    (LightLeakMotionMode::FilmBurnFlash, "defects.leak_motion_burn"),
    (LightLeakMotionMode::LightPiping, "defects.leak_motion_piping"),
];

const POLARITIES: &[(DefectPolarity, &str)] = &[
    (DefectPolarity::Auto, "defects.pol_auto"),
    (DefectPolarity::Bright, "defects.pol_bright"),
    (DefectPolarity::Dark, "defects.pol_dark"),
    (DefectPolarity::Mixed, "defects.pol_mixed"),
];

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    let mut changed = false;

    // 1. Pre-Film Spectral Camera Light Leaks
    section_card(
        ui,
        &theme,
        tr(lang, "defects.card_leaks_title"),
        Some(tr(lang, "defects.card_leaks_sub")),
        |ui| {
            let presets = light_leak_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &presets {
                    let active = state.recipe.analog_defects.light_leaks.preset_id == preset.id
                        && state.recipe.analog_defects.light_leaks.active == preset.params.active;
                    let lbl = tr_catalog(lang, &format!("catalog.leak.{}.label", preset.id), &preset.label);
                    let desc = tr_catalog(lang, &format!("catalog.leak.{}.desc", preset.id), &preset.description);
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
            let ll = &mut state.recipe.analog_defects.light_leaks;
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut ll.active, tr(lang, "defects.leaks_active")).changed() {
                    if ll.active && ll.preset_id == "off" {
                        ll.preset_id = "custom".to_string();
                    }
                    changed = true;
                }
                if ll.active {
                    if pill_button(ui, &theme, tr(lang, "defects.reroll"), false)
                        .on_hover_text(tr(lang, "defects.leaks_reroll_tip"))
                        .clicked()
                    {
                        ll.seed = fresh_random_seed();
                        changed = true;
                    }
                    if ui
                        .checkbox(&mut ll.auto_randomize_seed, tr(lang, "defects.auto_seed"))
                        .on_hover_text(tr(lang, "defects.leaks_auto_seed_tip"))
                        .changed()
                    {
                        changed = true;
                    }
                }
            });

            if ll.active {
                ui.add_space(4.0);
                ui.label(RichText::new(tr(lang, "defects.edge_label")).small().color(theme.c_muted()));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    for &(edge, key) in LEAK_EDGES {
                        if pill_button(ui, &theme, tr(lang, key), ll.edge == edge).clicked() {
                            ll.edge = edge;
                            ll.preset_id = "custom".to_string();
                            changed = true;
                        }
                    }
                });
                ui.add_space(4.0);

                if studio_slider_f32(ui, &theme, tr(lang, "defects.leaks_intensity"), &mut ll.intensity, 0.0..=2.0, 0.55, 2, "", tr(lang, "defects.leaks_intensity_tip")) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "defects.leaks_pos"), &mut ll.position, 0.0..=1.0, 0.5, 2, "", tr(lang, "defects.leaks_pos_tip")) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "defects.leaks_width"), &mut ll.width, 0.05..=0.85, 0.28, 2, "", tr(lang, "defects.leaks_width_tip")) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "defects.leaks_warmth"), &mut ll.warmth, -1.0..=1.0, -0.15, 2, "", tr(lang, "defects.leaks_warmth_tip")) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "defects.leaks_flare"), &mut ll.flare_spread, 0.0..=1.0, 0.25, 2, "", tr(lang, "defects.leaks_flare_tip")) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "defects.leaks_roughness"), &mut ll.organic_roughness, 0.0..=1.0, 0.55, 2, "", tr(lang, "defects.leaks_roughness_tip")) {
                    ll.preset_id = "custom".to_string();
                    changed = true;
                }

                ui.add_space(5.0);
                ui.label(
                    RichText::new(tr(lang, "defects.leaks_motion_label"))
                        .small()
                        .color(theme.c_muted()),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    for &(mode, key) in LEAK_MOTION_MODES {
                        if pill_button(ui, &theme, tr(lang, key), ll.motion_mode == mode).clicked() {
                            ll.motion_mode = mode;
                            ll.preset_id = "custom".to_string();
                            changed = true;
                        }
                    }
                });
                if ll.motion_mode != LightLeakMotionMode::Static {
                    ui.add_space(4.0);
                    if studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "defects.leaks_motion_speed"),
                        &mut ll.motion_speed,
                        0.1..=4.0,
                        1.0,
                        2,
                        "×",
                        tr(lang, "defects.leaks_motion_speed_tip"),
                    ) {
                        ll.preset_id = "custom".to_string();
                        changed = true;
                    }
                    if studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "defects.leaks_motion_amount"),
                        &mut ll.motion_amount,
                        0.0..=1.0,
                        0.75,
                        2,
                        "",
                        tr(lang, "defects.leaks_motion_amount_tip"),
                    ) {
                        ll.preset_id = "custom".to_string();
                        changed = true;
                    }
                    if studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "defects.leaks_motion_phase"),
                        &mut ll.motion_phase_sec,
                        0.0..=10.0,
                        0.0,
                        2,
                        " s",
                        tr(lang, "defects.leaks_motion_phase_tip"),
                    ) {
                        ll.preset_id = "custom".to_string();
                        changed = true;
                    }
                }
            }
        },
    );

    // 2. Post-Film Procedural Emulsion Scratches, Dust & Hair Fibers
    section_card(
        ui,
        &theme,
        tr(lang, "defects.card_scratch_title"),
        Some(tr(lang, "defects.card_scratch_sub")),
        |ui| {
            let presets = scratch_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &presets {
                    let active = state.recipe.analog_defects.scratches.preset_id == preset.id
                        && state.recipe.analog_defects.scratches.active == preset.params.active;
                    let lbl = tr_catalog(lang, &format!("catalog.scratch.{}.label", preset.id), &preset.label);
                    let desc = tr_catalog(lang, &format!("catalog.scratch.{}.desc", preset.id), &preset.description);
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
            let sc = &mut state.recipe.analog_defects.scratches;
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut sc.active, tr(lang, "defects.scratch_active")).changed() {
                    if sc.active && sc.preset_id == "off" {
                        sc.preset_id = "custom".to_string();
                    }
                    changed = true;
                }
                if sc.active {
                    if pill_button(ui, &theme, tr(lang, "defects.reroll"), false)
                        .on_hover_text(tr(lang, "defects.scratch_reroll_tip"))
                        .clicked()
                    {
                        sc.seed = fresh_random_seed();
                        changed = true;
                    }
                    if ui
                        .checkbox(&mut sc.auto_randomize_seed, tr(lang, "defects.auto_seed"))
                        .on_hover_text(tr(lang, "defects.scratch_auto_seed_tip"))
                        .changed()
                    {
                        changed = true;
                    }
                }
            });

            if sc.active {
                ui.add_space(4.0);
                ui.label(RichText::new(tr(lang, "defects.polarity_label")).small().color(theme.c_muted()));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    for &(pol, key) in POLARITIES {
                        if pill_button(ui, &theme, tr(lang, key), sc.polarity == pol).clicked() {
                            sc.polarity = pol;
                            sc.preset_id = "custom".to_string();
                            changed = true;
                        }
                    }
                });
                ui.add_space(4.0);

                if studio_slider_f32(ui, &theme, tr(lang, "defects.scratch_density"), &mut sc.scratch_density, 0.0..=1.0, 0.30, 2, "", tr(lang, "defects.scratch_density_tip")) {
                    sc.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "defects.scratch_intensity"), &mut sc.scratch_intensity, 0.0..=1.0, 0.55, 2, "", tr(lang, "defects.scratch_intensity_tip")) {
                    sc.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "defects.scratch_width"), &mut sc.scratch_width, 0.25..=2.5, 1.0, 2, "×", tr(lang, "defects.scratch_width_tip")) {
                    sc.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "defects.scratch_color"), &mut sc.emulsion_color_scratches, 0.0..=1.0, 0.45, 2, "", tr(lang, "defects.scratch_color_tip")) {
                    sc.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "defects.dust_density"), &mut sc.dust_density, 0.0..=1.0, 0.35, 2, "", tr(lang, "defects.dust_density_tip")) {
                    sc.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32(ui, &theme, tr(lang, "defects.hair_fibers"), &mut sc.hair_fibers, 0.0..=1.0, 0.20, 2, "", tr(lang, "defects.hair_fibers_tip")) {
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
