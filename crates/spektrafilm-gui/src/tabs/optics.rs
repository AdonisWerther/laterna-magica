use egui::{Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use spektrafilm_studio::{
    DepthSource, WorkflowMode, bokeh_presets, ca_presets, tr, tr_catalog, tr_fmt,
};

use crate::components::{
    pill_button, studio_slider_f32_accent, toggle_switch,
};
use crate::panels::PanelAction;
use crate::state::StudioAppState;
use crate::theme::ModuleAccent;

/// Optics accordion (Cyan #38B6FF): interactive mini focus-zone preview, Helios-Look toggle,
/// Vintage Bokeh, Chromatic Aberration, UV/IR, Pre-Conditioning & Depth Map.
/// (Halation & Camera Diffusion moved to the Coral Grain & Halation accordion.)
pub fn show(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let theme = state.theme.clone();
    let lang = state.lang();
    let accent = ModuleAccent::Optics.color();
    let mut changed = false;
    let mut action = PanelAction::None;

    if state.recipe.mode == WorkflowMode::LutPlusAnalogOptics {
        changed |= studio_slider_f32_accent(
            ui,
            &theme,
            accent,
            tr(lang, "optics.exp_label"),
            &mut state.recipe.runtime.camera.exposure_compensation_ev,
            -3.0..=3.0,
            0.0,
            2,
            " EV",
            tr(lang, "optics.exp_tip"),
        );
    }

    // 1. Helios-Look quick toggle + Interactive mini focus-zone preview pad
    let mut helios_on = state.recipe.vintage_bokeh.active
        && state.recipe.vintage_bokeh.style == spektrafilm_studio::BokehStyle::HeliosSwirl;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr(lang, "optics.helios_look")).strong().color(theme.c_text()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle_switch(ui, &mut helios_on, accent, true).clicked() {
                if helios_on {
                    if let Some(p) = bokeh_presets().into_iter().find(|p| p.id == "helios_44_2") {
                        p.apply_to_recipe(&mut state.recipe);
                    } else {
                        state.recipe.vintage_bokeh.active = true;
                        state.recipe.vintage_bokeh.style = spektrafilm_studio::BokehStyle::HeliosSwirl;
                    }
                } else {
                    state.recipe.vintage_bokeh.active = false;
                    state.focus_pick_mode = false;
                }
                changed = true;
            }
        });
    });

    ui.add_space(4.0);
    let pad_w = (ui.available_width() - 4.0).max(120.0);
    let pad_h = 74.0_f32;
    let (pad_rect, pad_resp) = ui.allocate_exact_size(Vec2::new(pad_w, pad_h), Sense::click_and_drag());
    if pad_resp.clicked() || pad_resp.dragged() {
        if let Some(pos) = pad_resp.interact_pointer_pos() {
            state.recipe.vintage_bokeh.focus_x = ((pos.x - pad_rect.left()) / pad_w).clamp(0.0, 1.0);
            state.recipe.vintage_bokeh.focus_y = ((pos.y - pad_rect.top()) / pad_h).clamp(0.0, 1.0);
            state.recipe.vintage_bokeh.active = true;
            changed = true;
        }
    }
    if ui.is_rect_visible(pad_rect) {
        let p = ui.painter();
        let cr = CornerRadius::same(7);
        p.rect_filled(pad_rect, cr, Color32::from_rgba_unmultiplied(12, 16, 22, 210));
        // Subtle lens barrel concentric rings
        let c = pad_rect.center();
        for r in [16.0_f32, 32.0, 50.0] {
            p.circle_stroke(c, r, Stroke::new(0.6_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 28)));
        }
        let bk = &state.recipe.vintage_bokeh;
        let fx = Pos2::new(pad_rect.left() + bk.focus_x.clamp(0.0, 1.0) * pad_w, pad_rect.top() + bk.focus_y.clamp(0.0, 1.0) * pad_h);
        let r_x = (bk.focus_radius.clamp(0.04, 0.85) * pad_w * 0.5).max(8.0);
        let r_y = (bk.focus_radius.clamp(0.04, 0.85) * pad_h * 0.65).max(8.0);
        let segs = 32;
        let ring_col = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), if bk.active { 175 } else { 70 });
        for i in (0..segs).step_by(2) {
            let t0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
            let t1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
            p.line_segment(
                [Pos2::new(fx.x + t0.cos() * r_x, fx.y + t0.sin() * r_y), Pos2::new(fx.x + t1.cos() * r_x, fx.y + t1.sin() * r_y)],
                Stroke::new(1.2_f32, ring_col),
            );
        }
        p.circle_filled(fx, 3.8, if bk.active { accent } else { theme.c_muted() });
        p.rect_stroke(pad_rect, cr, Stroke::new(1.0_f32, ModuleAccent::Optics.border(bk.active)), egui::StrokeKind::Inside);
    }
    ui.add_space(4.0);

    // 2. Bokeh Presets & Core Sliders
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

    ui.add_space(5.0);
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
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.bokeh_strength"), &mut bk.blur_strength, 0.0..=0.04, 0.016, 3, "", tr(lang, "optics.bokeh_strength_tip"));
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.bokeh_swirl"), &mut bk.swirl_amount, 0.0..=1.0, 0.78, 2, "", tr(lang, "optics.bokeh_swirl_tip"));
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.bokeh_ring"), &mut bk.ring_strength, -0.5..=1.0, 0.15, 2, "", tr(lang, "optics.bokeh_ring_tip"));
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.bokeh_highlight"), &mut bk.highlight_boost, 0.0..=2.0, 0.65, 2, "", tr(lang, "optics.bokeh_highlight_tip"));
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.bokeh_focus_radius"), &mut bk.focus_radius, 0.0..=0.85, 0.24, 2, "", tr(lang, "optics.bokeh_focus_radius_tip"));
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.bokeh_falloff"), &mut bk.falloff, 0.05..=0.90, 0.32, 2, "", tr(lang, "optics.bokeh_falloff_tip"));

        if bk.depth_source == DepthSource::ExternalMap {
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.bokeh_focus_depth"), &mut bk.focus_depth, 0.0..=1.0, 0.35, 2, "", tr(lang, "optics.bokeh_focus_depth_tip"));
            changed |= ui.checkbox(&mut bk.invert_depth, tr(lang, "optics.bokeh_invert_depth")).changed();
        }

        egui::CollapsingHeader::new(tr(lang, "optics.bokeh_advanced"))
            .id_salt("optics_bokeh_adv")
            .default_open(false)
            .show(ui, |ui| {
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.bokeh_zone_aspect"), &mut bk.zone_aspect, 0.3..=3.0, 1.0, 2, "", tr(lang, "optics.bokeh_zone_aspect_tip"));
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.bokeh_zone_angle"), &mut bk.zone_angle_deg, -90.0..=90.0, 0.0, 0, "°", tr(lang, "optics.bokeh_zone_angle_tip"));
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.bokeh_anamorphic"), &mut bk.anamorphic_squeeze, 1.0..=2.2, 1.0, 2, "×", tr(lang, "optics.bokeh_anamorphic_tip"));
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.bokeh_vignette"), &mut bk.optical_vignette, 0.0..=0.6, 0.12, 2, "", tr(lang, "optics.bokeh_vignette_tip"));

                ui.add_space(4.0);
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
                    ui.label(RichText::new(tr_fmt(lang, "optics.depth_active_label", &[("name", name)])).small().color(accent));
                } else {
                    ui.label(RichText::new(tr(lang, "optics.depth_hint")).small().color(theme.c_muted()));
                }
            });
    }

    ui.add_space(6.0);

    // 3. Lens Softness, Pre-Conditioning & UV/IR
    egui::CollapsingHeader::new(tr(lang, "optics.lens_card_title"))
        .id_salt("optics_lens_collapse")
        .default_open(false)
        .show(ui, |ui| {
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.lens_blur"), &mut state.recipe.runtime.camera.lens_blur_um, 0.0..=25.0, 0.0, 1, " µm", tr(lang, "optics.lens_blur_tip"));
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.pre_blur"), &mut state.recipe.preconditioning.softening_sigma, 0.0..=2.5, 0.0, 2, " px", tr(lang, "optics.pre_blur_tip"));
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.headroom"), &mut state.recipe.preconditioning.highlight_headroom, 0.0..=1.0, 0.0, 2, "", tr(lang, "optics.headroom_tip"));
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.uv_strength"), &mut state.recipe.runtime.camera.filter_uv[0], 0.0..=1.0, 0.0, 2, "", tr(lang, "optics.uv_strength_tip"));
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.uv_cutoff"), &mut state.recipe.runtime.camera.filter_uv[1], 360.0..=450.0, 410.0, 0, " nm", tr(lang, "optics.uv_cutoff_tip"));
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.ir_strength"), &mut state.recipe.runtime.camera.filter_ir[0], 0.0..=1.0, 0.0, 2, "", tr(lang, "optics.ir_strength_tip"));
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.ir_cutoff"), &mut state.recipe.runtime.camera.filter_ir[1], 620.0..=720.0, 675.0, 0, " nm", tr(lang, "optics.ir_cutoff_tip"));
        });

    // 4. Chromatic Aberration
    egui::CollapsingHeader::new(tr(lang, "optics.ca_card_title"))
        .id_salt("optics_ca_collapse")
        .default_open(state.recipe.chromatic_aberration.active)
        .show(ui, |ui| {
            let c_presets = ca_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for preset in &c_presets {
                    let active = state.recipe.chromatic_aberration.preset_id == preset.id
                        && state.recipe.chromatic_aberration.active == preset.params.active;
                    let lbl = tr_catalog(lang, &format!("catalog.ca.{}.label", preset.id), &preset.label);
                    let desc = tr_catalog(lang, &format!("catalog.ca.{}.desc", preset.id), &preset.description);
                    if pill_button(ui, &theme, &lbl, active).on_hover_text(&desc).clicked() {
                        preset.apply_to_recipe(&mut state.recipe);
                        changed = true;
                    }
                }
            });
            let ca = &mut state.recipe.chromatic_aberration;
            if ui.checkbox(&mut ca.active, tr(lang, "optics.ca_active")).changed() {
                if ca.active && ca.preset_id == "neutral" {
                    ca.preset_id = "custom".to_string();
                }
                changed = true;
            }
            if ca.active {
                if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.ca_lateral"), &mut ca.lateral_strength, 0.0..=1.0, 0.35, 2, "", tr(lang, "optics.ca_lateral_tip")) { ca.preset_id = "custom".to_string(); changed = true; }
                if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.ca_red_cyan"), &mut ca.red_cyan, -1.0..=1.0, 0.85, 2, "", tr(lang, "optics.ca_red_cyan_tip")) { ca.preset_id = "custom".to_string(); changed = true; }
                if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.ca_blue_yellow"), &mut ca.blue_yellow, -1.0..=1.0, -0.95, 2, "", tr(lang, "optics.ca_blue_yellow_tip")) { ca.preset_id = "custom".to_string(); changed = true; }
                if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.ca_radial_power"), &mut ca.radial_power, 1.0..=3.0, 2.0, 2, "", tr(lang, "optics.ca_radial_power_tip")) { ca.preset_id = "custom".to_string(); changed = true; }
                if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.ca_axial"), &mut ca.axial_strength, 0.0..=1.0, 0.25, 2, "", tr(lang, "optics.ca_axial_tip")) { ca.preset_id = "custom".to_string(); changed = true; }
                if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.ca_threshold"), &mut ca.axial_threshold, 0.15..=0.95, 0.45, 2, "", tr(lang, "optics.ca_threshold_tip")) { ca.preset_id = "custom".to_string(); changed = true; }
                if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "optics.ca_balance"), &mut ca.axial_purple_green, -1.0..=1.0, -0.25, 2, "", tr(lang, "optics.ca_balance_tip")) { ca.preset_id = "custom".to_string(); changed = true; }
            }
        });

    if changed {
        state.mark_dirty();
    }
    action
}
