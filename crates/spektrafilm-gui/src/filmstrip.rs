use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, Vec2};
use spektrafilm_studio::{tr, tr_fmt};

use crate::components::{icon_button, pill_button};
use crate::glass::{GlassBackdrop, paint_frosted_panel};
use crate::state::{MediaMode, StudioAppState};

pub enum FilmstripAction {
    None,
    OpenAddFiles,
    ActivateSession(u64),
    CloseSession(u64),
    SyncLookToSelected,
    ClearBatchSelection,
    ExportSelectedBatch,
}

/// Height reserved by the bottom Lightroom-style frosted batch filmstrip.
pub const FILMSTRIP_HEIGHT: f32 = 112.0;

/// Draw the frosted bottom batch filmstrip with sprocket-hole highlights on active/selected
/// frames, flag/star controls, video badges, unsaved dots, and batch look sync bar.
pub fn show_filmstrip(
    ui: &mut Ui,
    state: &mut StudioAppState,
    backdrop: &GlassBackdrop,
) -> FilmstripAction {
    let mut action = FilmstripAction::None;
    let theme = state.theme.clone();
    let lang = state.lang();
    let accent = theme.c_accent();
    let avail = ui.available_rect_before_wrap();
    let bar_rect = Rect::from_min_size(
        avail.min,
        Vec2::new(avail.width().max(200.0), FILMSTRIP_HEIGHT),
    );
    let cr = CornerRadius::same(theme.corner_radius);
    paint_frosted_panel(ui.painter(), bar_rect, cr, backdrop, &theme);

    let inner = bar_rect.shrink2(Vec2::new(10.0, 6.0));
    ui.allocate_ui_at_rect(inner, |ui| {
        ui.set_max_width(inner.width());
        ui.set_width(inner.width());

        // Header bar (24 px): normal flag/stars/+ OR batch active bar
        let batch_count = state.batch_selected_count();
        ui.allocate_ui_with_layout(
            Vec2::new(inner.width(), 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
                if batch_count > 0 {
                    let cnt_str = batch_count.to_string();
                    ui.label(
                        egui::RichText::new(tr_fmt(
                            lang,
                            "filmstrip.batch_active",
                            &[("count", &cnt_str)],
                        ))
                        .small()
                        .strong()
                        .color(accent),
                    );
                    if pill_button(ui, &theme, tr(lang, "filmstrip.sync_look"), true).clicked() {
                        action = FilmstripAction::SyncLookToSelected;
                    }
                    if pill_button(ui, &theme, tr(lang, "filmstrip.export_batch"), false).clicked() {
                        action = FilmstripAction::ExportSelectedBatch;
                    }
                    if pill_button(ui, &theme, tr(lang, "filmstrip.clear_sel"), false).clicked() {
                        action = FilmstripAction::ClearBatchSelection;
                    }
                } else {
                    let count_str = state.sessions.len().to_string();
                    ui.label(
                        egui::RichText::new(tr_fmt(
                            lang,
                            "filmstrip.title_count",
                            &[("count", &count_str)],
                        ))
                        .small()
                        .strong()
                        .color(theme.c_text()),
                    );

                    if let Some(active) = state.active_session_mut() {
                        let flag_lbl = if active.flagged { "⚑" } else { "⚐" };
                        if icon_button(
                            ui,
                            &theme,
                            flag_lbl,
                            active.flagged,
                            true,
                            tr(lang, "filmstrip.flag_tip"),
                        )
                        .clicked()
                        {
                            active.flagged = !active.flagged;
                        }
                        for star in 1u8..=5 {
                            let filled = star <= active.rating;
                            let glyph = if filled { "★" } else { "☆" };
                            let col = if filled { accent } else { theme.c_muted() };
                            let (sr, sresp) = ui.allocate_exact_size(Vec2::new(15.0, 18.0), Sense::click());
                            if sresp.clicked() {
                                active.rating = if active.rating == star { 0 } else { star };
                            }
                            if ui.is_rect_visible(sr) {
                                ui.painter().text(
                                    sr.center(),
                                    Align2::CENTER_CENTER,
                                    glyph,
                                    FontId::proportional(12.0),
                                    col,
                                );
                            }
                        }
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(
                        ui,
                        &theme,
                        "+",
                        false,
                        true,
                        tr(lang, "filmstrip.add_tip"),
                    )
                    .clicked()
                    {
                        action = FilmstripAction::OpenAddFiles;
                    }
                    if inner.width() >= 480.0 && batch_count == 0 {
                        ui.label(
                            egui::RichText::new(tr(lang, "filmstrip.hint_multiselect"))
                                .small()
                                .color(theme.c_muted()),
                        );
                    }
                });
            },
        );

        ui.add_space(4.0);

        // Horizontal scrolling thumbnail strip with film sprocket holes
        if state.sessions.is_empty() {
            let (empty_rect, empty_resp) = ui.allocate_exact_size(
                Vec2::new(inner.width(), 68.0),
                Sense::click(),
            );
            if empty_resp.clicked() {
                action = FilmstripAction::OpenAddFiles;
            }
            ui.painter().rect_stroke(
                empty_rect,
                CornerRadius::same(7),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 24)),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                empty_rect.center(),
                Align2::CENTER_CENTER,
                tr(lang, "filmstrip.empty_drop"),
                FontId::proportional(11.5),
                theme.c_muted(),
            );
        } else {
            let active_id = state.active_session_id;
            let active_dirty = state.active_has_unsaved_changes();
            let mut toggle_select: Option<(u64, bool)> = None;

            ScrollArea::horizontal()
                .id_salt("bottom_filmstrip_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                        for session in &state.sessions {
                            let is_active = Some(session.id) == active_id;
                            let is_selected = session.batch_selected;
                            let is_dirty = if is_active {
                                active_dirty
                            } else {
                                session.has_unsaved_changes()
                            };
                            let has_sprockets = is_active || is_selected;

                            let card_sz = Vec2::new(92.0, 66.0);
                            let (rect, resp) = ui.allocate_exact_size(card_sz, Sense::click());
                            let p = ui.painter();

                            // Outer film frame backing
                            let cr = CornerRadius::same(6);
                            let bg = if has_sprockets {
                                Color32::from_rgba_unmultiplied(12, 13, 16, 232)
                            } else {
                                Color32::from_rgba_unmultiplied(18, 20, 26, 178)
                            };
                            p.rect_filled(rect, cr, bg);

                            // Painted analog film sprocket holes along top/bottom edges of active/batch items
                            let img_pad_y = if has_sprockets { 8.0 } else { 3.0 };
                            if has_sprockets {
                                let hole_col = Color32::from_rgba_unmultiplied(
                                    accent.r(),
                                    accent.g(),
                                    accent.b(),
                                    if is_active { 165 } else { 110 },
                                );
                                for i in 0..6 {
                                    let hx = rect.left() + 8.0 + i as f32 * 14.0;
                                    let top_hole = Rect::from_min_size(Pos2::new(hx, rect.top() + 2.2), Vec2::new(6.0, 3.4));
                                    let bot_hole = Rect::from_min_size(Pos2::new(hx, rect.bottom() - 5.6), Vec2::new(6.0, 3.4));
                                    p.rect_filled(top_hole, CornerRadius::same(1), hole_col);
                                    p.rect_filled(bot_hole, CornerRadius::same(1), hole_col);
                                }
                            }

                            // Thumbnail image (or placeholder name)
                            let thumb_rect = Rect::from_min_max(
                                Pos2::new(rect.left() + 3.0, rect.top() + img_pad_y),
                                Pos2::new(rect.right() - 3.0, rect.bottom() - img_pad_y),
                            );
                            if let Some(tex) = &session.strip_thumb_tex {
                                let sz = tex.size_vec2();
                                let ta = sz.x.max(1.0) / sz.y.max(1.0);
                                let ra = thumb_rect.width().max(1.0) / thumb_rect.height().max(1.0);
                                let uv = if ta > ra {
                                    let w = ra / ta;
                                    Rect::from_min_max(Pos2::new((1.0 - w) * 0.5, 0.0), Pos2::new((1.0 + w) * 0.5, 1.0))
                                } else {
                                    let h = ta / ra;
                                    Rect::from_min_max(Pos2::new(0.0, (1.0 - h) * 0.5), Pos2::new(1.0, (1.0 + h) * 0.5))
                                };
                                p.image(tex.id(), thumb_rect, uv, Color32::WHITE);
                            } else {
                                p.rect_filled(thumb_rect, CornerRadius::same(3), Color32::from_rgba_unmultiplied(40, 44, 52, 200));
                                let short = session
                                    .display_name
                                    .chars()
                                    .take(11)
                                    .collect::<String>();
                                p.text(
                                    thumb_rect.center(),
                                    Align2::CENTER_CENTER,
                                    short,
                                    FontId::proportional(9.2),
                                    theme.c_muted(),
                                );
                            }

                            // Border highlight
                            let border_col = if is_active {
                                accent
                            } else if is_selected {
                                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 185)
                            } else if resp.hovered() {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 85)
                            } else {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 24)
                            };
                            p.rect_stroke(
                                rect,
                                cr,
                                Stroke::new(if is_active { 1.8_f32 } else { 1.0_f32 }, border_col),
                                egui::StrokeKind::Inside,
                            );

                            // Video ▶ badge (bottom-left)
                            if session.media_kind == MediaMode::Video {
                                let vb = Rect::from_min_size(
                                    Pos2::new(thumb_rect.left() + 3.0, thumb_rect.bottom() - 15.0),
                                    Vec2::new(16.0, 13.0),
                                );
                                p.rect_filled(vb, CornerRadius::same(3), Color32::from_black_alpha(190));
                                p.text(vb.center(), Align2::CENTER_CENTER, "▶", FontId::proportional(8.5), Color32::WHITE);
                            }

                            // Unsaved amber dot (bottom-right)
                            if is_dirty {
                                p.circle_filled(
                                    Pos2::new(thumb_rect.right() - 6.0, thumb_rect.bottom() - 6.0),
                                    3.2,
                                    accent,
                                );
                            }

                            // Batch selected circular checkmark badge (top-left)
                            if is_selected {
                                let c = Pos2::new(thumb_rect.left() + 9.0, thumb_rect.top() + 9.0);
                                p.circle_filled(c, 7.0, accent);
                                p.text(c, Align2::CENTER_CENTER, "✓", FontId::proportional(9.5), Color32::from_rgb(18, 20, 24));
                            }

                            // Hover close × button (top-right)
                            let close_rect = Rect::from_min_size(
                                Pos2::new(rect.right() - 17.0, rect.top() + 2.0),
                                Vec2::new(15.0, 15.0),
                            );
                            let pointer_inside = ui
                                .input(|i| i.pointer.hover_pos())
                                .is_some_and(|pos| rect.contains(pos));
                            let mut closed_clicked = false;
                            if pointer_inside {
                                let cresp = ui.interact(
                                    close_rect,
                                    ui.id().with(("strip_close", session.id)),
                                    Sense::click(),
                                );
                                p.circle_filled(
                                    close_rect.center(),
                                    6.5,
                                    if cresp.hovered() {
                                        Color32::from_rgb(220, 82, 82)
                                    } else {
                                        Color32::from_black_alpha(200)
                                    },
                                );
                                p.text(close_rect.center(), Align2::CENTER_CENTER, "×", FontId::proportional(10.0), Color32::WHITE);
                                if cresp.clicked() {
                                    action = FilmstripAction::CloseSession(session.id);
                                    closed_clicked = true;
                                }
                            }

                            if !closed_clicked && resp.on_hover_text(&session.display_name).clicked() {
                                let mods = ui.input(|i| i.modifiers);
                                if mods.ctrl || mods.command || mods.shift {
                                    toggle_select = Some((session.id, mods.shift));
                                } else {
                                    action = FilmstripAction::ActivateSession(session.id);
                                }
                            }
                        }
                    });
                });

            if let Some((sid, shift)) = toggle_select {
                state.toggle_batch_select(sid, shift);
            }
        }
    });

    action
}
