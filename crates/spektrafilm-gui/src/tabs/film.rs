use egui::{Align2, Color32, ComboBox, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use spektrafilm_studio::{film_format_presets, tr, tr_catalog, tr_fmt};

use crate::components::{
    badge_color_for_kind, pill_badge, pill_button, studio_slider_f32_accent,
    studio_slider_f64_accent, text_filter_tabs, toggle_switch,
};
use crate::state::StudioAppState;
use crate::tabs::darkroom;
use crate::theme::ModuleAccent;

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
    let accent = ModuleAccent::Film.color();
    let mut changed = false;

    if state.recipe.reference_grade.active {
        let ref_label = if state.recipe.reference_grade.reference_name.is_empty() {
            "Match".to_string()
        } else {
            state.recipe.reference_grade.reference_name.clone()
        };
        egui::Frame::new()
            .fill(ModuleAccent::MatchDouble.soft())
            .stroke(Stroke::new(1.0_f32, ModuleAccent::MatchDouble.border(true)))
            .corner_radius(CornerRadius::same(theme.corner_radius))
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

    // 1. Film category text tabs + search box + [APPROX]
    let cats = ["all", "color_negative", "slide", "cinema", "bw"];
    let cat_labels: Vec<String> = cats
        .iter()
        .map(|k| tr_catalog(lang, &format!("catalog.category.{k}"), k))
        .collect();
    let tab_items: Vec<(&str, bool)> = cats
        .iter()
        .zip(cat_labels.iter())
        .map(|(k, lbl)| (lbl.as_str(), state.film_category_filter == *k))
        .collect();
    if let Some(idx) = text_filter_tabs(ui, &theme, accent, &tab_items) {
        state.film_category_filter = cats[idx].to_string();
    }

    ui.add_space(4.0);
    let avail_w = ui.available_width().max(120.0);
    ui.horizontal(|ui| {
        let search_w = (avail_w - 88.0).max(80.0);
        ui.add(
            egui::TextEdit::singleline(&mut state.film_search)
                .desired_width(search_w)
                .hint_text(tr(lang, "film.search_hint")),
        );
        ui.checkbox(
            &mut state.show_approximate_films,
            RichText::new(tr(lang, "film.show_approx_short"))
                .small()
                .color(theme.c_muted()),
        )
        .on_hover_text(tr(lang, "film.show_approx"));
    });
    ui.add_space(6.0);

    // 2. Live Film-Preview Tile Grid (2 columns on narrow panels, 3 columns on wider panels)
    let search_low = state.film_search.trim().to_lowercase();
    let filtered_ids: Vec<(String, String, String, bool, bool)> = state
        .film_catalog
        .iter()
        .filter(|item| state.show_approximate_films || !item.is_approximate)
        .filter(|item| {
            state.film_category_filter == "all" || item.category_key() == state.film_category_filter
        })
        .filter(|item| {
            search_low.is_empty()
                || item.display_name.to_lowercase().contains(&search_low)
                || item.id.to_lowercase().contains(&search_low)
        })
        .map(|item| {
            (
                item.id.clone(),
                item.display_name.clone(),
                item.badge_key().to_string(),
                item.is_approximate,
                item.is_bw,
            )
        })
        .collect();

    let cols = if avail_w >= 285.0 { 3 } else { 2 };
    let gap = 6.0_f32;
    let tile_w = ((avail_w - gap * (cols as f32 - 1.0) - 4.0) / cols as f32).max(66.0);
    let tile_h = (tile_w * 0.64).clamp(44.0, 68.0);
    let full_tile_h = tile_h + 20.0;

    let mut tiles: Vec<(String, String, String, bool, bool)> = Vec::with_capacity(filtered_ids.len() + 1);
    if search_low.is_empty() && state.film_category_filter == "all" {
        tiles.push((
            "none".to_string(),
            tr(lang, "app.no_film_original").to_string(),
            "orig".to_string(),
            false,
            false,
        ));
    }
    tiles.extend(filtered_ids);

    let mut selected_new_film: Option<String> = None;
    egui::ScrollArea::vertical()
        .id_salt("film_tile_grid_scroll")
        .max_height(250.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for chunk in tiles.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    for (id, name, badge_key, is_approx, is_bw) in chunk {
                        let is_orig = id == "none";
                        let is_sel = if is_orig {
                            !state.recipe.film_active
                        } else {
                            state.recipe.film_active && state.recipe.film_profile == *id
                        };
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(tile_w, full_tile_h),
                            Sense::click(),
                        );
                        if resp.clicked() {
                            selected_new_film = Some(id.clone());
                        }
                        if ui.is_rect_visible(rect) {
                            let p = ui.painter();
                            let cr = CornerRadius::same(6);
                            p.rect_filled(
                                rect,
                                cr,
                                if is_sel {
                                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 34)
                                } else {
                                    Color32::from_rgba_unmultiplied(16, 18, 22, 185)
                                },
                            );
                            let img_rect = Rect::from_min_max(
                                Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
                                Pos2::new(rect.right() - 2.0, rect.top() + tile_h),
                            );
                            let tex_opt = if is_orig {
                                state.film_thumb_base_tex.as_ref()
                            } else {
                                state.film_thumb_textures.get(id)
                            };
                            if let Some(tex) = tex_opt {
                                let sz = tex.size_vec2();
                                let ta = sz.x.max(1.0) / sz.y.max(1.0);
                                let ra = img_rect.width().max(1.0) / img_rect.height().max(1.0);
                                let uv = if ta > ra {
                                    let w = ra / ta;
                                    Rect::from_min_max(Pos2::new((1.0 - w) * 0.5, 0.0), Pos2::new((1.0 + w) * 0.5, 1.0))
                                } else {
                                    let h = ta / ra;
                                    Rect::from_min_max(Pos2::new(0.0, (1.0 - h) * 0.5), Pos2::new(1.0, (1.0 + h) * 0.5))
                                };
                                p.image(tex.id(), img_rect, uv, Color32::WHITE);
                            } else {
                                // Tinted film-stock placeholder swatch while CPU worker generates thumbnail
                                let swatch = if *is_bw {
                                    Color32::from_rgb(74, 76, 80)
                                } else {
                                    let bc = badge_color_for_kind(badge_key, &theme);
                                    Color32::from_rgb(bc.r() / 3 + 22, bc.g() / 3 + 20, bc.b() / 3 + 20)
                                };
                                p.rect_filled(img_rect, CornerRadius::same(4), swatch);
                                p.text(
                                    img_rect.center(),
                                    Align2::CENTER_CENTER,
                                    badge_key.to_uppercase(),
                                    FontId::proportional(9.0),
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 130),
                                );
                            }

                            if *is_approx {
                                let ap = Rect::from_min_size(Pos2::new(img_rect.right() - 18.0, img_rect.top() + 2.0), Vec2::new(16.0, 12.0));
                                p.rect_filled(ap, CornerRadius::same(3), Color32::from_black_alpha(190));
                                p.text(ap.center(), Align2::CENTER_CENTER, "≈", FontId::proportional(9.5), accent);
                            }

                            let label_rect = Rect::from_min_max(
                                Pos2::new(rect.left() + 4.0, rect.top() + tile_h + 1.0),
                                Pos2::new(rect.right() - 4.0, rect.bottom() - 2.0),
                            );
                            let clip = p.with_clip_rect(label_rect);
                            let lbl_col = if is_sel { accent } else { theme.c_text() };
                            let mut job = egui::text::LayoutJob::simple_singleline(
                                name.clone(),
                                FontId::proportional(9.8),
                                lbl_col,
                            );
                            job.wrap = egui::text::TextWrapping {
                                max_width: label_rect.width(),
                                max_rows: 1,
                                break_anywhere: true,
                                overflow_character: Some('…'),
                            };
                            let galley = clip.layout_job(job);
                            clip.galley(
                                Pos2::new(
                                    label_rect.left() + (label_rect.width() - galley.size().x).max(0.0) * 0.5,
                                    label_rect.center().y - galley.size().y * 0.5,
                                ),
                                galley,
                                lbl_col,
                            );

                            let border_col = if is_sel {
                                accent
                            } else if resp.hovered() {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 95)
                            } else {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 24)
                            };
                            p.rect_stroke(
                                rect,
                                cr,
                                Stroke::new(if is_sel { 1.8_f32 } else { 1.0_f32 }, border_col),
                                egui::StrokeKind::Inside,
                            );
                        }
                        resp.on_hover_text(name);
                    }
                });
                ui.add_space(gap);
            }
        });

    if let Some(new_id) = selected_new_film {
        state.select_film_profile(&new_id);
        changed = true;
    }

    // Active stock badge & contextual B&W dev time / slide hint
    ui.add_space(4.0);
    let current_badge_key = if !state.recipe.film_active {
        "orig"
    } else {
        state.active_film_summary().map(|s| s.badge_key()).unwrap_or("film")
    };
    let current_badge = tr_catalog(lang, &format!("catalog.badge.{current_badge_key}"), current_badge_key);
    let current_is_approx = state.recipe.film_active
        && state.active_film_summary().is_some_and(|s| s.is_approximate);
    let current_is_positive = state.recipe.film_active
        && state.active_film_summary().is_some_and(|s| s.is_positive);
    let current_dev_times = if state.recipe.film_active {
        state.active_film_summary().map(|s| s.development_times.clone()).unwrap_or_default()
    } else {
        Vec::new()
    };

    ui.horizontal_wrapped(|ui| {
        pill_badge(ui, &current_badge, badge_color_for_kind(current_badge_key, &theme));
        ui.label(
            RichText::new(state.active_film_display_name())
                .small()
                .strong()
                .color(theme.c_text()),
        );
    });
    if current_is_approx {
        ui.label(RichText::new(tr(lang, "film.approx_hint")).small().color(accent));
    }
    if current_is_positive {
        ui.label(
            RichText::new(tr(lang, "film.slide_detected"))
                .small()
                .color(ModuleAccent::Optics.color()),
        );
    }
    if !current_dev_times.is_empty() {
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
                    if ui.selectable_label(cur_dt == Some(t), format!("{t:.1} min")).clicked() {
                        state.recipe.runtime.film_render.development_time = Some(t);
                        changed = true;
                    }
                }
            });
    }

    ui.add_space(6.0);

    // 3. Exposure & Push/Pull
    changed |= studio_slider_f32_accent(
        ui,
        &theme,
        accent,
        tr(lang, "film.exposure_ev"),
        &mut state.recipe.runtime.camera.exposure_compensation_ev,
        -4.0..=4.0,
        0.0,
        2,
        " EV",
        tr(lang, "film.exposure_ev_tip"),
    );
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr(lang, "film.auto_exposure")).small().color(theme.c_text()));
        if toggle_switch(ui, &mut state.recipe.runtime.camera.auto_exposure, accent, true).clicked() {
            changed = true;
        }
    });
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
    changed |= studio_slider_f32_accent(
        ui,
        &theme,
        accent,
        tr(lang, "film.push_pull"),
        &mut state.recipe.runtime.film_render.density_curve_gamma,
        0.5..=1.8,
        1.0,
        2,
        "×",
        tr(lang, "film.push_pull_tip"),
    );

    ui.add_space(4.0);

    // 4. Physical Film Format (8mm..8x10")
    ui.label(RichText::new(tr(lang, "film.card_format_title")).small().color(theme.c_muted()));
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
    changed |= studio_slider_f32_accent(
        ui,
        &theme,
        accent,
        tr(lang, "film.frame_width"),
        &mut state.recipe.runtime.camera.film_format_mm,
        4.5..=240.0,
        36.0,
        1,
        " mm",
        tr(lang, "film.frame_width_tip"),
    );

    // 5. Collapsible Darkroom / Paper & Chemical DIR Couplers
    egui::CollapsingHeader::new(tr(lang, "film.darkroom_dir_header"))
        .id_salt("film_darkroom_dir_collapse")
        .default_open(false)
        .show(ui, |ui| {
            darkroom::show(ui, state);
            ui.add_space(4.0);
            let dir = &mut state.recipe.runtime.film_render.dir_couplers;
            changed |= ui.checkbox(&mut dir.active, tr(lang, "film.dir_active")).changed();
            if dir.active {
                changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "film.dir_amount"), &mut dir.amount, 0.0..=2.5, 1.0, 2, "×", tr(lang, "film.dir_amount_tip"));
                changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "film.dir_interlayer"), &mut dir.inhibition_interlayer, 0.0..=2.5, 1.0, 2, "×", tr(lang, "film.dir_interlayer_tip"));
                changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "film.dir_samelayer"), &mut dir.inhibition_samelayer, 0.0..=2.5, 1.0, 2, "×", tr(lang, "film.dir_samelayer_tip"));
                changed |= studio_slider_f64_accent(ui, &theme, accent, tr(lang, "film.dir_diffusion"), &mut dir.diffusion_size_um, 2.0..=80.0, 20.0, 1, " µm", tr(lang, "film.dir_diffusion_tip"));
            }
        });

    if changed {
        state.mark_dirty();
    }
}
