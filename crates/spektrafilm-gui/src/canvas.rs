use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

use crate::histogram::PreviewHistogram;
use crate::state::{CompareMode, StudioAppState};

/// Render the central darkroom preview canvas with cursor-anchored zoom, latched Split-Wipe handle,
/// Spacebar Original hold, live RGB histogram, and floating status HUD.
pub fn show_canvas(
    ui: &mut egui::Ui,
    state: &mut StudioAppState,
    processed_tex: Option<&TextureHandle>,
    original_tex: Option<&TextureHandle>,
    histogram: Option<&PreviewHistogram>,
) {
    let available = ui.available_rect_before_wrap();
    let (rect, response) = ui.allocate_exact_size(available.size(), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let theme = state.theme.clone();

    painter.rect_filled(rect, 0.0, theme.c_canvas());

    let Some(proc_tex) = processed_tex else {
        draw_empty_welcome(&painter, rect, state);
        return;
    };

    let tex_size = proc_tex.size_vec2();
    let pad = 34.0;
    let fit_scale = ((rect.width() - pad * 2.0) / tex_size.x.max(1.0))
        .min((rect.height() - pad * 2.0) / tex_size.y.max(1.0))
        .max(0.05);
    state.last_fit_scale = fit_scale;

    // Cursor-anchored smooth wheel zoom
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let old_zoom = state.zoom;
            let factor = (1.0 + scroll * 0.0022).clamp(0.5, 2.0);
            let new_zoom = (old_zoom * factor).clamp(0.2, 8.0);
            if let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) {
                let img_center = rect.center() + Vec2::new(state.pan[0], state.pan[1]);
                let offset = pointer - img_center;
                let ratio = new_zoom / old_zoom.max(0.001);
                state.pan[0] -= offset.x * (ratio - 1.0);
                state.pan[1] -= offset.y * (ratio - 1.0);
            }
            state.zoom = new_zoom;
        }
    }
    if response.double_clicked() {
        state.reset_view();
    }

    let display_size = tex_size * fit_scale * state.zoom;
    let center = rect.center() + Vec2::new(state.pan[0], state.pan[1]);
    let img_rect = Rect::from_center_size(center, display_size);

    // Latched split-wipe drag vs canvas pan
    let split_x = img_rect.left() + img_rect.width() * state.split_ratio.clamp(0.02, 0.98);
    if response.drag_started() {
        state.dragging_split = state.compare_mode == CompareMode::Split
            && response
                .interact_pointer_pos()
                .is_some_and(|p| (p.x - split_x).abs() < 26.0);
    }
    if response.drag_stopped() {
        state.dragging_split = false;
    }

    if state.dragging_split && response.dragged() {
        if let Some(pos) = response.interact_pointer_pos() {
            state.split_ratio = ((pos.x - img_rect.left()) / img_rect.width().max(1.0)).clamp(0.02, 0.98);
        }
    } else if response.dragged() {
        let delta = response.drag_delta();
        state.pan[0] += delta.x;
        state.pan[1] += delta.y;
    }

    // Subtle darkroom photo frame shadow & border
    let frame_rect = img_rect.expand(1.5);
    painter.rect_filled(
        frame_rect.translate(Vec2::new(0.0, 5.0)),
        CornerRadius::same(3),
        Color32::from_black_alpha(120),
    );
    painter.rect_stroke(
        frame_rect,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 24)),
        egui::StrokeKind::Outside,
    );

    let hold_before = ui.input(|i| i.key_down(egui::Key::Space));
    let full_uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
    let accent = theme.c_accent();

    if hold_before {
        if let Some(orig) = original_tex {
            painter.image(orig.id(), img_rect, full_uv, Color32::WHITE);
            draw_hud_pill(
                &painter,
                img_rect.left_top() + Vec2::new(12.0, 12.0),
                "ORIGINAL (Leertaste)",
                accent,
            );
        } else {
            painter.image(proc_tex.id(), img_rect, full_uv, Color32::WHITE);
        }
    } else if state.compare_mode == CompareMode::Split {
        if let Some(orig) = original_tex {
            let ratio = state.split_ratio.clamp(0.02, 0.98);
            let sx = img_rect.left() + img_rect.width() * ratio;
            let left_rect = Rect::from_min_max(img_rect.min, Pos2::new(sx, img_rect.max.y));
            let left_uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(ratio, 1.0));
            let right_rect = Rect::from_min_max(Pos2::new(sx, img_rect.min.y), img_rect.max);
            let right_uv = Rect::from_min_max(Pos2::new(ratio, 0.0), Pos2::new(1.0, 1.0));

            painter.image(orig.id(), left_rect, left_uv, Color32::WHITE);
            painter.image(proc_tex.id(), right_rect, right_uv, Color32::WHITE);

            // Crisp divider line + tactile circular grip handle
            painter.line_segment(
                [Pos2::new(sx, img_rect.top()), Pos2::new(sx, img_rect.bottom())],
                Stroke::new(1.8_f32, accent),
            );
            let handle_center = Pos2::new(sx, img_rect.center().y);
            painter.circle_filled(handle_center, 14.0, Color32::from_rgba_unmultiplied(18, 18, 22, 230));
            painter.circle_stroke(handle_center, 14.0, Stroke::new(1.6_f32, accent));
            painter.text(
                handle_center,
                Align2::CENTER_CENTER,
                "◀ ▶",
                FontId::proportional(9.5),
                accent,
            );

            draw_hud_pill(&painter, img_rect.left_top() + Vec2::new(12.0, 12.0), "ORIGINAL", theme.c_muted());
            draw_hud_pill(
                &painter,
                Pos2::new((img_rect.right() - 88.0).max(sx + 10.0), img_rect.top() + 12.0),
                "ANALOG",
                accent,
            );
        } else {
            painter.image(proc_tex.id(), img_rect, full_uv, Color32::WHITE);
        }
    } else {
        painter.image(proc_tex.id(), img_rect, full_uv, Color32::WHITE);
    }

    // Optional live RGB/Luma histogram overlay in top-right corner
    if state.show_histogram {
        if let Some(hist) = histogram {
            let hist_rect = Rect::from_min_size(
                Pos2::new(rect.right() - 208.0, rect.top() + 12.0),
                Vec2::new(196.0, 74.0),
            );
            hist.paint(&painter, hist_rect, &theme);
        }
    }

    // Floating bottom-left film & telemetry HUD pill
    let stock_name = state.active_film_display_name();
    let format_mm = state.recipe.runtime.camera.film_format_mm;
    let dims_txt = state
        .image_dims
        .map(|(w, h)| format!("{w}×{h}"))
        .unwrap_or_default();
    let hud = if state.preview_rendering {
        format!("● Rendert Vorschau…  ·  {stock_name}  ·  {format_mm:.1} mm")
    } else {
        let ms = state
            .last_render_ms
            .map(|m| format!(" · {m} ms"))
            .unwrap_or_default();
        format!(
            "{stock_name}  ·  {format_mm:.1} mm  ·  {dims_txt}  ·  {}{ms}",
            state.recipe.export.output_color_space.display_name()
        )
    };
    draw_hud_pill(
        &painter,
        Pos2::new(rect.left() + 14.0, rect.bottom() - 34.0),
        &hud,
        if state.preview_rendering { accent } else { theme.c_text() },
    );
}

fn draw_empty_welcome(painter: &egui::Painter, rect: Rect, state: &StudioAppState) {
    let theme = &state.theme;
    let center = rect.center();
    let card = Rect::from_center_size(center, Vec2::new(500.0, 230.0));

    painter.rect_filled(card, CornerRadius::same(12), theme.c_card());
    painter.rect_stroke(
        card,
        CornerRadius::same(12),
        Stroke::new(1.2_f32, theme.c_border()),
        egui::StrokeKind::Inside,
    );

    // Subtle film-strip sprocket decoration along top & bottom of welcome card
    let sprocket_color = Color32::from_rgba_unmultiplied(theme.accent[0], theme.accent[1], theme.accent[2], 70);
    for i in 0..10 {
        let sx = card.left() + 26.0 + i as f32 * 48.0;
        let top_hole = Rect::from_min_size(Pos2::new(sx, card.top() + 10.0), Vec2::new(16.0, 8.0));
        let bot_hole = Rect::from_min_size(Pos2::new(sx, card.bottom() - 18.0), Vec2::new(16.0, 8.0));
        painter.rect_filled(top_hole, CornerRadius::same(2), sprocket_color);
        painter.rect_filled(bot_hole, CornerRadius::same(2), sprocket_color);
    }

    painter.text(
        center - Vec2::new(0.0, 44.0),
        Align2::CENTER_CENTER,
        "SPEKTRAFILM STUDIO",
        FontId::proportional(24.0),
        theme.c_accent(),
    );
    painter.text(
        center - Vec2::new(0.0, 14.0),
        Align2::CENTER_CENTER,
        "Physikalische Analogfilm-Dunkelkammer & Lumix LUT Studio",
        FontId::proportional(13.5),
        theme.c_muted(),
    );
    painter.text(
        center + Vec2::new(0.0, 20.0),
        Align2::CENTER_CENTER,
        "Foto (.RW2, .DNG, .JPG, .PNG) oder Lumix LUT (.cube / .vlt) hierher ziehen",
        FontId::proportional(13.5),
        theme.c_text(),
    );
    painter.text(
        center + Vec2::new(0.0, 46.0),
        Align2::CENTER_CENTER,
        "8mm · Super 8 · 16mm · Super 35 · 35mm · Mittel- & Großformat  •  100% Originalauflösung",
        FontId::proportional(11.5),
        theme.c_muted(),
    );
    painter.text(
        center + Vec2::new(0.0, 70.0),
        Align2::CENTER_CENTER,
        "Leertaste = Vorher/Nachher  ·  Doppelklick = Zoom zurücksetzen  ·  Rechts = 7 Studio-Tabs",
        FontId::proportional(11.0),
        theme.c_muted(),
    );
}

fn draw_hud_pill(painter: &egui::Painter, pos: Pos2, label: &str, text_color: Color32) {
    let est_w = (label.chars().count() as f32 * 6.8 + 20.0).max(74.0);
    let badge_rect = Rect::from_min_size(pos, Vec2::new(est_w, 24.0));
    painter.rect_filled(
        badge_rect,
        CornerRadius::same(6),
        Color32::from_rgba_unmultiplied(14, 14, 18, 215),
    );
    painter.rect_stroke(
        badge_rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 26)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        badge_rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.5),
        text_color,
    );
}
