use egui::{ComboBox, RichText, Ui};
use spektrafilm_studio::{
    FrameAspectRatio, FrameColorMode, FrameFitMode, PaperSurfaceFinish, Rotation90, frame_presets,
    tr, tr_catalog, tr_fmt,
};

use crate::components::{pill_button, section_card, studio_slider_f32};
use crate::state::StudioAppState;

const ASPECT_OPTIONS: &[(FrameAspectRatio, &str)] = &[
    (FrameAspectRatio::Original, "frame.aspect_original"),
    (FrameAspectRatio::Ratio1x1, "frame.aspect_1x1"),
    (FrameAspectRatio::Ratio4x5, "frame.aspect_4x5"),
    (FrameAspectRatio::Ratio5x4, "frame.aspect_5x4"),
    (FrameAspectRatio::Ratio7x6, "frame.aspect_7x6"),
    (FrameAspectRatio::Ratio6x7, "frame.aspect_6x7"),
    (FrameAspectRatio::Ratio3x2, "frame.aspect_3x2"),
    (FrameAspectRatio::Ratio2x3, "frame.aspect_2x3"),
    (FrameAspectRatio::Ratio4x3, "frame.aspect_4x3"),
    (FrameAspectRatio::Ratio3x4, "frame.aspect_3x4"),
    (FrameAspectRatio::DinA, "frame.aspect_din_a"),
    (FrameAspectRatio::DinAPortrait, "frame.aspect_din_a_portrait"),
    (FrameAspectRatio::Ratio16x9, "frame.aspect_16x9"),
    (FrameAspectRatio::Ratio9x16, "frame.aspect_9x16"),
    (FrameAspectRatio::Ratio6x12, "frame.aspect_6x12"),
    (FrameAspectRatio::XPan, "frame.aspect_xpan"),
    (FrameAspectRatio::Ratio6x17, "frame.aspect_6x17"),
    (FrameAspectRatio::CinemaAcademy, "frame.aspect_cinema_academy"),
    (FrameAspectRatio::CinemaFlat, "frame.aspect_cinema_flat"),
    (FrameAspectRatio::CinemaScope, "frame.aspect_cinema_scope"),
    (FrameAspectRatio::Polaroid600, "frame.aspect_polaroid600"),
    (FrameAspectRatio::InstaxMini, "frame.aspect_instax_mini"),
    (FrameAspectRatio::InstaxSquare, "frame.aspect_instax_square"),
    (FrameAspectRatio::InstaxWide, "frame.aspect_instax_wide"),
];

const QUICK_COLORS: &[(&str, [u8; 3])] = &[
    ("frame.color_warm_white", [247, 244, 236]),
    ("frame.color_pure_white", [250, 250, 248]),
    ("frame.color_cream", [242, 235, 220]),
    ("frame.color_ivory", [238, 234, 225]),
    ("frame.color_slate", [42, 44, 48]),
    ("frame.color_black", [20, 21, 23]),
];

pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    let mut changed = false;

    // 0. Non-destructive 90° Rotation (Photo + Video)
    section_card(
        ui,
        &theme,
        tr(lang, "frame.rotation_title"),
        Some(tr(lang, "frame.rotation_sub")),
        |ui| {
            let deg = state.recipe.rotation.degrees_cw().to_string();
            ui.label(
                RichText::new(tr_fmt(lang, "frame.rotation_current", &[("deg", &deg)]))
                    .small()
                    .color(theme.c_secondary()),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                if pill_button(ui, &theme, tr(lang, "frame.rotate_ccw"), false)
                    .on_hover_text(tr(lang, "app.rotate_ccw_tip"))
                    .clicked()
                {
                    state.rotate_90_ccw();
                }
                if pill_button(ui, &theme, tr(lang, "frame.rotate_cw"), false)
                    .on_hover_text(tr(lang, "app.rotate_cw_tip"))
                    .clicked()
                {
                    state.rotate_90_cw();
                }
                if pill_button(
                    ui,
                    &theme,
                    tr(lang, "frame.rotate_180"),
                    state.recipe.rotation == Rotation90::Deg180,
                )
                .clicked()
                {
                    state.set_rotation(Rotation90::Deg180);
                }
                if pill_button(
                    ui,
                    &theme,
                    tr(lang, "frame.rotate_reset"),
                    state.recipe.rotation == Rotation90::Deg0,
                )
                .clicked()
                {
                    state.set_rotation(Rotation90::Deg0);
                }
            });
        },
    );

    // 1. Curated Paper Frame & Instant Film Presets
    section_card(
        ui,
        &theme,
        tr(lang, "frame.card_preset_title"),
        Some(tr(lang, "frame.card_preset_sub")),
        |ui| {
            let presets = frame_presets();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                for preset in &presets {
                    let active = state.recipe.paper_frame.preset_id == preset.id
                        && state.recipe.paper_frame.active == preset.params.active;
                    let lbl = tr_catalog(lang, &format!("catalog.frame.{}.label", preset.id), &preset.label);
                    let desc = tr_catalog(lang, &format!("catalog.frame.{}.desc", preset.id), &preset.description);
                    if pill_button(ui, &theme, &lbl, active)
                        .on_hover_text(&desc)
                        .clicked()
                    {
                        preset.apply_to_recipe(&mut state.recipe);
                        changed = true;
                    }
                }
            });

            ui.add_space(6.0);
            let pf = &mut state.recipe.paper_frame;
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut pf.active, tr(lang, "frame.active")).changed() {
                    if pf.active && pf.preset_id == "off" {
                        pf.preset_id = "custom".to_string();
                    }
                    changed = true;
                }
                if pill_button(ui, &theme, tr(lang, "frame.preview_shadow"), state.theme.canvas_card_shadow)
                    .on_hover_text(tr(lang, "frame.preview_shadow_tip"))
                    .clicked()
                {
                    state.theme.canvas_card_shadow = !state.theme.canvas_card_shadow;
                    state.theme_dirty = true;
                }
            });
        },
    );

    if state.recipe.paper_frame.active {
        // 2. Format, Fit Mode & Border Geometry
        section_card(
            ui,
            &theme,
            tr(lang, "frame.card_geom_title"),
            Some(tr(lang, "frame.card_geom_sub")),
            |ui| {
                let pf = &mut state.recipe.paper_frame;
                let cur_aspect_key = ASPECT_OPTIONS
                    .iter()
                    .find(|(a, _)| *a == pf.aspect_ratio)
                    .map(|(_, k)| *k)
                    .unwrap_or("frame.aspect_original");

                ComboBox::from_id_salt("frame_aspect_combo")
                    .selected_text(tr(lang, cur_aspect_key))
                    .truncate()
                    .width((ui.available_width() - 12.0).clamp(120.0, 340.0))
                    .show_ui(ui, |ui| {
                        for &(ar, key) in ASPECT_OPTIONS {
                            if ui.selectable_label(pf.aspect_ratio == ar, tr(lang, key)).clicked() {
                                pf.aspect_ratio = ar;
                                pf.preset_id = "custom".to_string();
                                match ar {
                                    FrameAspectRatio::Polaroid600 => {
                                        pf.fit_mode = FrameFitMode::Cover;
                                        pf.border_thickness = 0.063;
                                        pf.bottom_chin_extra = 0.190;
                                        pf.surface_finish = PaperSurfaceFinish::InstantGloss;
                                    }
                                    FrameAspectRatio::InstaxMini => {
                                        pf.fit_mode = FrameFitMode::Cover;
                                        pf.border_thickness = 0.087;
                                        pf.bottom_chin_extra = 0.260;
                                        pf.surface_finish = PaperSurfaceFinish::InstantGloss;
                                    }
                                    FrameAspectRatio::InstaxSquare => {
                                        pf.fit_mode = FrameFitMode::Cover;
                                        pf.border_thickness = 0.081;
                                        pf.bottom_chin_extra = 0.210;
                                        pf.surface_finish = PaperSurfaceFinish::InstantGloss;
                                    }
                                    FrameAspectRatio::InstaxWide => {
                                        pf.fit_mode = FrameFitMode::Cover;
                                        pf.border_thickness = 0.072;
                                        pf.bottom_chin_extra = 0.210;
                                        pf.surface_finish = PaperSurfaceFinish::InstantGloss;
                                    }
                                    _ => {}
                                }
                                changed = true;
                            }
                        }
                    });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    let swapped = pf.aspect_ratio.swapped_orientation();
                    if swapped != pf.aspect_ratio
                        && pill_button(ui, &theme, tr(lang, "frame.flip_orientation"), false)
                            .on_hover_text(tr(lang, "frame.flip_orientation_tip"))
                            .clicked()
                    {
                        pf.aspect_ratio = swapped;
                        pf.preset_id = "custom".to_string();
                        changed = true;
                    }
                    ui.label(RichText::new(tr(lang, "frame.fit_label")).small().color(theme.c_muted()));
                    if pill_button(ui, &theme, tr(lang, "frame.fit_contain"), pf.fit_mode == FrameFitMode::Contain)
                        .on_hover_text(tr(lang, "frame.fit_contain_tip"))
                        .clicked()
                    {
                        pf.fit_mode = FrameFitMode::Contain;
                        pf.preset_id = "custom".to_string();
                        changed = true;
                    }
                    if pill_button(ui, &theme, tr(lang, "frame.fit_cover"), pf.fit_mode == FrameFitMode::Cover)
                        .on_hover_text(tr(lang, "frame.fit_cover_tip"))
                        .clicked()
                    {
                        pf.fit_mode = FrameFitMode::Cover;
                        pf.preset_id = "custom".to_string();
                        changed = true;
                    }
                });

                ui.add_space(6.0);
                let mut thick_pct = pf.border_thickness * 100.0;
                if studio_slider_f32(ui, &theme, tr(lang, "frame.thickness"), &mut thick_pct, 0.0..=35.0, 5.5, 1, " %", tr(lang, "frame.thickness_tip")) {
                    pf.border_thickness = (thick_pct / 100.0).clamp(0.0, 0.35);
                    pf.preset_id = "custom".to_string();
                    changed = true;
                }

                let mut chin_pct = pf.bottom_chin_extra * 100.0;
                if studio_slider_f32(ui, &theme, tr(lang, "frame.bottom_chin"), &mut chin_pct, 0.0..=35.0, 0.0, 1, " %", tr(lang, "frame.bottom_chin_tip")) {
                    pf.bottom_chin_extra = (chin_pct / 100.0).clamp(0.0, 0.35);
                    pf.preset_id = "custom".to_string();
                    changed = true;
                }
            },
        );

        // 3. Paper Material, Color & Surface Texture
        section_card(
            ui,
            &theme,
            tr(lang, "frame.card_mat_title"),
            Some(tr(lang, "frame.card_mat_sub")),
            |ui| {
                let pf = &mut state.recipe.paper_frame;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    for (mode, key) in [
                        (FrameColorMode::SelectedPaper, "frame.color_selected_paper"),
                        (FrameColorMode::PaperTinted, "frame.color_tinted"),
                        (FrameColorMode::CustomColor, "frame.color_custom"),
                    ] {
                        if pill_button(ui, &theme, tr(lang, key), pf.color_mode == mode).clicked() {
                            pf.color_mode = mode;
                            pf.preset_id = "custom".to_string();
                            changed = true;
                        }
                    }
                });

                if pf.color_mode != FrameColorMode::SelectedPaper {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tr(lang, "frame.color_label")).small().color(theme.c_muted()));
                        if ui.color_edit_button_srgb(&mut pf.custom_color_srgb).changed() {
                            pf.preset_id = "custom".to_string();
                            changed = true;
                        }
                        for &(key, rgb) in QUICK_COLORS {
                            if pill_button(ui, &theme, tr(lang, key), pf.custom_color_srgb == rgb).clicked() {
                                pf.custom_color_srgb = rgb;
                                pf.preset_id = "custom".to_string();
                                changed = true;
                            }
                        }
                    });
                } else {
                    let active_paper = state
                        .recipe
                        .print_profile
                        .as_deref()
                        .and_then(|id| state.print_catalog.iter().find(|p| p.id == id))
                        .map(|p| p.display_name.clone())
                        .unwrap_or_else(|| tr(lang, "frame.paper_base_auto").to_string());
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr_fmt(lang, "frame.paper_base_label", &[("paper", &active_paper)]))
                            .small()
                            .color(theme.c_secondary()),
                    );
                }

                ui.add_space(6.0);
                ui.label(RichText::new(tr(lang, "frame.surface_label")).small().color(theme.c_muted()));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                    for (finish, key) in [
                        (PaperSurfaceFinish::BarytaFiber, "frame.finish_baryta"),
                        (PaperSurfaceFinish::RcPearl, "frame.finish_rc_pearl"),
                        (PaperSurfaceFinish::InstantGloss, "frame.finish_instant_gloss"),
                        (PaperSurfaceFinish::MatteCotton, "frame.finish_matte_cotton"),
                    ] {
                        if pill_button(ui, &theme, tr(lang, key), pf.surface_finish == finish).clicked() {
                            pf.surface_finish = finish;
                            pf.preset_id = "custom".to_string();
                            changed = true;
                        }
                    }
                });

                ui.add_space(6.0);
                if studio_slider_f32(ui, &theme, tr(lang, "frame.texture"), &mut pf.paper_texture, 0.0..=1.0, 0.35, 2, "", tr(lang, "frame.texture_tip")) {
                    pf.preset_id = "custom".to_string();
                    changed = true;
                }

                if studio_slider_f32(ui, &theme, tr(lang, "frame.inner_bevel"), &mut pf.inner_bevel, 0.0..=1.0, 0.35, 2, "", tr(lang, "frame.inner_bevel_tip")) {
                    pf.preset_id = "custom".to_string();
                    changed = true;
                }
            },
        );
    }

    if changed {
        state.mark_dirty();
    }
}
