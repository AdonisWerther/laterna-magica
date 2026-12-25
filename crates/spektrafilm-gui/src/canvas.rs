use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};

use crate::state::{CompareMode, StudioAppState};
use crate::theme::{ACCENT_AMBER, BG_CANVAS, TEXT_MUTED, TEXT_PRIMARY};

/// Render the central zoomable/pannable preview canvas with Before/After Spacebar hold and Split-Wipe.
pub fn show_canvas(
    ui: &mut egui::Ui,
    state: &mut StudioAppState,
    processed_tex: Option<&TextureHandle>,
    original_tex: Option<&TextureHandle>,
) {
    let available = ui.available_rect_before_wrap();
    let (rect, response) = ui.allocate_exact_size(available.size(), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, BG_CANVAS);

    let Some(proc_tex) = processed_tex else {
        // Clean empty-state dropzone
        let center = rect.center();
        let box_rect = Rect::from_center_size(center, Vec2::new(420.0, 170.0));
        painter.rect_stroke(
            box_rect,
            10.0,
            Stroke::new(1.5, Color32::from_rgb(72, 70, 66)),
            egui::StrokeKind::Inside,
        );
        painter.text(
            center - Vec2::new(0.0, 22.0),
            Align2::CENTER_CENTER,
            "Spektrafilm Studio",
            FontId::proportional(24.0),
            ACCENT_AMBER,
        );
        painter.text(
            center + Vec2::new(0.0, 12.0),
            Align2::CENTER_CENTER,
            "Foto (.RW2, .DNG, .JPG, .PNG) oder Lumix LUT (.cube / .vlt) hierher ziehen",
            FontId::proportional(14.0),
            TEXT_PRIMARY,
        );
        painter.text(
            center + Vec2::new(0.0, 38.0),
            Align2::CENTER_CENTER,
            "oder oben links auf [Öffnen] klicken  •  Export immer in 100% Originalauflösung",
            FontId::proportional(12.0),
            TEXT_MUTED,
        );
        return;
    };

    // Mouse-wheel zoom & click-drag pan
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let factor = (1.0 + scroll * 0.002).clamp(0.5, 2.0);
            state.zoom = (state.zoom * factor).clamp(0.2, 8.0);
        }
    }
    if response.double_clicked() {
        state.reset_view();
    }

    let tex_size = proc_tex.size_vec2();
    let fit_scale = ((rect.width() - 24.0) / tex_size.x.max(1.0))
        .min((rect.height() - 24.0) / tex_size.y.max(1.0))
        .max(0.05);
    state.last_fit_scale = fit_scale;
    let display_size = tex_size * fit_scale * state.zoom;
    let center = rect.center() + Vec2::new(state.pan[0], state.pan[1]);
    let img_rect = Rect::from_center_size(center, display_size);

    // Split-wipe drag vs canvas pan
    let split_x = img_rect.left() + img_rect.width() * state.split_ratio.clamp(0.02, 0.98);
    let dragging_split = state.compare_mode == CompareMode::Split
        && response.dragged()
        && response
            .interact_pointer_pos()
            .is_some_and(|p| (p.x - split_x).abs() < 28.0);

    if dragging_split {
        if let Some(pos) = response.interact_pointer_pos() {
            state.split_ratio = ((pos.x - img_rect.left()) / img_rect.width().max(1.0)).clamp(0.02, 0.98);
        }
    } else if response.dragged() {
        let delta = response.drag_delta();
        state.pan[0] += delta.x;
        state.pan[1] += delta.y;
    }

    let hold_before = ui.input(|i| i.key_down(egui::Key::Space));
    let full_uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));

    if hold_before {
        if let Some(orig) = original_tex {
            painter.image(orig.id(), img_rect, full_uv, Color32::WHITE);
            draw_badge(&painter, img_rect.left_top() + Vec2::new(10.0, 10.0), "ORIGINAL");
        } else {
            painter.image(proc_tex.id(), img_rect, full_uv, Color32::WHITE);
        }
    } else if state.compare_mode == CompareMode::Split {
        if let Some(orig) = original_tex {
            let ratio = state.split_ratio.clamp(0.02, 0.98);
            let split_x = img_rect.left() + img_rect.width() * ratio;
            let left_rect = Rect::from_min_max(img_rect.min, Pos2::new(split_x, img_rect.max.y));
            let left_uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(ratio, 1.0));
            let right_rect = Rect::from_min_max(Pos2::new(split_x, img_rect.min.y), img_rect.max);
            let right_uv = Rect::from_min_max(Pos2::new(ratio, 0.0), Pos2::new(1.0, 1.0));

            painter.image(orig.id(), left_rect, left_uv, Color32::WHITE);
            painter.image(proc_tex.id(), right_rect, right_uv, Color32::WHITE);
            painter.line_segment(
                [Pos2::new(split_x, img_rect.top()), Pos2::new(split_x, img_rect.bottom())],
                Stroke::new(2.0, ACCENT_AMBER),
            );
            draw_badge(&painter, img_rect.left_top() + Vec2::new(10.0, 10.0), "ORIGINAL");
            draw_badge(&painter, Pos2::new(img_rect.right() - 88.0, img_rect.top() + 10.0), "ANALOG");
        } else {
            painter.image(proc_tex.id(), img_rect, full_uv, Color32::WHITE);
        }
    } else {
        painter.image(proc_tex.id(), img_rect, full_uv, Color32::WHITE);
    }

    if state.preview_rendering {
        draw_badge(
            &painter,
            Pos2::new(rect.left() + 14.0, rect.bottom() - 32.0),
            "RENDERT VORSCHAU…",
        );
    }
}

fn draw_badge(painter: &egui::Painter, pos: Pos2, label: &str) {
    let badge_rect = Rect::from_min_size(pos, Vec2::new(label.len() as f32 * 7.8 + 16.0, 22.0));
    painter.rect_filled(badge_rect, 4.0, Color32::from_rgba_unmultiplied(15, 15, 18, 200));
    painter.text(
        badge_rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.0),
        ACCENT_AMBER,
    );
}
