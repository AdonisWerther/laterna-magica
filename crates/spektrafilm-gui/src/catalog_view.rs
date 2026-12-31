use egui::{Align2, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use spektrafilm_studio::{starter_looks, tr, tr_catalog, tr_fmt};

use crate::components::{accent_button, pill_button, text_filter_tabs};
use crate::glass::{GlassBackdrop, paint_frosted_panel};
use crate::state::{MediaMode, StudioAppState, WorkspaceView};

pub enum CatalogAction {
    None,
    AddFiles,
    AddFolder,
    OpenSession(u64),
    SyncLookToSelected,
    ExportSelectedBatch,
    LoadPreset(String),
}

/// Full-workspace `Katalog` grid view: open sessions with filter & multi-select,
/// plus Starter Looks and Saved Presets cards.
pub fn show_catalog_view(
    ui: &mut Ui,
    state: &mut StudioAppState,
    backdrop: &GlassBackdrop,
) -> CatalogAction {
    let mut action = CatalogAction::None;
    let theme = state.theme.clone();
    let lang = state.lang();
    let accent = theme.c_accent();
    let outer = ui.available_rect_before_wrap();
    let card_rect = outer.shrink2(Vec2::new(10.0, 6.0));
    paint_frosted_panel(
        ui.painter(),
        card_rect,
        CornerRadius::same(theme.corner_radius.saturating_add(2)),
        backdrop,
        &theme,
    );

    let inner = card_rect.shrink2(Vec2::new(16.0, 14.0));
    ui.allocate_ui_at_rect(inner, |ui| {
        ui.set_max_width(inner.width());
        ui.set_width(inner.width());

        // Toolbar row
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            if accent_button(ui, &theme, tr(lang, "catalog_view.add_files"), true).clicked() {
                action = CatalogAction::AddFiles;
            }
            if pill_button(ui, &theme, tr(lang, "catalog_view.add_folder"), false).clicked() {
                action = CatalogAction::AddFolder;
            }
            if pill_button(ui, &theme, tr(lang, "catalog_view.select_all"), false).clicked() {
                state.select_all_sessions();
            }
            let batch_cnt = state.batch_selected_count();
            if batch_cnt > 0 {
                if pill_button(ui, &theme, tr(lang, "filmstrip.clear_sel"), false).clicked() {
                    state.clear_batch_selection();
                }
                if pill_button(ui, &theme, tr(lang, "filmstrip.sync_look"), true).clicked() {
                    action = CatalogAction::SyncLookToSelected;
                }
                if pill_button(ui, &theme, tr(lang, "filmstrip.export_batch"), false).clicked() {
                    action = CatalogAction::ExportSelectedBatch;
                }
            }
        });

        ui.add_space(6.0);

        let filters = [
            ("all", tr(lang, "catalog_view.filter_all")),
            ("photo", tr(lang, "catalog_view.filter_photo")),
            ("video", tr(lang, "catalog_view.filter_video")),
            ("flagged", tr(lang, "catalog_view.filter_flagged")),
            ("rated", tr(lang, "catalog_view.filter_rated")),
        ];
        let tab_items: Vec<(&str, bool)> = filters
            .iter()
            .map(|(id, lbl)| (*lbl, state.catalog_filter == *id))
            .collect();
        if let Some(idx) = text_filter_tabs(ui, &theme, accent, &tab_items) {
            state.catalog_filter = filters[idx].0.to_string();
        }

        ui.add_space(8.0);

        ScrollArea::vertical()
            .id_salt("catalog_workspace_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let sw = (inner.width() - 8.0).max(180.0);
                ui.set_max_width(sw);

                // Media Grid
                let active_id = state.active_session_id;
                let mut toggle_sel: Option<(u64, bool)> = None;
                let filtered_ids: Vec<u64> = state
                    .sessions
                    .iter()
                    .filter(|s| match state.catalog_filter.as_str() {
                        "photo" => s.media_kind == MediaMode::Photo,
                        "video" => s.media_kind == MediaMode::Video,
                        "flagged" => s.flagged,
                        "rated" => s.rating > 0,
                        _ => true,
                    })
                    .map(|s| s.id)
                    .collect();

                if filtered_ids.is_empty() {
                    Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(16, 18, 22, 120))
                        .stroke(Stroke::new(1.0_f32, theme.c_glass_border()))
                        .corner_radius(CornerRadius::same(theme.corner_radius))
                        .inner_margin(Margin::symmetric(16, 28))
                        .show(ui, |ui| {
                            ui.set_width((sw - 34.0).max(120.0));
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new(tr(lang, "catalog_view.empty")).color(theme.c_muted()));
                            });
                        });
                } else {
                    let tile_w = 156.0_f32;
                    let gap = 10.0_f32;
                    let cols = (((sw + gap) / (tile_w + gap)).floor() as usize).max(1);
                    let eff_w = ((sw - gap * (cols.saturating_sub(1) as f32)) / cols as f32).clamp(110.0, 210.0);
                    let tile_h = eff_w * 0.72 + 28.0;

                    for chunk in filtered_ids.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                            for &sid in chunk {
                                if let Some(session) = state.sessions.iter().find(|s| s.id == sid) {
                                    let is_active = Some(sid) == active_id;
                                    let is_sel = session.batch_selected;
                                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(eff_w, tile_h), Sense::click());
                                    let p = ui.painter();
                                    let cr = CornerRadius::same(8);
                                    p.rect_filled(rect, cr, Color32::from_rgba_unmultiplied(18, 20, 26, 205));
                                    let img_r = Rect::from_min_max(
                                        rect.min + Vec2::new(4.0, 4.0),
                                        Pos2::new(rect.right() - 4.0, rect.bottom() - 28.0),
                                    );
                                    if let Some(tex) = &session.strip_thumb_tex {
                                        let sz = tex.size_vec2();
                                        let ta = sz.x.max(1.0) / sz.y.max(1.0);
                                        let ra = img_r.width().max(1.0) / img_r.height().max(1.0);
                                        let uv = if ta > ra {
                                            let w = ra / ta;
                                            Rect::from_min_max(Pos2::new((1.0 - w) * 0.5, 0.0), Pos2::new((1.0 + w) * 0.5, 1.0))
                                        } else {
                                            let h = ta / ra;
                                            Rect::from_min_max(Pos2::new(0.0, (1.0 - h) * 0.5), Pos2::new(1.0, (1.0 + h) * 0.5))
                                        };
                                        p.image(tex.id(), img_r, uv, Color32::WHITE);
                                    } else {
                                        p.rect_filled(img_r, CornerRadius::same(5), Color32::from_rgba_unmultiplied(36, 40, 48, 210));
                                    }
                                    let stroke_col = if is_active {
                                        accent
                                    } else if is_sel {
                                        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 180)
                                    } else {
                                        theme.c_glass_border()
                                    };
                                    p.rect_stroke(
                                        rect,
                                        cr,
                                        Stroke::new(if is_active { 1.8_f32 } else { 1.0_f32 }, stroke_col),
                                        egui::StrokeKind::Inside,
                                    );
                                    if is_sel {
                                        let c = Pos2::new(img_r.left() + 11.0, img_r.top() + 11.0);
                                        p.circle_filled(c, 8.0, accent);
                                        p.text(c, Align2::CENTER_CENTER, "✓", FontId::proportional(10.0), Color32::from_rgb(18, 20, 24));
                                    }
                                    if session.media_kind == MediaMode::Video {
                                        let vb = Rect::from_min_size(Pos2::new(img_r.right() - 22.0, img_r.top() + 4.0), Vec2::new(18.0, 14.0));
                                        p.rect_filled(vb, CornerRadius::same(3), Color32::from_black_alpha(190));
                                        p.text(vb.center(), Align2::CENTER_CENTER, "▶", FontId::proportional(9.0), Color32::WHITE);
                                    }
                                    let name_clip = p.with_clip_rect(Rect::from_min_max(
                                        Pos2::new(rect.left() + 6.0, rect.bottom() - 24.0),
                                        Pos2::new(rect.right() - 6.0, rect.bottom() - 4.0),
                                    ));
                                    name_clip.text(
                                        Pos2::new(rect.left() + 6.0, rect.bottom() - 14.0),
                                        Align2::LEFT_CENTER,
                                        &session.display_name,
                                        FontId::proportional(11.0),
                                        theme.c_text(),
                                    );
                                    if resp.clicked() {
                                        let mods = ui.input(|i| i.modifiers);
                                        if mods.ctrl || mods.command || mods.shift {
                                            toggle_sel = Some((sid, mods.shift));
                                        } else {
                                            action = CatalogAction::OpenSession(sid);
                                        }
                                    }
                                }
                            }
                        });
                        ui.add_space(gap);
                    }
                }

                if let Some((sid, shift)) = toggle_sel {
                    state.toggle_batch_select(sid, shift);
                }

                ui.add_space(12.0);
                ui.label(
                    RichText::new(tr(lang, "setup.starter_title"))
                        .strong()
                        .color(theme.c_text()),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for look in starter_looks() {
                        let lbl = tr_catalog(
                            lang,
                            &format!("catalog.starter.{}.label", look.id),
                            &look.label,
                        );
                        let sub = tr_catalog(
                            lang,
                            &format!("catalog.starter.{}.subtitle", look.id),
                            &look.subtitle,
                        );
                        if pill_button(ui, &theme, &lbl, false)
                            .on_hover_text(&sub)
                            .clicked()
                        {
                            let keep_cs = state.recipe.export.output_color_space;
                            let keep_fmt = state.recipe.export.format;
                            let keep_rot = state.recipe.rotation;
                            let keep_crop = state.recipe.crop;
                            state.recipe = look.recipe.clone();
                            state.recipe.export.output_color_space = keep_cs;
                            state.recipe.export.format = keep_fmt;
                            state.recipe.rotation = keep_rot;
                            state.recipe.crop = keep_crop;
                            state.recipe.randomize_defect_seeds();
                            state.mark_dirty();
                            state.status_message = tr_fmt(lang, "status.starter_loaded", &[("name", &lbl)]);
                            state.set_workspace_view(WorkspaceView::Develop);
                        }
                    }
                });

                if !state.presets.is_empty() {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(tr(lang, "setup.presets_title"))
                            .strong()
                            .color(theme.c_text()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                        for p in &state.presets {
                            let active = state.selected_preset_id.as_deref() == Some(p.id.as_str());
                            if pill_button(ui, &theme, &p.name, active).clicked() {
                                action = CatalogAction::LoadPreset(p.id.clone());
                            }
                        }
                    });
                }

                ui.add_space(12.0);
            });
    });

    action
}
