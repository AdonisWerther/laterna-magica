use egui::{Color32, ComboBox, RichText, Ui};
use spektrafilm_studio::film_format_presets;

use crate::components::{
    badge_color_for_kind, pill_badge, pill_button, section_card, studio_slider_f32,
    studio_slider_f64,
};
use crate::state::StudioAppState;

const METERING_METHODS: &[(&str, &str)] = &[
    ("center_weighted", "Mittenbetont (Standard)"),
    ("matrix", "Matrix (5×5 Zonen)"),
    ("multi_zone", "Multi-Zone"),
    ("highlight_weighted", "Spitzlicht-betont"),
    ("partial", "Selektiv (Mitte 15%)"),
    ("median", "Median"),
    ("average", "Durchschnitt"),
];

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let mut changed = false;

    // 1. Film stock selector with category filter & badges
    section_card(
        ui,
        &theme,
        "Filmmaterial (Emulsion)",
        Some("Gemessene spektrale Filmprofile — Diafilme werden automatisch positiv gescannt."),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for cat in ["Alle", "Farbnegativ", "Dia / Positiv", "Kino (Motion Picture)", "Schwarz-Weiß"] {
                    let short = match cat {
                        "Kino (Motion Picture)" => "Kino",
                        "Dia / Positiv" => "Dia",
                        "Schwarz-Weiß" => "S/W",
                        other => other,
                    };
                    if pill_button(ui, &theme, short, state.film_category_filter == cat).clicked() {
                        state.film_category_filter = cat.to_string();
                    }
                }
            });
            ui.add_space(2.0);
            ui.checkbox(
                &mut state.show_approximate_films,
                RichText::new("Sample-Profile ([APPROX], z. B. CineStill / LomoChrome) anzeigen")
                    .small()
                    .color(theme.c_muted()),
            );
            ui.add_space(4.0);

            let current_display = state.active_film_display_name();
            let current_badge = if !state.recipe.film_active {
                "ORIG"
            } else {
                state
                    .active_film_summary()
                    .map(|s| s.badge())
                    .unwrap_or("FILM")
            };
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
                let combo_w = (ui.available_width() - 78.0).clamp(100.0, 290.0);
                ui.allocate_ui(egui::vec2(combo_w, 26.0), |ui| {
                    ComboBox::from_id_salt("film_stock_picker")
                        .selected_text(&current_display)
                        .truncate()
                        .width(combo_w)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(!state.recipe.film_active, "[ORIG] Kein Film (Original)")
                                .clicked()
                            {
                                selected_new_film = Some("none".to_string());
                            }
                            ui.separator();
                            for item in &state.film_catalog {
                                if !state.show_approximate_films && item.is_approximate {
                                    continue;
                                }
                                if state.film_category_filter != "Alle"
                                    && item.category() != state.film_category_filter
                                {
                                    continue;
                                }
                                let approx_tag = if item.is_approximate { " [APPROX]" } else { "" };
                                let user_tag = if item.is_user_override { " ★" } else { "" };
                                let label = format!("[{}] {}{}{}", item.badge(), item.display_name, approx_tag, user_tag);
                                let is_sel = state.recipe.film_active && state.recipe.film_profile == item.id;
                                if ui.selectable_label(is_sel, label).clicked() {
                                    selected_new_film = Some(item.id.clone());
                                }
                            }
                        });
                });
                pill_badge(ui, current_badge, badge_color_for_kind(current_badge, &theme));
            });

            if let Some(new_id) = selected_new_film {
                state.select_film_profile(&new_id);
                changed = true;
            }

            if !state.recipe.film_active {
                ui.add_space(3.0);
                ui.label(
                    RichText::new("Originalbild aktiv (keine Filmsimulation). Wähle oben einen Film — Bokeh, CA, Lichtlecks & Kratzer funktionieren auch ohne Film.")
                        .small()
                        .color(theme.c_muted()),
                );
            } else if current_is_approx {
                ui.add_space(3.0);
                ui.label(
                    RichText::new("ℹ [APPROX]: Aus realen Film-Scans modelliert (Hersteller veröffentlicht kein Spektral-Datenblatt).")
                        .small()
                        .color(Color32::from_rgb(225, 178, 96)),
                );
            }

            if current_is_positive {
                ui.add_space(3.0);
                ui.label(
                    RichText::new("✓ Diafilm erkannt: Direkter Positiv-Scan aktiv (keine Farbinvertierung).")
                        .small()
                        .color(Color32::from_rgb(104, 198, 232)),
                );
            }

            if !current_dev_times.is_empty() {
                ui.add_space(4.0);
                let cur_dt = state.recipe.runtime.film_render.development_time;
                let dt_label = cur_dt
                    .map(|t| format!("{t:.1} min"))
                    .unwrap_or_else(|| "Standard (Mitte)".to_string());
                ui.label(RichText::new("S/W Entwicklungszeit").small().color(theme.c_muted()));
                ComboBox::from_id_salt("bw_dev_time_combo")
                    .selected_text(dt_label)
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(cur_dt.is_none(), "Standard (Mitte)").clicked() {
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

    // 2. Physical Film Format (8mm, Super 8, 16mm, Super 16, Super 35, 35mm, 120, 4x5, 8x10 + Custom mm)
    section_card(
        ui,
        &theme,
        "Filmformat (8mm bis 8×10\")",
        Some("Bestimmt physikalische Bildbreite in mm — skaliert Korn, Halation, Streuung & Optik authentisch."),
        |ui| {
            let formats = film_format_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for fmt in &formats {
                    let active = (state.recipe.runtime.camera.film_format_mm - fmt.width_mm).abs() < 0.35;
                    if pill_button(ui, &theme, &fmt.short_label, active)
                        .on_hover_text(format!("{} ({:.2} mm · {})\n{}", fmt.label, fmt.width_mm, fmt.aspect_hint, fmt.description))
                        .clicked()
                    {
                        state.recipe.runtime.camera.film_format_mm = fmt.width_mm;
                        state.recipe.runtime.camera.lens_blur_um = fmt.recommended_lens_blur_um;
                        // Avoid double digital USM crunch on small 8mm/16mm formats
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
                "Bildbreite (stufenlos)",
                &mut state.recipe.runtime.camera.film_format_mm,
                4.5..=240.0,
                36.0,
                1,
                " mm",
                "Kleinere Werte (z.B. 5,8 mm Super 8 oder 10,3 mm 16mm) vergrößern Korn, Halation & Weichheit proportional.",
            );
        },
    );

    // 3. Camera Exposure & Metering
    section_card(
        ui,
        &theme,
        "Kamera-Belichtung & Push/Pull",
        None,
        |ui| {
            changed |= studio_slider_f32(
                ui,
                &theme,
                "Belichtungskorrektur",
                &mut state.recipe.runtime.camera.exposure_compensation_ev,
                -4.0..=4.0,
                0.0,
                2,
                " EV",
                "Belichtungszugabe vor der chemischen Filmentwicklung (über-/unterbelichtetes Negativ).",
            );
            changed |= ui
                .checkbox(&mut state.recipe.runtime.camera.auto_exposure, "Kamera-Belichtungsmesser (Auto-EV)")
                .changed();
            if state.recipe.runtime.camera.auto_exposure {
                let current_label = METERING_METHODS
                    .iter()
                    .find(|(id, _)| *id == state.recipe.runtime.camera.auto_exposure_method)
                    .map(|(_, l)| *l)
                    .unwrap_or("Mittenbetont (Standard)");
                ui.label(RichText::new("Messmethode").small().color(theme.c_muted()));
                ComboBox::from_id_salt("camera_metering_combo")
                    .selected_text(current_label)
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        for &(id, label) in METERING_METHODS {
                            if ui
                                .selectable_label(state.recipe.runtime.camera.auto_exposure_method == id, label)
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
                "Push / Pull Entwicklungs-Gamma",
                &mut state.recipe.runtime.film_render.density_curve_gamma,
                0.5..=1.8,
                1.0,
                2,
                "×",
                "> 1.0 = Push-Entwicklung (höherer Kontrast & kräftigere Farben); < 1.0 = Pull-Entwicklung (weicher).",
            );
        },
    );

    // 4. Chemical DIR Couplers (edge acutance & color purity)
    section_card(
        ui,
        &theme,
        "DIR-Koppler (Chemie & Kantenschärfe)",
        Some("Steuert Farbreinheit (Interlayer-Hemmung) und chemische Kanten-Mikrokontraste (Acutance)."),
        |ui| {
            let dir = &mut state.recipe.runtime.film_render.dir_couplers;
            changed |= ui.checkbox(&mut dir.active, "DIR-Koppler aktiv").changed();
            if dir.active {
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Gesamtstärke",
                    &mut dir.amount,
                    0.0..=2.5,
                    1.0,
                    2,
                    "×",
                    "Skaliert die chemische Farbkoppler-Rückwirkung insgesamt.",
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Interlayer (Farbtrennung)",
                    &mut dir.inhibition_interlayer,
                    0.0..=2.5,
                    1.0,
                    2,
                    "×",
                    "Höhere Werte erzeugen reinere, getrennt wirkende analoge Farben.",
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Same-Layer (Mikrokontrast)",
                    &mut dir.inhibition_samelayer,
                    0.0..=2.5,
                    1.0,
                    2,
                    "×",
                    "Steuert lokale Kantenbetonung (Mackie-Linien / Acutance).",
                );
                changed |= studio_slider_f64(
                    ui,
                    &theme,
                    "Diffusions-Radius",
                    &mut dir.diffusion_size_um,
                    2.0..=80.0,
                    20.0,
                    1,
                    " µm",
                    "Räumliche Ausbreitung der Entwicklungshemmung in der Emulsion.",
                );
            }
        },
    );

    if changed {
        state.mark_dirty();
    }
}
