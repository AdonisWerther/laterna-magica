use egui::{ComboBox, RichText, Ui};
use spektrafilm_studio::{halation_presets, tr, tr_catalog};

use crate::components::{
    pill_button, studio_slider_f32_accent, studio_slider_f64_accent, toggle_switch,
};
use crate::state::StudioAppState;
use crate::theme::ModuleAccent;

const DIFFUSION_FAMILIES: &[(&str, &str)] = &[
    ("black_pro_mist", "optics.diff_black_pro_mist"),
    ("pro_mist", "optics.diff_pro_mist"),
    ("glimmerglass", "optics.diff_glimmerglass"),
    ("cinebloom", "optics.diff_cinebloom"),
];

/// Coral Grain, Halation & Diffusion accordion (`#E45C5C`).
pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    let accent = ModuleAccent::GrainHalation.color();
    let mut changed = false;

    // 1. Halation (`Lichthof` toggle + presets + physical sliders)
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr(lang, "grain.halation_toggle")).strong().color(theme.c_text()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle_switch(
                ui,
                &mut state.recipe.runtime.film_render.halation.active,
                accent,
                true,
            )
            .clicked()
            {
                changed = true;
            }
        });
    });

    if state.recipe.runtime.film_render.halation.active {
        ui.add_space(4.0);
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

        let hal = &mut state.recipe.runtime.film_render.halation;
        changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "optics.hal_amount"), &mut hal.halation_amount, 0.0..=4.0, 1.5, 2, "×", tr(lang, "optics.hal_amount_tip"));
        changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "optics.hal_radius"), &mut hal.halation_spatial_scale, 0.2..=6.0, 2.2, 2, "×", tr(lang, "optics.hal_radius_tip"));
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.hal_boost"), &mut hal.boost_ev, 0.0..=4.0, 1.2, 2, " EV", tr(lang, "optics.hal_boost_tip"));
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.hal_protect"), &mut hal.protect_ev, 0.5..=5.0, 2.2, 2, " EV", tr(lang, "optics.hal_protect_tip"));
        changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "optics.hal_scatter"), &mut hal.scatter_amount, 0.0..=2.5, 1.0, 2, "×", tr(lang, "optics.hal_scatter_tip"));
        changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "optics.hal_scatter_radius"), &mut hal.scatter_spatial_scale, 0.2..=3.0, 1.0, 2, "×", tr(lang, "optics.hal_scatter_radius_tip"));

        egui::CollapsingHeader::new(tr(lang, "optics.hal_advanced"))
            .id_salt("grain_hal_adv")
            .default_open(false)
            .show(ui, |ui| {
                changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "optics.hal_red"), &mut hal.halation_strength[0], 0.0..=0.35, 0.085, 3, "", tr(lang, "optics.hal_red_tip"));
                changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "optics.hal_green"), &mut hal.halation_strength[1], 0.0..=0.18, 0.024, 3, "", tr(lang, "optics.hal_green_tip"));
                changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "optics.hal_blue"), &mut hal.halation_strength[2], 0.0..=0.10, 0.0, 3, "", tr(lang, "optics.hal_blue_tip"));
                changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "optics.hal_bounce"), &mut hal.halation_bounce_decay, 0.1..=0.95, 0.5, 2, "", tr(lang, "optics.hal_bounce_tip"));
                changed |= ui.checkbox(&mut hal.halation_renormalize, tr(lang, "optics.hal_renorm")).changed();
            });
    }

    // 2. Camera Diffusion Filter (moved from Optics)
    egui::CollapsingHeader::new(tr(lang, "optics.diff_card_title"))
        .id_salt("grain_diff_collapse")
        .default_open(state.recipe.runtime.camera.diffusion_filter.active)
        .show(ui, |ui| {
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
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.diff_strength"), &mut df.strength, 0.05..=2.0, 0.5, 2, "", tr(lang, "optics.diff_strength_tip"));
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.diff_warmth"), &mut df.halo_warmth, -1.0..=1.5, 0.0, 2, "", tr(lang, "optics.diff_warmth_tip"));
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.diff_scale"), &mut df.spatial_scale, 0.3..=2.5, 1.0, 2, "×", tr(lang, "optics.diff_scale_tip"));
            }
        });

    ui.add_space(6.0);

    // 3. Film Grain (`Korn` toggle + emulsion controls)
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr(lang, "grain.grain_toggle")).strong().color(theme.c_text()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle_switch(
                ui,
                &mut state.recipe.runtime.film_render.grain.active,
                accent,
                true,
            )
            .clicked()
            {
                changed = true;
            }
        });
    });

    if state.recipe.runtime.film_render.grain.active {
        let gr = &mut state.recipe.runtime.film_render.grain;
        changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "grain.agx_area"), &mut gr.agx_particle_area_um2, 0.04..=1.5, 0.2, 2, " µm²", tr(lang, "grain.agx_area_tip"));

        let mut chroma_pct = state.recipe.grain_style.color_saturation * 100.0;
        if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "grain.chroma"), &mut chroma_pct, 0.0..=150.0, 100.0, 0, " %", tr(lang, "grain.chroma_tip")) {
            state.recipe.grain_style.color_saturation = chroma_pct / 100.0;
            changed = true;
        }
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "grain.blur"), &mut gr.blur, 0.0..=2.0, 0.75, 2, " px", tr(lang, "grain.blur_tip"));
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "grain.dye_clouds"), &mut gr.blur_dye_clouds_um, 0.0..=4.0, 1.6, 2, " µm", tr(lang, "grain.dye_clouds_tip"));
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "grain.mult_usm"), &mut gr.mult_usm[1], 0.0..=2.5, 1.1, 2, "×", tr(lang, "grain.mult_usm_tip"));
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "grain.mult_usm_radius"), &mut gr.mult_usm[0], 0.2..=2.0, 0.7, 2, " px", tr(lang, "grain.mult_usm_radius_tip"));

        egui::CollapsingHeader::new(tr(lang, "grain.card_dist_title"))
            .id_salt("grain_dist_collapse")
            .default_open(false)
            .show(ui, |ui| {
                changed |= ui.checkbox(&mut gr.sublayers_active, tr(lang, "grain.sublayers")).changed();
                if gr.sublayers_active {
                    let mut sub = gr.n_sub_layers as f32;
                    if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "grain.sublayer_count"), &mut sub, 1.0..=3.0, 1.0, 0, "", tr(lang, "grain.sublayer_count_tip")) {
                        gr.n_sub_layers = sub.round().clamp(1.0, 3.0) as u32;
                        changed = true;
                    }
                }
                let mut avg_u = ((gr.uniformity[0] + gr.uniformity[1] + gr.uniformity[2]) / 3.0) as f32;
                if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "grain.uniformity"), &mut avg_u, 0.50..=1.0, 0.976, 3, "", tr(lang, "grain.uniformity_tip")) {
                    gr.uniformity = [avg_u as f64; 3];
                    changed = true;
                }
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "grain.micro_strength"), &mut gr.micro_structure[0], 0.0..=1.0, 0.2, 2, "", tr(lang, "grain.micro_strength_tip"));
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "grain.micro_size"), &mut gr.micro_structure[1], 5.0..=100.0, 30.0, 0, " µm", tr(lang, "grain.micro_size_tip"));
                changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "grain.scale_red"), &mut gr.agx_particle_scale[0], 0.2..=5.0, 1.6, 2, "×", "");
                changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "grain.scale_green"), &mut gr.agx_particle_scale[1], 0.2..=5.0, 1.6, 2, "×", "");
                changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "grain.scale_blue"), &mut gr.agx_particle_scale[2], 0.2..=6.0, 3.2, 2, "×", "");
            });
    }

    if changed {
        state.mark_dirty();
    }
}
