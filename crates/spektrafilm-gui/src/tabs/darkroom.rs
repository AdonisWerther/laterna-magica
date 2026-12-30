use egui::{ComboBox, RichText, Ui};
use spektrafilm_studio::{tr, tr_catalog};

use crate::components::{
    badge_color_for_kind, pill_badge, section_card, studio_slider_f32, studio_slider_f64,
};
use crate::state::StudioAppState;

const ILLUMINANTS: &[(&str, &str)] = &[
    ("TH-KG3", "darkroom.illu_th_kg3"),
    ("D50", "darkroom.illu_d50"),
    ("D55", "darkroom.illu_d55"),
    ("D65", "darkroom.illu_d65"),
];

const DIFFUSION_FAMILIES: &[(&str, &str)] = &[
    ("black_pro_mist", "Black Pro Mist"),
    ("pro_mist", "Pro Mist"),
    ("glimmerglass", "Glimmerglass"),
    ("cinebloom", "CineBloom"),
];

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    let mut changed = false;

    let is_positive = state.active_film_summary().is_some_and(|s| s.is_positive);

    // 1. Print Paper & Enlarger Light
    section_card(
        ui,
        &theme,
        tr(lang, "darkroom.card_print_title"),
        Some(tr(lang, "darkroom.card_print_sub")),
        |ui| {
            if is_positive {
                ui.label(
                    RichText::new(tr(lang, "darkroom.slide_hint"))
                        .small()
                        .color(theme.c_secondary()),
                );
                changed |= ui
                    .checkbox(
                        &mut state.recipe.force_print_positive,
                        tr(lang, "darkroom.force_print_positive"),
                    )
                    .changed();
            } else {
                if ui
                    .checkbox(&mut state.recipe.scan_film, tr(lang, "darkroom.scan_direct"))
                    .changed()
                {
                    if state.recipe.scan_film {
                        state.recipe.direct_negative_scan = false;
                    }
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut state.recipe.direct_negative_scan,
                        tr(lang, "darkroom.direct_negative_scan"),
                    )
                    .on_hover_text(tr(lang, "darkroom.direct_negative_scan_tip"))
                    .changed()
                {
                    if state.recipe.direct_negative_scan {
                        state.recipe.scan_film = false;
                    }
                    changed = true;
                }
            }

            let printing_active = if is_positive {
                state.recipe.force_print_positive
            } else {
                !state.recipe.scan_film && !state.recipe.direct_negative_scan
            };

            if printing_active {
                ui.add_space(4.0);
                let current_paper_label = state
                    .recipe
                    .print_profile
                    .as_deref()
                    .and_then(|id| state.print_catalog.iter().find(|p| p.id == id))
                    .map(|p| p.display_name.clone())
                    .or_else(|| state.recipe.print_profile.clone())
                    .unwrap_or_else(|| tr(lang, "darkroom.paper_auto").to_string());

                let paper_badge_key = state
                    .recipe
                    .print_profile
                    .as_deref()
                    .and_then(|id| state.print_catalog.iter().find(|p| p.id == id))
                    .map(|p| p.badge_key())
                    .unwrap_or("auto");
                let paper_badge = tr_catalog(lang, &format!("catalog.badge.{paper_badge_key}"), paper_badge_key);

                ui.horizontal(|ui| {
                    let combo_w = (ui.available_width() - 82.0).clamp(100.0, 290.0);
                    ui.allocate_ui(egui::vec2(combo_w, 26.0), |ui| {
                        ComboBox::from_id_salt("paper_picker")
                            .selected_text(&current_paper_label)
                            .truncate()
                            .width(combo_w)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(state.recipe.print_profile.is_none(), tr(lang, "darkroom.paper_auto"))
                                    .clicked()
                                {
                                    state.recipe.print_profile = None;
                                    changed = true;
                                }
                                for p in &state.print_catalog {
                                    let b = tr_catalog(lang, &format!("catalog.badge.{}", p.badge_key()), p.badge());
                                    let txt = format!("[{b}] {}", p.display_name);
                                    if ui
                                        .selectable_label(
                                            state.recipe.print_profile.as_deref() == Some(p.id.as_str()),
                                            txt,
                                        )
                                        .clicked()
                                    {
                                        state.recipe.print_profile = Some(p.id.clone());
                                        changed = true;
                                    }
                                }
                            });
                    });
                    pill_badge(ui, &paper_badge, badge_color_for_kind(paper_badge_key, &theme));
                });

                ui.add_space(4.0);
                let enl = &mut state.recipe.runtime.enlarger;
                let illu_key = ILLUMINANTS
                    .iter()
                    .find(|(id, _)| *id == enl.illuminant)
                    .map(|(_, k)| *k)
                    .unwrap_or("darkroom.illu_th_kg3");
                ui.label(RichText::new(tr(lang, "darkroom.illuminant")).small().color(theme.c_muted()));
                ComboBox::from_id_salt("enlarger_illuminant_combo")
                    .selected_text(tr(lang, illu_key))
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        for &(id, key) in ILLUMINANTS {
                            if ui.selectable_label(enl.illuminant == id, tr(lang, key)).clicked() {
                                enl.illuminant = id.to_string();
                                changed = true;
                            }
                        }
                    });

                ui.add_space(4.0);
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "darkroom.print_exp"),
                    &mut enl.print_exposure,
                    0.3..=2.5,
                    1.0,
                    2,
                    "×",
                    tr(lang, "darkroom.print_exp_tip"),
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "darkroom.y_filter"),
                    &mut enl.y_filter_shift,
                    -40.0..=40.0,
                    0.0,
                    1,
                    " CC",
                    tr(lang, "darkroom.y_filter_tip"),
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "darkroom.m_filter"),
                    &mut enl.m_filter_shift,
                    -40.0..=40.0,
                    0.0,
                    1,
                    " CC",
                    tr(lang, "darkroom.m_filter_tip"),
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "darkroom.enlarger_blur"),
                    &mut enl.lens_blur,
                    0.0..=3.0,
                    0.0,
                    2,
                    " px",
                    tr(lang, "darkroom.enlarger_blur_tip"),
                );
            }
        },
    );

    let printing_active = if is_positive {
        state.recipe.force_print_positive
    } else {
        !state.recipe.scan_film && !state.recipe.direct_negative_scan
    };

    if printing_active {
        section_card(
            ui,
            &theme,
            tr(lang, "darkroom.card_preflash_title"),
            Some(tr(lang, "darkroom.card_preflash_sub")),
            |ui| {
                let enl = &mut state.recipe.runtime.enlarger;
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "darkroom.preflash"),
                    &mut enl.preflash_exposure,
                    0.0..=0.25,
                    0.0,
                    3,
                    "",
                    tr(lang, "darkroom.preflash_tip"),
                );
                if enl.preflash_exposure > 0.001 {
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "darkroom.preflash_y"),
                        &mut enl.preflash_y_filter_shift,
                        -30.0..=30.0,
                        0.0,
                        1,
                        " CC",
                        tr(lang, "darkroom.preflash_y_tip"),
                    );
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "darkroom.preflash_m"),
                        &mut enl.preflash_m_filter_shift,
                        -30.0..=30.0,
                        0.0,
                        1,
                        " CC",
                        tr(lang, "darkroom.preflash_m_tip"),
                    );
                }

                ui.add_space(4.0);
                let edf = &mut enl.diffusion_filter;
                changed |= ui
                    .checkbox(&mut edf.active, tr(lang, "darkroom.enlarger_diff"))
                    .changed();
                if edf.active {
                    let cur = DIFFUSION_FAMILIES
                        .iter()
                        .find(|(id, _)| *id == edf.filter_family)
                        .map(|(_, l)| *l)
                        .unwrap_or("Black Pro Mist");
                    ComboBox::from_id_salt("enlarger_diff_family")
                        .selected_text(cur)
                        .truncate()
                        .width((ui.available_width() - 12.0).clamp(110.0, 240.0))
                        .show_ui(ui, |ui| {
                            for &(id, label) in DIFFUSION_FAMILIES {
                                if ui.selectable_label(edf.filter_family == id, label).clicked() {
                                    edf.filter_family = id.to_string();
                                    changed = true;
                                }
                            }
                        });
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        tr(lang, "darkroom.black_bloom"),
                        &mut edf.strength,
                        0.05..=2.0,
                        0.5,
                        2,
                        "",
                        tr(lang, "darkroom.black_bloom_tip"),
                    );
                }
            },
        );

        section_card(
            ui,
            &theme,
            tr(lang, "darkroom.card_morph_title"),
            Some(tr(lang, "darkroom.card_morph_sub")),
            |ui| {
                let pr = &mut state.recipe.runtime.print_render;
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "darkroom.paper_gamma"),
                    &mut pr.density_curve_gamma,
                    0.5..=1.8,
                    1.0,
                    2,
                    "×",
                    tr(lang, "darkroom.paper_gamma_tip"),
                );

                let m = &mut pr.density_curves_morph;
                changed |= ui
                    .checkbox(&mut m.active, tr(lang, "darkroom.morph_active"))
                    .changed();
                if m.active {
                    changed |= studio_slider_f64(ui, &theme, tr(lang, "darkroom.morph_contrast"), &mut m.gamma_factor, 0.5..=1.8, 1.0, 2, "×", tr(lang, "darkroom.morph_contrast_tip"));
                    changed |= studio_slider_f64(ui, &theme, tr(lang, "darkroom.morph_fast"), &mut m.gamma_factor_fast, 0.5..=1.8, 1.0, 2, "×", tr(lang, "darkroom.morph_fast_tip"));
                    changed |= studio_slider_f64(ui, &theme, tr(lang, "darkroom.morph_slow"), &mut m.gamma_factor_slow, 0.5..=1.8, 1.0, 2, "×", tr(lang, "darkroom.morph_slow_tip"));
                    changed |= studio_slider_f64(
                        ui,
                        &theme,
                        tr(lang, "darkroom.exhaustion"),
                        &mut m.developer_exhaustion,
                        0.0..=1.0,
                        0.0,
                        2,
                        "",
                        tr(lang, "darkroom.exhaustion_tip"),
                    );
                    egui::CollapsingHeader::new(tr(lang, "darkroom.rgb_contrast_header"))
                        .id_salt("darkroom_rgb_contrast")
                        .default_open(false)
                        .show(ui, |ui| {
                            changed |= studio_slider_f64(ui, &theme, tr(lang, "darkroom.gamma_red"), &mut m.gamma_factor_red, 0.6..=1.5, 1.0, 2, "×", "");
                            changed |= studio_slider_f64(ui, &theme, tr(lang, "darkroom.gamma_green"), &mut m.gamma_factor_green, 0.6..=1.5, 1.0, 2, "×", "");
                            changed |= studio_slider_f64(ui, &theme, tr(lang, "darkroom.gamma_blue"), &mut m.gamma_factor_blue, 0.6..=1.5, 1.0, 2, "×", "");
                        });
                }
            },
        );
    }

    if changed {
        state.mark_dirty();
    }
}
