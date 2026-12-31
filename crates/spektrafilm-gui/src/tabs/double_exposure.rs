use egui::{Align2, Color32, ComboBox, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use spektrafilm_studio::{
    DoubleExposureFitMode, DoubleExposureMode, OpticalColorFilter, SplitzerMode,
    apply_double_exposure_preset, double_exposure_presets, tr,
};

use crate::components::{
    pill_button, pill_button_enabled, segmented_tabs, studio_slider_f32_accent,
};
use crate::panels::PanelAction;
use crate::state::StudioAppState;
use crate::theme::ModuleAccent;

const GEL_SWATCHES: &[(OpticalColorFilter, [u8; 3])] = &[
    (OpticalColorFilter::None, [120, 124, 134]),
    (OpticalColorFilter::Red25, [226, 72, 68]),
    (OpticalColorFilter::Orange21, [240, 146, 56]),
    (OpticalColorFilter::Yellow8, [238, 208, 68]),
    (OpticalColorFilter::Green11, [74, 194, 118]),
    (OpticalColorFilter::Cyan, [72, 196, 224]),
    (OpticalColorFilter::Blue80A, [74, 126, 240]),
    (OpticalColorFilter::Magenta, [212, 82, 196]),
];

fn filter_label(lang: spektrafilm_studio::ResolvedLanguage, f: OpticalColorFilter) -> &'static str {
    let key = match f {
        OpticalColorFilter::None => "double.filter_none",
        OpticalColorFilter::Red25 => "double.filter_red_25",
        OpticalColorFilter::Orange21 => "double.filter_orange_21",
        OpticalColorFilter::Yellow8 => "double.filter_yellow_8",
        OpticalColorFilter::Green11 => "double.filter_green_11",
        OpticalColorFilter::Cyan => "double.filter_cyan",
        OpticalColorFilter::Blue80A => "double.filter_blue_80a",
        OpticalColorFilter::Magenta => "double.filter_magenta",
        OpticalColorFilter::Warm85B => "double.filter_warm_85b",
        OpticalColorFilter::Cool82C => "double.filter_cool_82c",
    };
    tr(lang, key)
}

fn draw_gel_swatch_row(
    ui: &mut Ui,
    lang: spektrafilm_studio::ResolvedLanguage,
    accent: Color32,
    current: &mut OpticalColorFilter,
) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 5.0);
        for &(filter, [r, g, b]) in GEL_SWATCHES {
            let active = *current == filter;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::click());
            let resp = resp.on_hover_text(filter_label(lang, filter));
            if resp.clicked() {
                *current = filter;
                changed = true;
            }
            if ui.is_rect_visible(rect) {
                let p = ui.painter();
                let c = rect.center();
                p.circle_filled(c, 8.5, Color32::from_rgb(r, g, b));
                if filter == OpticalColorFilter::None {
                    p.line_segment(
                        [Pos2::new(c.x - 5.0, c.y + 5.0), Pos2::new(c.x + 5.0, c.y - 5.0)],
                        Stroke::new(1.5_f32, Color32::from_rgb(28, 30, 36)),
                    );
                }
                if active {
                    p.circle_stroke(c, 10.6, Stroke::new(1.8_f32, accent));
                } else if resp.hovered() {
                    p.circle_stroke(c, 10.0, Stroke::new(1.1_f32, Color32::WHITE));
                }
            }
        }
    });
    changed
}

/// Violet Double Exposure accordion (`#A862F5`): side-by-side 1./2. cards, segmented modes,
/// circular spectral gel swatches, chemistry, darkroom & Splitzer.
pub fn show(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let mut action = PanelAction::None;
    let theme = state.theme.clone();
    let lang = state.lang();
    let accent = ModuleAccent::MatchDouble.color();
    let has_exp2 = state.second_exposure_path.is_some();
    let avail_w = ui.available_width().max(120.0);

    // 1. Side-by-side 1. & 2. Exposure cards
    let card_gap = 8.0_f32;
    let card_w = ((avail_w - card_gap) * 0.5).max(74.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(card_gap, 0.0);

        // Card 1: Current active exposure
        Frame::new()
            .fill(Color32::from_rgba_unmultiplied(16, 18, 24, 180))
            .stroke(Stroke::new(1.0_f32, ModuleAccent::MatchDouble.border(false)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                ui.set_width((card_w - 14.0).max(58.0));
                ui.label(RichText::new(tr(lang, "double.slot_1")).small().strong().color(accent));
                let box_h = 56.0_f32;
                let (r, _) = ui.allocate_exact_size(Vec2::new((card_w - 14.0).max(58.0), box_h), Sense::hover());
                if let Some(tex) = state.film_thumb_base_tex.as_ref() {
                    ui.painter().image(
                        tex.id(),
                        r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().rect_filled(r, CornerRadius::same(4), Color32::from_rgb(38, 42, 52));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, "1", FontId::proportional(14.0), theme.c_muted());
                }
                let fname = state
                    .current_image_path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "—".to_string());
                ui.add(egui::Label::new(RichText::new(fname).small().color(theme.c_muted())).truncate());
            });

        // Card 2: Second exposure slot with `Ändern` button
        Frame::new()
            .fill(Color32::from_rgba_unmultiplied(16, 18, 24, 180))
            .stroke(Stroke::new(1.0_f32, ModuleAccent::MatchDouble.border(has_exp2)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                ui.set_width((card_w - 14.0).max(58.0));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr(lang, "double.slot_2")).small().strong().color(accent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(tr(lang, "double.change_btn")).clicked() {
                            action = PanelAction::LoadSecondExposureDialog;
                        }
                    });
                });
                let box_h = 56.0_f32;
                let (r, resp) = ui.allocate_exact_size(Vec2::new((card_w - 14.0).max(58.0), box_h), Sense::click());
                if resp.clicked() {
                    action = PanelAction::LoadSecondExposureDialog;
                }
                if let Some(tex) = state.second_exposure_thumb_tex.as_ref() {
                    ui.painter().image(
                        tex.id(),
                        r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().rect_filled(r, CornerRadius::same(4), Color32::from_rgb(38, 42, 52));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, "+", FontId::proportional(16.0), accent);
                }
                let fname = state
                    .second_exposure_path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| tr(lang, "double.hint_no_exp2").to_string());
                ui.add(egui::Label::new(RichText::new(fname).small().color(theme.c_muted())).truncate());
            });
    });

    if has_exp2 {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if pill_button(ui, &theme, tr(lang, "double.swap_exposures"), state.recipe.double_exposure.swap_exposures).clicked() {
                state.recipe.double_exposure.swap_exposures = !state.recipe.double_exposure.swap_exposures;
                state.mark_dirty();
            }
            if pill_button(ui, &theme, tr(lang, "double.clear"), false).clicked() {
                action = PanelAction::ClearSecondExposure;
            }
        });
    }

    ui.add_space(6.0);

    // 2. Segmented Mode Control (`In-Kamera | Sandwich | Split-Print`)
    let modes = [
        (DoubleExposureMode::InCameraEmulsion, tr(lang, "double.mode_short_camera")),
        (DoubleExposureMode::NegativeSandwich, tr(lang, "double.mode_short_sandwich")),
        (DoubleExposureMode::PaperSplitPrint, tr(lang, "double.mode_short_split")),
    ];
    let seg_items: Vec<(&str, bool)> = modes
        .iter()
        .map(|(m, lbl)| (*lbl, state.recipe.double_exposure.mode == *m))
        .collect();
    if let Some(idx) = segmented_tabs(ui, &theme, accent, &seg_items, true) {
        state.recipe.double_exposure.mode = modes[idx].0;
        state.mark_dirty();
    }

    ui.add_space(5.0);
    let presets = double_exposure_presets();
    let cur_preset_id = state.recipe.double_exposure.preset_id.clone();
    let cur_preset_label = presets
        .iter()
        .find(|p| p.id == cur_preset_id)
        .map(|p| state.tr_catalog(&format!("catalog.double_preset.{}.label", p.id), &p.label))
        .unwrap_or(cur_preset_id);
    ComboBox::from_id_salt("double_exp_preset")
        .selected_text(cur_preset_label)
        .truncate()
        .width((ui.available_width() - 4.0).max(100.0))
        .show_ui(ui, |ui| {
            for p in &presets {
                let label = state.tr_catalog(&format!("catalog.double_preset.{}.label", p.id), &p.label);
                let desc = state.tr_catalog(&format!("catalog.double_preset.{}.desc", p.id), &p.description);
                if ui
                    .selectable_label(state.recipe.double_exposure.preset_id == p.id, label)
                    .on_hover_text(desc)
                    .clicked()
                {
                    apply_double_exposure_preset(&mut state.recipe.double_exposure, &p.id);
                    if has_exp2 {
                        state.recipe.double_exposure.active = true;
                    }
                    state.mark_dirty();
                }
            }
        });

    ui.add_space(6.0);

    // 3. Spectral Gel Swatches (1st & 2nd exposure)
    let mut changed = false;
    ui.label(RichText::new(tr(lang, "double.exp1_filter")).small().color(theme.c_muted()));
    changed |= draw_gel_swatch_row(ui, lang, accent, &mut state.recipe.double_exposure.exp1_filter);
    if state.recipe.double_exposure.exp1_filter != OpticalColorFilter::None {
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.filter_strength"), &mut state.recipe.double_exposure.exp1_filter_strength, 0.0..=1.0, 0.85, 2, "", "");
    }
    ui.label(RichText::new(tr(lang, "double.exp2_filter")).small().color(theme.c_muted()));
    changed |= draw_gel_swatch_row(ui, lang, accent, &mut state.recipe.double_exposure.exp2_filter);
    if state.recipe.double_exposure.exp2_filter != OpticalColorFilter::None {
        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.filter_strength"), &mut state.recipe.double_exposure.exp2_filter_strength, 0.0..=1.0, 0.85, 2, "", "");
    }
    changed |= ui.checkbox(&mut state.recipe.double_exposure.filter_factor_comp, tr(lang, "double.filter_comp")).changed();

    // 4. Radiometry
    egui::CollapsingHeader::new(tr(lang, "double.radiometry_title"))
        .id_salt("double_rad_collapse")
        .default_open(true)
        .show(ui, |ui| {
            let de = &mut state.recipe.double_exposure;
            changed |= ui.checkbox(&mut de.auto_balance_ev, tr(lang, "double.auto_balance")).changed();
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.exp1_ev"), &mut de.exp1_ev, -3.0..=2.0, -1.0, 2, " EV", "");
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.exp2_ev"), &mut de.exp2_ev, -3.0..=2.0, -1.0, 2, " EV", "");
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.sdr_expand"), &mut de.sdr_highlight_expand, 0.0..=1.0, 0.35, 2, "", "");
        });

    // 5. Chemistry
    egui::CollapsingHeader::new(tr(lang, "double.chem_title"))
        .id_salt("double_chem_collapse")
        .default_open(false)
        .show(ui, |ui| {
            let de = &mut state.recipe.double_exposure;
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.intermittency"), &mut de.intermittency_decay, 0.0..=0.65, 0.08, 2, "", "");
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.reciprocity_p"), &mut de.reciprocity_p, 0.75..=1.0, 1.0, 2, "", "");
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.clayden"), &mut de.clayden_desensitize, 0.0..=0.85, 0.0, 2, "", "");
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.preflash_fog"), &mut de.pre_flash_fog, 0.0..=0.08, 0.0, 3, "", "");
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.redscale_exp2"), &mut de.redscale_exp2, 0.0..=1.0, 0.0, 2, "", "");
        });

    // 6. Darkroom controls (Modes B & C)
    if matches!(
        state.recipe.double_exposure.mode,
        DoubleExposureMode::NegativeSandwich | DoubleExposureMode::PaperSplitPrint
    ) {
        egui::CollapsingHeader::new(tr(lang, "double.darkroom_title"))
            .id_salt("double_darkroom_collapse")
            .default_open(true)
            .show(ui, |ui| {
                let cur_film2 = state.recipe.double_exposure.second_film_profile.clone();
                let cur_film2_label = cur_film2
                    .as_deref()
                    .and_then(|id| state.film_catalog.iter().find(|f| f.id == id).map(|f| f.display_name.clone()))
                    .unwrap_or_else(|| tr(lang, "double.second_film_same").to_string());
                ComboBox::from_id_salt("double_exp_second_film")
                    .selected_text(cur_film2_label)
                    .truncate()
                    .width((ui.available_width() - 4.0).max(100.0))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(cur_film2.is_none(), tr(lang, "double.second_film_same")).clicked() {
                            state.recipe.double_exposure.second_film_profile = None;
                            changed = true;
                        }
                        for f in &state.film_catalog {
                            if ui.selectable_label(cur_film2.as_deref() == Some(f.id.as_str()), &f.display_name).clicked() {
                                state.recipe.double_exposure.second_film_profile = Some(f.id.clone());
                                changed = true;
                            }
                        }
                    });
                let de = &mut state.recipe.double_exposure;
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.exp2_gamma"), &mut de.exp2_density_gamma, 0.65..=1.45, 1.0, 2, "", "");
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.enlarger_comp"), &mut de.darkroom_enlarger_comp_ev, -2.0..=3.0, 1.0, 2, " EV", "");
                match de.mode {
                    DoubleExposureMode::NegativeSandwich => {
                        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.sandwich_balance"), &mut de.sandwich_density_balance, 0.25..=1.75, 1.0, 2, "", "");
                        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.sandwich_base_layers"), &mut de.sandwich_base_layers, 1.0..=2.0, 1.5, 2, "", "");
                    }
                    DoubleExposureMode::PaperSplitPrint => {
                        changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.paper_split_ratio"), &mut de.paper_split_ratio, 0.1..=0.9, 0.5, 2, "", "");
                    }
                    DoubleExposureMode::InCameraEmulsion => {}
                }
            });
    }

    // 7. Alignment & Splitzer
    egui::CollapsingHeader::new(tr(lang, "double.align_title"))
        .id_salt("double_align_collapse")
        .default_open(false)
        .show(ui, |ui| {
            let de = &mut state.recipe.double_exposure;
            ui.horizontal_wrapped(|ui| {
                for (fit, key) in [
                    (DoubleExposureFitMode::Cover, "double.fit_cover"),
                    (DoubleExposureFitMode::Contain, "double.fit_contain"),
                    (DoubleExposureFitMode::Stretch, "double.fit_stretch"),
                ] {
                    if pill_button(ui, &theme, tr(lang, key), de.fit_mode == fit).clicked() {
                        de.fit_mode = fit;
                        changed = true;
                    }
                }
            });
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.offset_x"), &mut de.offset_x, -0.5..=0.5, 0.0, 2, "", "");
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.offset_y"), &mut de.offset_y, -0.5..=0.5, 0.0, 2, "", "");
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.scale"), &mut de.scale, 0.5..=2.0, 1.0, 2, "×", "");
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.rotation"), &mut de.rotation_deg, -180.0..=180.0, 0.0, 1, "°", "");
            changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.exp2_softness"), &mut de.exp2_softness_sigma, 0.0..=8.0, 0.0, 1, " px", "");
            ui.horizontal_wrapped(|ui| {
                changed |= ui.checkbox(&mut de.flip_horizontal, tr(lang, "double.flip_h")).changed();
                changed |= ui.checkbox(&mut de.flip_vertical, tr(lang, "double.flip_v")).changed();
            });
            ui.horizontal_wrapped(|ui| {
                for (sm, key) in [
                    (SplitzerMode::Off, "double.splitzer_off"),
                    (SplitzerMode::LeftRight, "double.splitzer_lr"),
                    (SplitzerMode::TopBottom, "double.splitzer_tb"),
                    (SplitzerMode::Diagonal, "double.splitzer_diag"),
                    (SplitzerMode::RadialCenter, "double.splitzer_radial"),
                ] {
                    if pill_button_enabled(ui, &theme, tr(lang, key), de.splitzer_mode == sm, true).clicked() {
                        de.splitzer_mode = sm;
                        changed = true;
                    }
                }
            });
            if de.splitzer_mode != SplitzerMode::Off {
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.splitzer_pos"), &mut de.splitzer_position, 0.1..=0.9, 0.5, 2, "", "");
                changed |= studio_slider_f32_accent(ui, &theme, accent, tr(lang, "double.splitzer_feather"), &mut de.splitzer_feather, 0.0..=0.45, 0.08, 2, "", "");
                changed |= ui.checkbox(&mut de.splitzer_swap, tr(lang, "double.splitzer_swap")).changed();
            }
            if pill_button(ui, &theme, tr(lang, "double.reset_align"), false).clicked() {
                de.offset_x = 0.0;
                de.offset_y = 0.0;
                de.scale = 1.0;
                de.rotation_deg = 0.0;
                de.flip_horizontal = false;
                de.flip_vertical = false;
                de.exp2_softness_sigma = 0.0;
                de.splitzer_mode = SplitzerMode::Off;
                changed = true;
            }
        });

    if changed {
        state.mark_dirty();
    }
    action
}
