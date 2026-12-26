use egui::{ComboBox, RichText, Ui};

use crate::components::{
    badge_color_for_kind, pill_badge, section_card, studio_slider_f32, studio_slider_f64,
};
use crate::state::StudioAppState;

const ILLUMINANTS: &[(&str, &str)] = &[
    ("TH-KG3", "TH-KG3 (Halogen + Wärmeschutz — Standard)"),
    ("D50", "D50 (Normlicht 5000 K)"),
    ("D55", "D55 (Tageslicht 5500 K)"),
    ("D65", "D65 (Kühles Tageslicht 6500 K)"),
];

const DIFFUSION_FAMILIES: &[(&str, &str)] = &[
    ("black_pro_mist", "Black Pro Mist"),
    ("pro_mist", "Pro Mist"),
    ("glimmerglass", "Glimmerglass"),
    ("cinebloom", "CineBloom"),
];

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let mut changed = false;

    let is_positive = state.active_film_summary().is_some_and(|s| s.is_positive);

    // 1. Print Paper & Enlarger Light
    section_card(
        ui,
        &theme,
        "Dunkelkammer-Abzug (Papier & Vergrößerer)",
        Some("Optische Belichtung des Negativs durch den Farbvergrößerer auf echtes Fotopapier."),
        |ui| {
            if is_positive {
                ui.label(
                    RichText::new("Aktiver Film ist ein Diafilm (Positiv) — wird direkt gescannt.")
                        .small()
                        .color(theme.c_secondary()),
                );
                changed |= ui
                    .checkbox(
                        &mut state.recipe.force_print_positive,
                        "Experten-Cross-Process: Dia auf Negativpapier abziehen (invertiert!)",
                    )
                    .changed();
            } else {
                changed |= ui
                    .checkbox(
                        &mut state.recipe.scan_film,
                        "Negativ direkt scannen (ohne Fotopapier)",
                    )
                    .changed();
            }

            let printing_active = if is_positive {
                state.recipe.force_print_positive
            } else {
                !state.recipe.scan_film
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
                    .unwrap_or_else(|| "Auto (passendes Standard-Papier)".to_string());

                let paper_badge = state
                    .recipe
                    .print_profile
                    .as_deref()
                    .and_then(|id| state.print_catalog.iter().find(|p| p.id == id))
                    .map(|p| p.badge())
                    .unwrap_or("AUTO");

                ui.horizontal(|ui| {
                    let combo_w = (ui.available_width() - 78.0).clamp(100.0, 290.0);
                    ui.allocate_ui(egui::vec2(combo_w, 26.0), |ui| {
                        ComboBox::from_id_salt("paper_picker")
                            .selected_text(&current_paper_label)
                            .truncate()
                            .width(combo_w)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(state.recipe.print_profile.is_none(), "Auto (passendes Standard-Papier)")
                                    .clicked()
                                {
                                    state.recipe.print_profile = None;
                                    changed = true;
                                }
                                for p in &state.print_catalog {
                                    let txt = format!("[{}] {}", p.badge(), p.display_name);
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
                    pill_badge(ui, paper_badge, badge_color_for_kind(paper_badge, &theme));
                });

                ui.add_space(4.0);
                let enl = &mut state.recipe.runtime.enlarger;
                let illu_label = ILLUMINANTS
                    .iter()
                    .find(|(id, _)| *id == enl.illuminant)
                    .map(|(_, l)| *l)
                    .unwrap_or("TH-KG3 (Halogen + Wärmeschutz — Standard)");
                ui.label(RichText::new("Lichtquelle").small().color(theme.c_muted()));
                ComboBox::from_id_salt("enlarger_illuminant_combo")
                    .selected_text(illu_label)
                    .truncate()
                    .width((ui.available_width() - 4.0).max(120.0))
                    .show_ui(ui, |ui| {
                        for &(id, label) in ILLUMINANTS {
                            if ui.selectable_label(enl.illuminant == id, label).clicked() {
                                enl.illuminant = id.to_string();
                                changed = true;
                            }
                        }
                    });

                ui.add_space(4.0);
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Print-Belichtung",
                    &mut enl.print_exposure,
                    0.3..=2.5,
                    1.0,
                    2,
                    "×",
                    "Belichtungszeit am Vergrößerer (> 1.0 = dunklerer, dichterer Abzug).",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Farbtemperatur (Y-Filter)",
                    &mut enl.y_filter_shift,
                    -40.0..=40.0,
                    0.0,
                    1,
                    " CC",
                    "Dichroischer Gelb-Filter im Vergrößerer: positiv = wärmer, negativ = kühler/blauer.",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Farbstich (M-Filter)",
                    &mut enl.m_filter_shift,
                    -40.0..=40.0,
                    0.0,
                    1,
                    " CC",
                    "Dichroischer Magenta-Filter: positiv = mehr Magenta, negativ = mehr Grün.",
                );
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Vergrößerer-Objektiv Blur",
                    &mut enl.lens_blur,
                    0.0..=3.0,
                    0.0,
                    2,
                    " px",
                    "Leichte optische Weichheit des Vergrößerungsobjektivs.",
                );
            }
        },
    );

    // 2. Paper Preflash & Enlarger Diffusion (Black-Blooming!)
    let printing_active = if is_positive {
        state.recipe.force_print_positive
    } else {
        !state.recipe.scan_film
    };

    if printing_active {
        section_card(
            ui,
            &theme,
            "Vorbelichtung (Preflash) & Black-Blooming",
            Some("Klassische Dunkelkammer-Tricks: Preflash öffnet Schatten & Lichter; Vergrößerer-Diffusion lässt Schwärzen weich ausbluten."),
            |ui| {
                let enl = &mut state.recipe.runtime.enlarger;
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Papier-Vorbelichtung (Preflash)",
                    &mut enl.preflash_exposure,
                    0.0..=0.25,
                    0.0,
                    3,
                    "",
                    "Sanfte Grundbelichtung des Fotopapiers — senkt harten Kontrast und rettet helle Highlights.",
                );
                if enl.preflash_exposure > 0.001 {
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "Preflash Wärme (Y)",
                        &mut enl.preflash_y_filter_shift,
                        -30.0..=30.0,
                        0.0,
                        1,
                        " CC",
                        "Farbton der Papier-Vorbelichtung (Gelb/Blau).",
                    );
                    changed |= studio_slider_f32(
                        ui,
                        &theme,
                        "Preflash Tint (M)",
                        &mut enl.preflash_m_filter_shift,
                        -30.0..=30.0,
                        0.0,
                        1,
                        " CC",
                        "Farbton der Papier-Vorbelichtung (Magenta/Grün).",
                    );
                }

                ui.add_space(4.0);
                let edf = &mut enl.diffusion_filter;
                changed |= ui
                    .checkbox(&mut edf.active, "Vergrößerer-Diffusion (Black-Blooming)")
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
                        "Black-Bloom Stärke",
                        &mut edf.strength,
                        0.05..=2.0,
                        0.5,
                        2,
                        "",
                        "Weiche dunkle Schatten-Korona um kontrastreiche Kanten (wie Strumpf/Diffusor unterm Vergrößerer).",
                    );
                }
            },
        );

        // 3. Print Curves Morph & Developer Exhaustion
        section_card(
            ui,
            &theme,
            "Papier-Gradation & Entwickler-Erschöpfung",
            Some("Physikalisches Morphing der Papier-Dichtekurven (Gradation, Lichter/Schatten, gealterter Entwickler)."),
            |ui| {
                let pr = &mut state.recipe.runtime.print_render;
                changed |= studio_slider_f32(
                    ui,
                    &theme,
                    "Papier-Gamma (Basis)",
                    &mut pr.density_curve_gamma,
                    0.5..=1.8,
                    1.0,
                    2,
                    "×",
                    "Basis-Steilheit der Papier-Dichtekurve.",
                );

                let m = &mut pr.density_curves_morph;
                changed |= ui
                    .checkbox(&mut m.active, "Papier-Kurven-Morphing aktiv")
                    .changed();
                if m.active {
                    changed |= studio_slider_f64(ui, &theme, "Kontrast-Faktor", &mut m.gamma_factor, 0.5..=1.8, 1.0, 2, "×", "Steilheit der gesamten Gradation.");
                    changed |= studio_slider_f64(ui, &theme, "Lichter-Kontrast (Fast)", &mut m.gamma_factor_fast, 0.5..=1.8, 1.0, 2, "×", "Verändert Schulter / helle Tonwerte.");
                    changed |= studio_slider_f64(ui, &theme, "Schatten-Kontrast (Slow)", &mut m.gamma_factor_slow, 0.5..=1.8, 1.0, 2, "×", "Verändert Fuß / tiefe Schatten.");
                    changed |= studio_slider_f64(
                        ui,
                        &theme,
                        "Entwickler-Erschöpfung",
                        &mut m.developer_exhaustion,
                        0.0..=1.0,
                        0.0,
                        2,
                        "",
                        "Simuliert verbrauchte Dunkelkammer-Chemie — weichere tiefste Schwärzen & Vintage-Patina.",
                    );
                    egui::CollapsingHeader::new("RGB-Kanal-Kontrast")
                        .default_open(false)
                        .show(ui, |ui| {
                            changed |= studio_slider_f64(ui, &theme, "Rot-Gamma", &mut m.gamma_factor_red, 0.6..=1.5, 1.0, 2, "×", "");
                            changed |= studio_slider_f64(ui, &theme, "Grün-Gamma", &mut m.gamma_factor_green, 0.6..=1.5, 1.0, 2, "×", "");
                            changed |= studio_slider_f64(ui, &theme, "Blau-Gamma", &mut m.gamma_factor_blue, 0.6..=1.5, 1.0, 2, "×", "");
                        });
                }
            },
        );
    }

    if changed {
        state.mark_dirty();
    }
}
