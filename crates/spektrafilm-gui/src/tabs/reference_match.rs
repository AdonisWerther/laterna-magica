use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui, Vec2};
use spektrafilm_studio::tr;

use crate::components::{
    accent_button, pill_badge, pill_button, pill_button_enabled, section_card, studio_slider_f32,
};
use crate::panels::PanelAction;
use crate::state::StudioAppState;

pub fn show(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let mut action = PanelAction::None;
    let theme = state.theme.clone();
    let lang = state.lang();
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

    // 1. Reference photograph loader & preview card
    section_card(
        ui,
        &theme,
        tr(lang, "match.card_ref_title"),
        Some(tr(lang, "match.card_ref_sub")),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                if accent_button(ui, &theme, tr(lang, "match.load_ref_btn"), !state.reference_match_busy)
                    .clicked()
                {
                    action = PanelAction::LoadReferenceImageDialog;
                }
                let has_ref = state.reference_image_path.is_some();
                if has_ref
                    && pill_button_enabled(
                        ui,
                        &theme,
                        tr(lang, "match.rematch_btn"),
                        false,
                        !state.reference_match_busy,
                    )
                    .clicked()
                {
                    action = PanelAction::RerunReferenceMatch;
                }
                if (has_ref || state.reference_match_report.is_some())
                    && pill_button_enabled(
                        ui,
                        &theme,
                        tr(lang, "match.clear_ref_btn"),
                        false,
                        !state.reference_match_busy,
                    )
                    .clicked()
                {
                    state.clear_reference_match();
                }
            });

            if state.reference_match_busy {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(tr(lang, "match.analyzing"))
                            .small()
                            .color(theme.c_accent()),
                    );
                });
            }

            if let Some(tex) = &state.reference_thumb_tex {
                ui.add_space(6.0);
                let sz = tex.size_vec2();
                let max_w = ui.available_width().min(220.0).max(80.0);
                let max_h = 136.0_f32;
                let scale = (max_w / sz.x.max(1.0)).min(max_h / sz.y.max(1.0)).min(1.0);
                let draw_sz = Vec2::new(sz.x * scale, sz.y * scale);
                Frame::new()
                    .stroke(Stroke::new(1.0_f32, theme.c_glass_border()))
                    .corner_radius(CornerRadius::same(4))
                    .show(ui, |ui| {
                        ui.image((tex.id(), draw_sz));
                    });
            }

            if let Some(ref rep) = state.reference_match_report {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{}  ({}×{} · {} ms)",
                            rep.signature.reference_name,
                            rep.signature.source_width,
                            rep.signature.source_height,
                            rep.elapsed_ms
                        ))
                        .small()
                        .color(theme.c_muted()),
                    )
                    .truncate(),
                );
            } else if !state.reference_match_busy {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tr(lang, "match.empty_hint"))
                        .small()
                        .color(theme.c_muted()),
                );
            }
        },
    );

    let Some(report) = state.reference_match_report.clone() else {
        return action;
    };

    // 2. Detected analog signature pills
    section_card(ui, &theme, tr(lang, "match.card_traits_title"), None, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
            let sig = &report.signature;
            if sig.color.is_monochrome {
                pill_badge(ui, tr(lang, "match.trait_bw"), Color32::from_rgb(168, 174, 184));
            } else {
                pill_badge(ui, tr(lang, "match.trait_color"), theme.c_accent());
            }

            let soft_key = if sig.sharpness.sharpness_score < 0.42 {
                "match.trait_soft_high"
            } else if sig.sharpness.sharpness_score < 0.68 {
                "match.trait_soft_med"
            } else {
                "match.trait_soft_low"
            };
            pill_badge(ui, tr(lang, soft_key), Color32::from_rgb(122, 168, 214));

            let grain_key = if sig.grain.grain_rms_luma > 0.038 {
                "match.trait_grain_high"
            } else if sig.grain.grain_rms_luma > 0.018 {
                "match.trait_grain_med"
            } else {
                "match.trait_grain_low"
            };
            pill_badge(ui, tr(lang, grain_key), Color32::from_rgb(186, 152, 112));

            if sig.halation.halation_detected {
                pill_badge(
                    ui,
                    tr(lang, "match.trait_halation"),
                    Color32::from_rgb(220, 108, 78),
                );
            }
            if sig.color.luma_quantiles[0] > 0.055 {
                pill_badge(
                    ui,
                    tr(lang, "match.trait_lifted"),
                    Color32::from_rgb(154, 146, 188),
                );
            }
        });
    });

    // 3. Top-3 matched Spektrafilm recipes (1-click apply)
    section_card(
        ui,
        &theme,
        tr(lang, "match.card_top3_title"),
        Some(tr(lang, "match.card_top3_sub")),
        |ui| {
            let mut clicked_idx: Option<usize> = None;
            let avail_w = ui.available_width().max(140.0);
            for (idx, cand) in report.candidates.iter().enumerate() {
                let selected = state.selected_match_index == Some(idx)
                    && state.recipe.film_active
                    && state.recipe.film_profile == cand.film_id;
                let fill = if selected {
                    theme.c_accent().gamma_multiply(0.18)
                } else {
                    theme.c_elevated_surface()
                };
                let stroke = if selected {
                    Stroke::new(1.2_f32, theme.c_accent())
                } else {
                    Stroke::new(1.0_f32, theme.c_glass_border())
                };
                let card_w = (avail_w - 22.0).max(110.0);
                let resp = Frame::new()
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(theme.corner_radius))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_max_width(card_w);
                        ui.set_width(card_w);
                        ui.horizontal(|ui| {
                            let title_w = (card_w - 44.0).max(60.0);
                            ui.allocate_ui(Vec2::new(title_w, 18.0), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("#{} {}", cand.rank, cand.film_name))
                                            .strong()
                                            .color(theme.c_text()),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{:.0}%", cand.score_pct))
                                        .monospace()
                                        .strong()
                                        .color(if selected {
                                            theme.c_accent()
                                        } else {
                                            theme.c_muted()
                                        }),
                                );
                            });
                        });
                        let sub = if cand.scan_film {
                            tr(lang, "match.badge_direct_scan").to_string()
                        } else {
                            cand.print_name
                                .clone()
                                .or_else(|| cand.print_profile.clone())
                                .unwrap_or_default()
                        };
                        if !sub.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(sub).small().color(theme.c_muted()),
                                )
                                .truncate(),
                            );
                        }
                    })
                    .response
                    .interact(egui::Sense::click());
                if resp.clicked() {
                    clicked_idx = Some(idx);
                }
                if idx + 1 < report.candidates.len() {
                    ui.add_space(4.0);
                }
            }
            if let Some(idx) = clicked_idx {
                state.apply_matched_candidate(idx);
            }
        },
    );

    // 4. Live transfer controls (recompose in <1 ms without re-analyzing)
    section_card(ui, &theme, tr(lang, "match.card_controls_title"), None, |ui| {
        let mut changed = false;

        let mut fidelity_pct = state.reference_controls.color_fidelity * 100.0;
        if studio_slider_f32(
            ui,
            &theme,
            tr(lang, "match.color_fidelity"),
            &mut fidelity_pct,
            0.0..=100.0,
            45.0,
            0,
            "%",
            tr(lang, "match.color_fidelity_tip"),
        ) {
            state.reference_controls.color_fidelity = (fidelity_pct / 100.0).clamp(0.0, 1.0);
            changed = true;
        }

        ui.add_space(4.0);
        if ui
            .checkbox(
                &mut state.reference_controls.apply_softness,
                RichText::new(tr(lang, "match.apply_softness")).color(theme.c_text()),
            )
            .changed()
        {
            changed = true;
        }
        if state.reference_controls.apply_softness {
            let mut soft_pct = state.reference_controls.softness_amount * 100.0;
            if studio_slider_f32(
                ui,
                &theme,
                tr(lang, "match.softness_amount"),
                &mut soft_pct,
                0.0..=150.0,
                100.0,
                0,
                "%",
                "",
            ) {
                state.reference_controls.softness_amount = (soft_pct / 100.0).clamp(0.0, 1.5);
                changed = true;
            }
        }

        ui.add_space(4.0);
        if ui
            .checkbox(
                &mut state.reference_controls.apply_grain_halation,
                RichText::new(tr(lang, "match.apply_grain_halation")).color(theme.c_text()),
            )
            .changed()
        {
            changed = true;
        }
        if state.reference_controls.apply_grain_halation {
            let mut gh_pct = state.reference_controls.grain_halation_amount * 100.0;
            if studio_slider_f32(
                ui,
                &theme,
                tr(lang, "match.grain_halation_amount"),
                &mut gh_pct,
                0.0..=150.0,
                100.0,
                0,
                "%",
                "",
            ) {
                state.reference_controls.grain_halation_amount = (gh_pct / 100.0).clamp(0.0, 1.5);
                changed = true;
            }
        }

        if changed {
            state.recompose_active_match();
        }

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            if pill_button(ui, &theme, tr(lang, "match.save_preset_btn"), false).clicked() {
                action = PanelAction::SaveMatchPreset;
            }
            if pill_button(ui, &theme, tr(lang, "match.export_lut_btn"), false).clicked() {
                action = PanelAction::OpenS9LutExportDialog;
            }
            if state.recipe.reference_grade.active
                && pill_button(ui, &theme, tr(lang, "match.disable_grade_btn"), false).clicked()
            {
                state.clear_reference_grade();
            }
        });
    });

    action
}
