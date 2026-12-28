use egui::{ComboBox, CornerRadius, Frame, RichText, Stroke, Ui, Vec2};
use spektrafilm_studio::{
    DoubleExposureFitMode, DoubleExposureMode, OpticalColorFilter, SplitzerMode,
    apply_double_exposure_preset, double_exposure_presets, tr,
};

use crate::components::{
    accent_button, pill_button, pill_button_enabled, section_card, studio_slider_f32,
};
use crate::panels::PanelAction;
use crate::state::StudioAppState;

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

pub fn show(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let mut action = PanelAction::None;
    let theme = state.theme.clone();
    let lang = state.lang();
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

    let has_exp2 = state.second_exposure_path.is_some();

    // 1. 2nd exposure loader, mode selector & physics presets
    section_card(ui, &theme, tr(lang, "double.mode_title"), None, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            if accent_button(ui, &theme, tr(lang, "double.load_exp2"), true).clicked() {
                action = PanelAction::LoadSecondExposureDialog;
            }
            if has_exp2
                && pill_button(ui, &theme, tr(lang, "double.clear"), false).clicked()
            {
                action = PanelAction::ClearSecondExposure;
            }
            if has_exp2
                && pill_button(
                    ui,
                    &theme,
                    tr(lang, "double.swap_exposures"),
                    state.recipe.double_exposure.swap_exposures,
                )
                .clicked()
            {
                state.recipe.double_exposure.swap_exposures =
                    !state.recipe.double_exposure.swap_exposures;
                state.mark_dirty();
            }
        });

        if let Some(tex) = &state.second_exposure_thumb_tex {
            ui.add_space(6.0);
            let sz = tex.size_vec2();
            let max_w = ui.available_width().min(220.0).max(80.0);
            let max_h = 128.0_f32;
            let scale = (max_w / sz.x.max(1.0)).min(max_h / sz.y.max(1.0)).min(1.0);
            let draw_sz = Vec2::new(sz.x * scale, sz.y * scale);
            Frame::new()
                .stroke(Stroke::new(1.0_f32, theme.c_glass_border()))
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.image((tex.id(), draw_sz));
                });
        }

        if let Some(ref p) = state.second_exposure_path {
            let fname = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            let dims = state
                .second_exposure_dims
                .map(|(w, h)| format!(" ({w}×{h})"))
                .unwrap_or_default();
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(format!("{fname}{dims}"))
                        .small()
                        .color(theme.c_muted()),
                )
                .truncate(),
            );
        } else {
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr(lang, "double.hint_no_exp2"))
                    .small()
                    .color(theme.c_muted()),
            );
        }

        ui.add_space(6.0);
        if ui
            .checkbox(
                &mut state.recipe.double_exposure.active,
                tr(lang, "double.active"),
            )
            .changed()
        {
            state.mark_dirty();
        }

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
            for (mode, key) in [
                (DoubleExposureMode::InCameraEmulsion, "double.mode_in_camera"),
                (DoubleExposureMode::NegativeSandwich, "double.mode_sandwich"),
                (DoubleExposureMode::PaperSplitPrint, "double.mode_paper_split"),
            ] {
                let active = state.recipe.double_exposure.mode == mode;
                if pill_button(ui, &theme, tr(lang, key), active).clicked() {
                    state.recipe.double_exposure.mode = mode;
                    state.mark_dirty();
                }
            }
        });

        let desc_key = match state.recipe.double_exposure.mode {
            DoubleExposureMode::InCameraEmulsion => "double.mode_in_camera_desc",
            DoubleExposureMode::NegativeSandwich => "double.mode_sandwich_desc",
            DoubleExposureMode::PaperSplitPrint => "double.mode_paper_split_desc",
        };
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(lang, desc_key))
                .small()
                .color(theme.c_muted()),
        );

        ui.add_space(6.0);
        ui.label(
            RichText::new(tr(lang, "double.preset_label"))
                .small()
                .color(theme.c_muted()),
        );
        let presets = double_exposure_presets();
        let cur_preset_id = state.recipe.double_exposure.preset_id.clone();
        let cur_preset_label = presets
            .iter()
            .find(|p| p.id == cur_preset_id)
            .map(|p| {
                let k = format!("catalog.double_preset.{}.label", p.id);
                state.tr_catalog(&k, &p.label)
            })
            .unwrap_or_else(|| cur_preset_id.clone());
        let cb_w = ui.available_width().max(100.0);
        ComboBox::from_id_salt("double_exp_preset")
            .selected_text(cur_preset_label)
            .truncate()
            .width(cb_w)
            .show_ui(ui, |ui| {
                for p in &presets {
                    let lk = format!("catalog.double_preset.{}.label", p.id);
                    let dk = format!("catalog.double_preset.{}.desc", p.id);
                    let label = state.tr_catalog(&lk, &p.label);
                    let desc = state.tr_catalog(&dk, &p.description);
                    let selected = state.recipe.double_exposure.preset_id == p.id;
                    if ui
                        .selectable_label(selected, label)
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
    });

    // 2. Radiometry & exposure balance
    section_card(ui, &theme, tr(lang, "double.radiometry_title"), None, |ui| {
        let de = &mut state.recipe.double_exposure;
        let mut changed = false;
        changed |= ui
            .checkbox(&mut de.auto_balance_ev, tr(lang, "double.auto_balance"))
            .changed();
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.exp1_ev"), &mut de.exp1_ev, -3.0..=2.0, -1.0, 2, " EV", "");
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.exp2_ev"), &mut de.exp2_ev, -3.0..=2.0, -1.0, 2, " EV", "");
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.sdr_expand"), &mut de.sdr_highlight_expand, 0.0..=1.0, 0.35, 2, "", "");
        if changed {
            state.mark_dirty();
        }
    });

    // 3. Emulsion & latent-image chemistry
    section_card(ui, &theme, tr(lang, "double.chem_title"), None, |ui| {
        let de = &mut state.recipe.double_exposure;
        let mut changed = false;
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.intermittency"), &mut de.intermittency_decay, 0.0..=0.65, 0.08, 2, "", "");
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.reciprocity_p"), &mut de.reciprocity_p, 0.75..=1.0, 1.0, 2, "", "");
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.clayden"), &mut de.clayden_desensitize, 0.0..=0.85, 0.0, 2, "", "");
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.preflash_fog"), &mut de.pre_flash_fog, 0.0..=0.08, 0.0, 3, "", "");
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.redscale_exp2"), &mut de.redscale_exp2, 0.0..=1.0, 0.0, 2, "", "");
        if changed {
            state.mark_dirty();
        }
    });

    // 4. Spectral optical filters (gels)
    section_card(ui, &theme, tr(lang, "double.filters_title"), None, |ui| {
        let de = &mut state.recipe.double_exposure;
        let mut changed = false;
        let cb_w = ui.available_width().max(100.0);

        ui.label(
            RichText::new(tr(lang, "double.exp1_filter"))
                .small()
                .color(theme.c_muted()),
        );
        ComboBox::from_id_salt("double_exp1_filter")
            .selected_text(filter_label(lang, de.exp1_filter))
            .truncate()
            .width(cb_w)
            .show_ui(ui, |ui| {
                for &f in OpticalColorFilter::ALL {
                    if ui
                        .selectable_value(&mut de.exp1_filter, f, filter_label(lang, f))
                        .clicked()
                    {
                        changed = true;
                    }
                }
            });
        if de.exp1_filter != OpticalColorFilter::None {
            changed |= studio_slider_f32(ui, &theme, tr(lang, "double.filter_strength"), &mut de.exp1_filter_strength, 0.0..=1.0, 0.85, 2, "", "");
        }

        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(lang, "double.exp2_filter"))
                .small()
                .color(theme.c_muted()),
        );
        ComboBox::from_id_salt("double_exp2_filter")
            .selected_text(filter_label(lang, de.exp2_filter))
            .truncate()
            .width(cb_w)
            .show_ui(ui, |ui| {
                for &f in OpticalColorFilter::ALL {
                    if ui
                        .selectable_value(&mut de.exp2_filter, f, filter_label(lang, f))
                        .clicked()
                    {
                        changed = true;
                    }
                }
            });
        if de.exp2_filter != OpticalColorFilter::None {
            changed |= studio_slider_f32(ui, &theme, tr(lang, "double.filter_strength"), &mut de.exp2_filter_strength, 0.0..=1.0, 0.85, 2, "", "");
        }

        ui.add_space(4.0);
        changed |= ui
            .checkbox(&mut de.filter_factor_comp, tr(lang, "double.filter_comp"))
            .changed();

        if changed {
            state.mark_dirty();
        }
    });

    // 5. Darkroom controls (Modes B & C)
    if matches!(
        state.recipe.double_exposure.mode,
        DoubleExposureMode::NegativeSandwich | DoubleExposureMode::PaperSplitPrint
    ) {
        section_card(ui, &theme, tr(lang, "double.darkroom_title"), None, |ui| {
            let mut changed = false;
            let cb_w = ui.available_width().max(100.0);

            ui.label(
                RichText::new(tr(lang, "double.second_film"))
                    .small()
                    .color(theme.c_muted()),
            );
            let cur_film2 = state.recipe.double_exposure.second_film_profile.clone();
            let cur_film2_label = cur_film2
                .as_deref()
                .and_then(|id| {
                    state
                        .film_catalog
                        .iter()
                        .find(|f| f.id == id)
                        .map(|f| f.display_name.clone())
                })
                .unwrap_or_else(|| tr(lang, "double.second_film_same").to_string());
            ComboBox::from_id_salt("double_exp_second_film")
                .selected_text(cur_film2_label)
                .truncate()
                .width(cb_w)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(cur_film2.is_none(), tr(lang, "double.second_film_same"))
                        .clicked()
                    {
                        state.recipe.double_exposure.second_film_profile = None;
                        changed = true;
                    }
                    for f in &state.film_catalog {
                        let sel = cur_film2.as_deref() == Some(f.id.as_str());
                        if ui.selectable_label(sel, &f.display_name).clicked() {
                            state.recipe.double_exposure.second_film_profile = Some(f.id.clone());
                            changed = true;
                        }
                    }
                });

            let de = &mut state.recipe.double_exposure;
            changed |= studio_slider_f32(ui, &theme, tr(lang, "double.exp2_gamma"), &mut de.exp2_density_gamma, 0.65..=1.45, 1.0, 2, "", "");
            changed |= studio_slider_f32(ui, &theme, tr(lang, "double.enlarger_comp"), &mut de.darkroom_enlarger_comp_ev, -2.0..=3.0, 1.0, 2, " EV", "");
            match de.mode {
                DoubleExposureMode::NegativeSandwich => {
                    changed |= studio_slider_f32(ui, &theme, tr(lang, "double.sandwich_balance"), &mut de.sandwich_density_balance, 0.25..=1.75, 1.0, 2, "", "");
                    changed |= studio_slider_f32(ui, &theme, tr(lang, "double.sandwich_base_layers"), &mut de.sandwich_base_layers, 1.0..=2.0, 1.5, 2, "", "");
                }
                DoubleExposureMode::PaperSplitPrint => {
                    changed |= studio_slider_f32(ui, &theme, tr(lang, "double.paper_split_ratio"), &mut de.paper_split_ratio, 0.1..=0.9, 0.5, 2, "", "");
                }
                DoubleExposureMode::InCameraEmulsion => {}
            }
            if changed {
                state.mark_dirty();
            }
        });
    }

    // 6. Alignment, film slip & optical Splitzer
    section_card(ui, &theme, tr(lang, "double.align_title"), None, |ui| {
        let de = &mut state.recipe.double_exposure;
        let mut changed = false;

        ui.label(
            RichText::new(tr(lang, "double.fit_label"))
                .small()
                .color(theme.c_muted()),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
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

        ui.add_space(4.0);
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.offset_x"), &mut de.offset_x, -0.5..=0.5, 0.0, 2, "", "");
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.offset_y"), &mut de.offset_y, -0.5..=0.5, 0.0, 2, "", "");
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.scale"), &mut de.scale, 0.5..=2.0, 1.0, 2, "×", "");
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.rotation"), &mut de.rotation_deg, -180.0..=180.0, 0.0, 1, "°", "");
        changed |= studio_slider_f32(ui, &theme, tr(lang, "double.exp2_softness"), &mut de.exp2_softness_sigma, 0.0..=8.0, 0.0, 1, " px", "");

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
            changed |= ui
                .checkbox(&mut de.flip_horizontal, tr(lang, "double.flip_h"))
                .changed();
            changed |= ui
                .checkbox(&mut de.flip_vertical, tr(lang, "double.flip_v"))
                .changed();
        });

        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(lang, "double.splitzer_mode"))
                .small()
                .color(theme.c_muted()),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
            for (sm, key) in [
                (SplitzerMode::Off, "double.splitzer_off"),
                (SplitzerMode::LeftRight, "double.splitzer_lr"),
                (SplitzerMode::TopBottom, "double.splitzer_tb"),
                (SplitzerMode::Diagonal, "double.splitzer_diag"),
                (SplitzerMode::RadialCenter, "double.splitzer_radial"),
            ] {
                if pill_button_enabled(ui, &theme, tr(lang, key), de.splitzer_mode == sm, true)
                    .clicked()
                {
                    de.splitzer_mode = sm;
                    changed = true;
                }
            }
        });

        if de.splitzer_mode != SplitzerMode::Off {
            ui.add_space(4.0);
            changed |= studio_slider_f32(ui, &theme, tr(lang, "double.splitzer_pos"), &mut de.splitzer_position, 0.1..=0.9, 0.5, 2, "", "");
            changed |= studio_slider_f32(ui, &theme, tr(lang, "double.splitzer_feather"), &mut de.splitzer_feather, 0.0..=0.45, 0.08, 2, "", "");
            changed |= ui
                .checkbox(&mut de.splitzer_swap, tr(lang, "double.splitzer_swap"))
                .changed();
        }

        ui.add_space(4.0);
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

        if changed {
            state.mark_dirty();
        }
    });

    action
}
