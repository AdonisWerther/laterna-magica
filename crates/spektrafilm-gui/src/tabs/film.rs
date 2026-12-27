use egui::{Color32, ComboBox, RichText, Ui};
use spektrafilm_studio::{film_format_presets, tr, tr_catalog, tr_fmt};

use crate::components::{
    badge_color_for_kind, pill_badge, pill_button, section_card, studio_slider_f32,
    studio_slider_f64,
};
use crate::state::StudioAppState;

const METERING_METHODS: &[(&str, &str)] = &[
    ("center_weighted", "film.meter_center_weighted"),
    ("matrix", "film.meter_matrix"),
    ("multi_zone", "film.meter_multi_zone"),
    ("highlight_weighted", "film.meter_highlight_weighted"),
    ("partial", "film.meter_partial"),
    ("median", "film.meter_median"),
    ("average", "film.meter_average"),
];

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    let mut changed = false;

    if state.recipe.reference_grade.active {
        let ref_label = if state.recipe.reference_grade.reference_name.is_empty() {
            "Match".to_string()
        } else {
            state.recipe.reference_grade.reference_name.clone()
        };
        egui::Frame::new()
            .fill(theme.c_accent().gamma_multiply(0.14))
            .stroke(egui::Stroke::new(1.0_f32, theme.c_accent().gamma_multiply(0.55)))
            .corner_radius(egui::CornerRadius::same(theme.corner_radius))
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr_fmt(
                                lang,
                                "film.ref_grade_active_banner",
                                &[("name", &ref_label)],
                            ))
                            .small()
                            .color(theme.c_text()),
                        )
                        .truncate(),
                    );
                    if pill_button(ui, &theme, tr(lang, "film.ref_grade_disable_btn"), false)
                        .clicked()
                    {
                        state.clear_reference_grade();
                    }
                });
            });
        ui.add_space(6.0);
    }

    // 1. Film stock selector with category filter & badges
    section_card(
        ui,
        &theme,
        tr(lang, "film.card_stock_title"),
        Some(tr(lang, "film.card_stock_sub")),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for cat_key in ["all", "color_negative", "slide", "cinema", "bw"] {
                    let lbl = tr_catalog(lang, &format!("catalog.category.{cat_key}"), cat_key);
                    if pill_button(ui, &theme, &lbl, state.film_category_filter == cat_key).clicked() {
                        state.film_category_filter = cat_key.to_string();
                    }
                }
            });
            ui.add_space(2.0);
            ui.checkbox(
                &mut state.show_approximate_films,
                RichText::new(tr(lang, "film.show_approx"))
                    .small()
                    .color(theme.c_muted()),
            );
            ui.add_space(4.0);

            let current_display = state.active_film_display_name();
            let current_badge_key = if !state.recipe.film_active {
                "orig"
            } else {
                state
                    .active_film_summary()
                    .map(|s| s.badge_key())
                    .unwrap_or("film")
            };
            let current_badge = tr_catalog(lang, &format!("catalog.badge.{current_badge_key}"), current_badge_key);
            let current_is_approx = state.recipe.film_active
                && state
                    .active_film_summary()
                    .is_some_and(|s| s.is_approximate);
            let current_is_positive = state.recipe.film_active
                && state
                    .active_film_summary()
                    .is_some_and(|s| s.is_positive);
            let current_dev_times = if state.recipe.film_active {
                state
                    .active_film_summary()
                    .map(|s| s.development_times.clone())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            let mut selected_new_film: Option<String> = None;
            ui.horizontal(|ui| {
                let combo_w = (ui.available_width() - 82.0).clamp(100.0, 290.0);
                ui.allocate_ui(egui::vec2(combo_w, 26.0), |ui| {
                    ComboBox::from_id_salt("film_stock_picker")
                        .selected_text(&current_display)
                        .truncate()
                        .width(combo_w)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(!state.recipe.film_active, tr(lang, "film.none_orig_entry"))
                                .clicked()
                            {
                                selected_new_film = Some("none".to_string());
                            }
                            ui.separator();
                            for item in &state.film_catalog {
                                if !state.show_approximate_films && item.is_approximate {
                                    continue;
                                }
                                if state.film_category_filter != "all"
                                    && item.category_key() != state.film_category_filter
                                {
                                    continue;
                                }
                                let approx_tag = if item.is_approximate { " [APPROX]" } else { "" };
                                let user_tag = if item.is_user_override { " ★" } else { "" };
                                let badge_txt = tr_catalog(lang, &format!("catalog.badge.{}", item.badge_key()), item.badge());
                                let label = format!("[{}] {}{}{}", badge_txt, item.display_name, approx_tag, user_tag);
                                let is_sel = state.recipe.film_active && state.recipe.film_profile == item.id;
                                if ui.selectable_label(is_sel, label).clicked() {
                                    selected_new_film = Some(item.id.clone());
                                }
                            }
                        });
                });
                pill_badge(ui, &current_badge, badge_color_for_kind(current_badge_key, &theme));
            });

            if let Some(new_id) = selected_new_film {
                state.select_film_profile(&new_id);
                changed = true;
            }

            if !state.recipe.film_active {
                ui.add_space(3.0);
                ui.label(
                    RichText::new(tr(lang, "film.orig_active_hint"))
                        .small()
                        .color(theme.c_muted()),
                );
            } else if current_is_approx {
                ui.add_space(3.0);
                ui.label(
                    RichText::new(tr(lang, "film.approx_hint"))
                        .small()
                        .color(Color32::from_rgb(225, 178, 96)),
                );
            }

            if current_is_positive {
                ui.add_space(3.0);
                ui.label(
                    RichText::new(tr(lang, "film.slide_detected"))
                        .small()
                        .color(Color32::from_rgb(104, 198, 232)),
                );
            }

            if !current_dev_times.is_empty() {
                ui.add_space(4.0);
                let cur_dt = state.recipe.runtime.film_render.development_time;
                let dt_label = cur_dt
                    .map(|t| format!("{t:.1} min"))
                    .unwrap_or_else(|| tr(lang, "film.bw_dev_default").to_string());
                ui.label(RichText::new(tr(lang, "film.bw_dev_time")).small().color(theme.c_muted()));
                ComboBox::from_id_salt("bw_dev_time_combo")
                    .selected_text(dt_label)
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(cur_dt.is_none(), tr(lang, "film.bw_dev_default")).clicked() {
                            state.recipe.runtime.film_render.development_time = None;
                            changed = true;
                        }
                        for &t in &current_dev_times {
                            if ui
                                .selectable_label(cur_dt == Some(t), format!("{t:.1} min"))
                                .clicked()
                            {
                                state.recipe.runtime.film_render.development_time = Some(t);
                                changed = true;
                            }
                        }
                    });
            }
        },
    );

    // 2. Physical Film Format (8mm..8x10" + Continuous mm)
    section_card(
        ui,
        &theme,
        tr(lang, "film.card_format_title"),
        Some(tr(lang, "film.card_format_sub")),
        |ui| {
            let formats = film_format_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for fmt in &formats {
                    let active = (state.recipe.runtime.camera.film_format_mm - fmt.width_mm).abs() < 0.35;
                    let short = tr_catalog(lang, &format!("catalog.format.{}.short", fmt.id), &fmt.short_label);
                    let label = tr_catalog(lang, &format!("catalog.format.{}.label", fmt.id), &fmt.label);
                    let desc = tr_catalog(lang, &format!("catalog.format.{}.desc", fmt.id), &fmt.description);
                    if pill_button(ui, &theme, &short, active)
                        .on_hover_text(format!("{} ({:.2} mm · {})\n{}", label, fmt.width_mm, fmt.aspect_hint, desc))
                        .clicked()
                    {
                        state.recipe.runtime.camera.film_format_mm = fmt.width_mm;
                        state.recipe.runtime.camera.lens_blur_um = fmt.recommended_lens_blur_um;
                        if fmt.width_mm < 15.0 {
                            state.recipe.runtime.scanner.unsharp_mask = [0.55, 0.25];
                        } else if (state.recipe.runtime.scanner.unsharp_mask[1] - 0.25).abs() < 0.05 {
                            state.recipe.runtime.scanner.unsharp_mask = [0.7, 0.7];
                        }
                        changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            changed |= studio_slider_f32(
                ui,
                &theme,
                tr(lang, "film.frame_width"),
                &mut state.recipe.runtime.camera.film_format_mm,
                4.5..=240.0,
                36.0,
                1,
                " mm",
                tr(lang, "film.frame_width_tip"),
            );
        },
    );

    // 3. Camera Exposure & Metering
    section_card(
        ui,
        &theme,
        tr(lang, "film.card_exposure_title"),
        None,
        |ui| {
            changed |= studio_slider_f32(
                ui,
                &theme,
                tr(lang, "film.exposure_ev"),
                &mut state.recipe.runtime.camera.exposure_compensation_ev,
                -4.0..=4.0,
                0.0,
                2,
                " EV",
                tr(lang, "film.exposure_ev_tip"),
            );
            changed |= ui
                .checkbox(&mut state.recipe.runtime.camera.auto_exposure, tr(lang, "film.auto_exposure"))
                .changed();
            if state.recipe.runtime.camera.auto_exposure {
                let current_key = METERING_METHODS
                    .iter()
                    .find(|(id, _)| *id == state.recipe.runtime.camera.auto_exposure_method)
                    .map(|(_, k)| *k)
                    .unwrap_or("film.meter_center_weighted");
                ui.label(RichText::new(tr(lang, "film.metering_method")).small().color(theme.c_muted()));
                ComboBox::from_id_salt("camera_metering_combo")
                    .selected_text(tr(lang, current_key))
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        for &(id, key) in METERING_METHODS {
                            if ui
                                .selectable_label(state.recipe.runtime.camera.auto_exposure_method == id, tr(lang, key))
                                .clicked()
                            {
                                state.recipe.runtime.camera.auto_exposure_method = id.to_string();
                                changed = true;
                            }
                        }
                    });
            }
            ui.add_space(4.0);
            changed |= studio_slider_f32(
                ui,
                &theme,
                tr(lang, "film.push_pull"),
                &mut state.recipe.runtime.film_render.density_curve_gamma,
                0.5..=1.8,
                1.0,
                2,
                "×",
                tr(lang, "film.push_pull_tip"),
            );
        },
    );

    // 4. Chemical DIR Couplers
    section_card(
        ui,
        &theme,
        tr(lang, "film.card_dir_title"),
        Some(tr(lang, "film.card_dir_sub")),
        |ui| {
            let dir = &mut state.recipe.runtime.film_render.dir_couplers;
            changed |= ui.checkbox(&mut dir.active, tr(lang, "film.dir_active")).changed();
            if dir.active {
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    tr(lang, "film.dir_amount"),
                    &mut dir.amount,
                    0.0..=2.5,
                    1.0,
                    2,
                    "×",
                    tr(lang, "film.dir_amount_tip"),
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    tr(lang, "film.dir_interlayer"),
                    &mut dir.inhibition_interlayer,
                    0.0..=2.5,
                    1.0,
                    2,
                    "×",
                    tr(lang, "film.dir_interlayer_tip"),
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    tr(lang, "film.dir_samelayer"),
                    &mut dir.inhibition_samelayer,
                    0.0..=2.5,
                    1.0,
                    2,
                    "×",
                    tr(lang, "film.dir_samelayer_tip"),
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    tr(lang, "film.dir_diffusion"),
                    &mut dir.diffusion_size_um,
                    2.0..=80.0,
                    20.0,
                    1,
                    " µm",
                    tr(lang, "film.dir_diffusion_tip"),
                );
            }
        },
    );

    if changed {
        state.mark_dirty();
    }
}
