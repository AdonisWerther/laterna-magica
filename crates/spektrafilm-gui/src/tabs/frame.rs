use egui::{Align2, Color32, ComboBox, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use spektrafilm_studio::{
    CropAspectPreset, FrameAspectRatio, FrameColorMode, FrameFitMode, PaperSurfaceFinish,
    Rotation90, frame_presets, tr, tr_catalog, tr_fmt,
};

use crate::components::{pill_button, studio_slider_f32_accent};
use crate::state::StudioAppState;
use crate::theme::ModuleAccent;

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

/// Emerald Lab, Crop & Frame accordion (`#2ECC9E`).
pub fn show(ui: &mut Ui, state: &mut StudioAppState) {
    let theme = state.theme.clone();
    let lang = state.lang();
    let accent = ModuleAccent::LabFrame.color();
    let mut changed = false;

    // 1. Non-destructive 90° Rotation & Interactive Drag-Box Crop
    let deg = state.recipe.rotation.degrees_cw().to_string();
    ui.label(
        RichText::new(tr_fmt(lang, "frame.rotation_current", &[("deg", &deg)]))
            .small()
            .color(accent),
    );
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
        if pill_button(ui, &theme, tr(lang, "frame.rotate_180"), state.recipe.rotation == Rotation90::Deg180).clicked() {
            state.set_rotation(Rotation90::Deg180);
        }
        if pill_button(ui, &theme, tr(lang, "frame.rotate_reset"), state.recipe.rotation == Rotation90::Deg0).clicked() {
            state.set_rotation(Rotation90::Deg0);
        }
    });

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
        let crop_lbl = if state.crop_mode {
            tr(lang, "crop.exit_mode")
        } else {
            tr(lang, "crop.enter_mode")
        };
        if pill_button(ui, &theme, crop_lbl, state.crop_mode).clicked() {
            if state.crop_mode {
                state.cancel_crop_mode();
            } else {
                state.enter_crop_mode();
            }
        }
        if (state.recipe.crop.is_active() || state.crop_mode)
            && pill_button(ui, &theme, tr(lang, "crop.reset"), false).clicked()
        {
            state.reset_crop();
        }
        let cur_ori = if state.crop_mode { state.crop_draft.orientation } else { state.recipe.crop.orientation };
        let cur_aspect = if state.crop_mode { state.crop_draft.aspect } else { state.recipe.crop.aspect };
        if pill_button(ui, &theme, tr(lang, "frame.flip_orientation"), false).clicked() {
            state.set_crop_aspect(cur_aspect, cur_ori.flipped());
        }
    });

    ui.add_space(4.0);
    ui.label(RichText::new(tr(lang, "crop.aspect_label")).small().color(theme.c_muted()));
    let active_aspect = if state.crop_mode { state.crop_draft.aspect } else { state.recipe.crop.aspect };
    let active_ori = if state.crop_mode { state.crop_draft.orientation } else { state.recipe.crop.orientation };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for &preset in CropAspectPreset::ALL {
            if pill_button(ui, &theme, tr(lang, preset.i18n_key()), active_aspect == preset).clicked() {
                state.set_crop_aspect(preset, active_ori);
                if !state.crop_mode && preset != CropAspectPreset::Free {
                    state.enter_crop_mode();
                    state.set_crop_aspect(preset, active_ori);
                }
            }
        }
    });

    ui.add_space(8.0);

    // 2. Visual Painted Frame Swatches (Polaroid 600, Instax Mini/Square/Wide, White Border, Gallery, XPan...)
    ui.label(RichText::new(tr(lang, "frame.card_preset_title")).small().color(theme.c_muted()));
    let presets = frame_presets();
    let avail_w = ui.available_width().max(120.0);
    let cols = if avail_w >= 265.0 { 3 } else { 2 };
    let gap = 6.0_f32;
    let sw_w = ((avail_w - gap * (cols as f32 - 1.0) - 4.0) / cols as f32).max(66.0);
    let sw_h = 56.0_f32;

    for chunk in presets.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            for preset in chunk {
                let active = state.recipe.paper_frame.preset_id == preset.id
                    && state.recipe.paper_frame.active == preset.params.active;
                let lbl = tr_catalog(lang, &format!("catalog.frame.{}.label", preset.id), &preset.label);
                let desc = tr_catalog(lang, &format!("catalog.frame.{}.desc", preset.id), &preset.description);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(sw_w, sw_h), Sense::click());
                let resp = resp.on_hover_text(&desc);
                if resp.clicked() {
                    preset.apply_to_recipe(&mut state.recipe);
                    changed = true;
                }
                if ui.is_rect_visible(rect) {
                    let p = ui.painter();
                    let cr = CornerRadius::same(7);
                    p.rect_filled(
                        rect,
                        cr,
                        if active {
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36)
                        } else {
                            Color32::from_rgba_unmultiplied(16, 18, 24, 190)
                        },
                    );

                    // Paint miniature instant/print frame silhouette
                    let icon_area = Rect::from_min_max(
                        Pos2::new(rect.left() + 8.0, rect.top() + 5.0),
                        Pos2::new(rect.right() - 8.0, rect.bottom() - 18.0),
                    );
                    if !preset.params.active {
                        let inner_box = Rect::from_center_size(icon_area.center(), Vec2::new(34.0, 22.0));
                        p.rect_filled(inner_box, CornerRadius::same(2), Color32::from_rgb(56, 62, 72));
                        p.rect_stroke(inner_box, CornerRadius::same(2), Stroke::new(1.0_f32, theme.c_muted()), egui::StrokeKind::Inside);
                    } else {
                        let [r, g, b] = preset.params.custom_color_srgb;
                        let paper_col = Color32::from_rgb(r, g, b);
                        let is_wide = matches!(preset.params.aspect_ratio, FrameAspectRatio::InstaxWide | FrameAspectRatio::XPan | FrameAspectRatio::Ratio16x9 | FrameAspectRatio::CinemaScope);
                        let is_tall = matches!(preset.params.aspect_ratio, FrameAspectRatio::Polaroid600 | FrameAspectRatio::InstaxMini);
                        let outer_sz = if is_wide {
                            Vec2::new(40.0, 22.0)
                        } else if is_tall {
                            Vec2::new(24.0, 30.0)
                        } else {
                            Vec2::new(32.0, 26.0)
                        };
                        let paper_rect = Rect::from_center_size(icon_area.center(), outer_sz);
                        p.rect_filled(paper_rect, CornerRadius::same(2), paper_col);
                        let pad_side = (preset.params.border_thickness * 36.0).clamp(2.0, 6.0);
                        let pad_bot = pad_side + (preset.params.bottom_chin_extra * 30.0).clamp(0.0, 9.0);
                        let win_rect = Rect::from_min_max(
                            Pos2::new(paper_rect.left() + pad_side, paper_rect.top() + pad_side),
                            Pos2::new(paper_rect.right() - pad_side, paper_rect.bottom() - pad_bot),
                        );
                        if win_rect.is_positive() {
                            p.rect_filled(win_rect, CornerRadius::same(1), Color32::from_rgb(38, 44, 54));
                        }
                    }

                    let clip = p.with_clip_rect(Rect::from_min_max(
                        Pos2::new(rect.left() + 3.0, rect.bottom() - 17.0),
                        Pos2::new(rect.right() - 3.0, rect.bottom() - 2.0),
                    ));
                    let lbl_col = if active { accent } else { theme.c_text() };
                    let mut job = egui::text::LayoutJob::simple_singleline(lbl, FontId::proportional(9.5), lbl_col);
                    job.wrap = egui::text::TextWrapping {
                        max_width: rect.width() - 6.0,
                        max_rows: 1,
                        break_anywhere: true,
                        overflow_character: Some('…'),
                    };
                    let galley = clip.layout_job(job);
                    clip.galley(
                        Pos2::new(rect.center().x - galley.size().x * 0.5, rect.bottom() - 10.0 - galley.size().y * 0.5),
                        galley,
                        lbl_col,
                    );

                    let bcol = if active {
                        accent
                    } else if resp.hovered() {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 95)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 24)
                    };
                    p.rect_stroke(rect, cr, Stroke::new(if active { 1.7_f32 } else { 1.0_f32 }, bcol), egui::StrokeKind::Inside);
                }
            }
        });
        ui.add_space(gap);
    }

    if state.recipe.paper_frame.active {
        ui.add_space(4.0);
        let pf = &mut state.recipe.paper_frame;
        let cur_aspect_key = ASPECT_OPTIONS
            .iter()
            .find(|(a, _)| *a == pf.aspect_ratio)
            .map(|(_, k)| *k)
            .unwrap_or("frame.aspect_original");
        ui.label(RichText::new(tr(lang, "frame.card_geom_title")).small().color(theme.c_muted()));
        ComboBox::from_id_salt("frame_aspect_combo")
            .selected_text(tr(lang, cur_aspect_key))
            .truncate()
            .width((ui.available_width() - 4.0).clamp(120.0, 320.0))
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

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
            let swapped = pf.aspect_ratio.swapped_orientation();
            if swapped != pf.aspect_ratio
                && pill_button(ui, &theme, tr(lang, "frame.flip_orientation"), false).clicked()
            {
                pf.aspect_ratio = swapped;
                pf.preset_id = "custom".to_string();
                changed = true;
            }
            if pill_button(ui, &theme, tr(lang, "frame.fit_contain"), pf.fit_mode == FrameFitMode::Contain).clicked() {
                pf.fit_mode = FrameFitMode::Contain;
                pf.preset_id = "custom".to_string();
                changed = true;
            }
            if pill_button(ui, &theme, tr(lang, "frame.fit_cover"), pf.fit_mode == FrameFitMode::Cover).clicked() {
                pf.fit_mode = FrameFitMode::Cover;
                pf.preset_id = "custom".to_string();
                changed = true;
            }
        });

        let mut thick_pct = pf.border_thickness * 100.0;
        if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "frame.thickness"), &mut thick_pct, 0.0..=35.0, 5.5, 1, " %", tr(lang, "frame.thickness_tip")) {
            pf.border_thickness = (thick_pct / 100.0).clamp(0.0, 0.35);
            pf.preset_id = "custom".to_string();
            changed = true;
        }
        let mut chin_pct = pf.bottom_chin_extra * 100.0;
        if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "frame.bottom_chin"), &mut chin_pct, 0.0..=35.0, 0.0, 1, " %", tr(lang, "frame.bottom_chin_tip")) {
            pf.bottom_chin_extra = (chin_pct / 100.0).clamp(0.0, 0.35);
            pf.preset_id = "custom".to_string();
            changed = true;
        }

        egui::CollapsingHeader::new(tr(lang, "frame.card_mat_title"))
            .id_salt("frame_mat_collapse")
            .default_open(false)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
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
                    ui.horizontal_wrapped(|ui| {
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
                }
                ui.horizontal_wrapped(|ui| {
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
                if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "frame.texture"), &mut pf.paper_texture, 0.0..=1.0, 0.35, 2, "", tr(lang, "frame.texture_tip")) {
                    pf.preset_id = "custom".to_string();
                    changed = true;
                }
                if studio_slider_f32_accent(ui, &theme, accent, tr(lang, "frame.inner_bevel"), &mut pf.inner_bevel, 0.0..=1.0, 0.35, 2, "", tr(lang, "frame.inner_bevel_tip")) {
                    pf.preset_id = "custom".to_string();
                    changed = true;
                }
            });
    }

    if changed {
        state.mark_dirty();
    }
}
