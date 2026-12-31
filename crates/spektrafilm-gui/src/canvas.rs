use egui::{Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};
use spektrafilm_studio::{DepthMapBuf, DepthSource, tr};

use crate::components::ASCII_LOGO_HERO;
use crate::glass::{GlassBackdrop, paint_ambient_background};
use crate::state::{CompareMode, CropDragKind, MediaMode, StudioAppState};

/// Render the central darkroom preview canvas with Layer-01 blurred ambient photo backdrop,
/// cursor-anchored zoom, sleek Before/After Split-Wipe (`Vorher`/`Nachher`), Spacebar Original hold,
/// Vintage Bokeh focus-point picking & overlay, interactive Drag-Box Crop overlay, and bottom HUD.
/// Returns the rendered photograph rectangle (`img_rect`) so floating Milchglas panels can sample
/// the exact overlapping blurred photo slice on the next pass.
#[allow(clippy::too_many_arguments)]
pub fn show_canvas(
    ui: &mut egui::Ui,
    state: &mut StudioAppState,
    processed_tex: Option<&TextureHandle>,
    original_tex: Option<&TextureHandle>,
    depth_map: Option<&DepthMapBuf>,
    backdrop: &GlassBackdrop,
    safe_insets: [f32; 4],
) -> Option<Rect> {
    let available = ui.available_rect_before_wrap();
    let (rect, response) = ui.allocate_exact_size(available.size(), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let theme = state.theme.clone();

    // Layer 01: Neutral darkroom base + softly blurred active photograph (~6% visibility).
    paint_ambient_background(&painter, ui.ctx().screen_rect(), backdrop, &theme);

    let safe_rect = Rect::from_min_max(
        Pos2::new(
            (rect.left() + safe_insets[0]).min(rect.right() - 120.0),
            (rect.top() + safe_insets[1]).min(rect.bottom() - 120.0),
        ),
        Pos2::new(
            (rect.right() - safe_insets[2]).max(rect.left() + 120.0),
            (rect.bottom() - safe_insets[3]).max(rect.top() + 120.0),
        ),
    );

    let Some(proc_tex) = processed_tex else {
        if state.media_mode == MediaMode::Video {
            draw_video_waiting(&painter, safe_rect, state);
        } else {
            draw_empty_welcome(&painter, safe_rect, state);
        }
        return None;
    };

    let tex_size = proc_tex.size_vec2();
    let pad = 26.0;
    let fit_scale = ((safe_rect.width() - pad * 2.0).max(80.0) / tex_size.x.max(1.0))
        .min((safe_rect.height() - pad * 2.0).max(80.0) / tex_size.y.max(1.0))
        .max(0.05);
    state.last_fit_scale = fit_scale;

    if response.hovered() && !state.crop_mode {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let old_zoom = state.zoom;
            let factor = (1.0 + scroll * 0.0022).clamp(0.5, 2.0);
            let new_zoom = (old_zoom * factor).clamp(0.2, 8.0);
            if let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) {
                let img_center = safe_rect.center() + Vec2::new(state.pan[0], state.pan[1]);
                let offset = pointer - img_center;
                let ratio = new_zoom / old_zoom.max(0.001);
                state.pan[0] -= offset.x * (ratio - 1.0);
                state.pan[1] -= offset.y * (ratio - 1.0);
            }
            state.zoom = new_zoom;
        }
    }
    if response.double_clicked() && !state.crop_mode {
        state.reset_view();
    }

    let display_size = tex_size * fit_scale * state.zoom;
    let center = safe_rect.center() + Vec2::new(state.pan[0], state.pan[1]);
    let img_rect = Rect::from_center_size(center, display_size);

    // Interactive Vintage Bokeh focus-point picking (disabled while crop_mode is active)
    let shift_held = ui.input(|i| i.modifiers.shift);
    let can_pick_focus = !state.crop_mode
        && state.recipe.vintage_bokeh.active
        && (state.focus_pick_mode || shift_held);
    if can_pick_focus && response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
    }
    if can_pick_focus && response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            if img_rect.contains(pos) {
                let u = ((pos.x - img_rect.left()) / img_rect.width().max(1.0)).clamp(0.0, 1.0);
                let v = ((pos.y - img_rect.top()) / img_rect.height().max(1.0)).clamp(0.0, 1.0);
                state.recipe.vintage_bokeh.focus_x = u;
                state.recipe.vintage_bokeh.focus_y = v;
                if state.recipe.vintage_bokeh.depth_source == DepthSource::ExternalMap {
                    if let Some(dm) = depth_map {
                        let raw_z = dm.sample_bilinear(u, v);
                        state.recipe.vintage_bokeh.focus_depth = if state.recipe.vintage_bokeh.invert_depth {
                            1.0 - raw_z
                        } else {
                            raw_z
                        };
                    }
                }
                state.focus_pick_mode = false;
                state.mark_dirty();
            }
        }
    }

    // Latched split-wipe drag vs canvas pan (disabled when crop_mode handles drag gestures)
    let split_x = img_rect.left() + img_rect.width() * state.split_ratio.clamp(0.02, 0.98);
    if !state.crop_mode {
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
    }

    // Subtle hairline border framing the displayed photograph
    let frame_rect = img_rect.expand(1.0);
    painter.rect_stroke(
        frame_rect,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 26)),
        egui::StrokeKind::Outside,
    );

    let hold_before = !state.crop_mode
        && state.media_mode == MediaMode::Photo
        && ui.input(|i| i.key_down(egui::Key::Space));
    let full_uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
    let accent = theme.c_accent();

    if hold_before {
        if let Some(orig) = original_tex {
            let orig_sz = orig.size_vec2();
            let s = (img_rect.width() / orig_sz.x.max(1.0)).min(img_rect.height() / orig_sz.y.max(1.0));
            let fit_orig = Rect::from_center_size(img_rect.center(), orig_sz * s);
            painter.image(orig.id(), fit_orig, full_uv, Color32::WHITE);
            draw_hud_pill(
                &painter,
                fit_orig.left_top() + Vec2::new(12.0, 12.0),
                state.tr("canvas.original_space"),
                accent,
            );
        } else {
            painter.image(proc_tex.id(), img_rect, full_uv, Color32::WHITE);
        }
    } else if !state.crop_mode
        && state.media_mode == MediaMode::Photo
        && state.compare_mode == CompareMode::Split
        && !state.recipe.paper_frame.active
    {
        if let Some(orig) = original_tex {
            let ratio = state.split_ratio.clamp(0.02, 0.98);
            let sx = img_rect.left() + img_rect.width() * ratio;
            let left_rect = Rect::from_min_max(img_rect.min, Pos2::new(sx, img_rect.max.y));
            let left_uv = if state.recipe.crop.is_active() {
                let s = state.recipe.crop.sanitized();
                Rect::from_min_max(
                    Pos2::new(s.x0, s.y0),
                    Pos2::new(s.x0 + (s.x1 - s.x0) * ratio, s.y1),
                )
            } else {
                Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(ratio, 1.0))
            };
            let right_rect = Rect::from_min_max(Pos2::new(sx, img_rect.min.y), img_rect.max);
            let right_uv = Rect::from_min_max(Pos2::new(ratio, 0.0), Pos2::new(1.0, 1.0));

            painter.image(orig.id(), left_rect, left_uv, Color32::WHITE);
            painter.image(proc_tex.id(), right_rect, right_uv, Color32::WHITE);

            // Crisp white/glass divider line + sleek center grip handle
            painter.line_segment(
                [Pos2::new(sx, img_rect.top()), Pos2::new(sx, img_rect.bottom())],
                Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 215)),
            );
            let handle_center = Pos2::new(sx, img_rect.center().y);
            painter.circle_filled(handle_center, 15.0, Color32::from_rgba_unmultiplied(18, 20, 26, 218));
            painter.circle_stroke(
                handle_center,
                15.0,
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 195)),
            );
            painter.text(
                handle_center,
                Align2::CENTER_CENTER,
                "◀ ▶",
                FontId::proportional(9.0),
                Color32::WHITE,
            );

            draw_hud_pill(
                &painter,
                img_rect.left_top() + Vec2::new(12.0, 12.0),
                state.tr("canvas.before_badge"),
                Color32::from_rgb(225, 228, 234),
            );
            let after_lbl = state.tr("canvas.after_badge");
            draw_hud_pill(
                &painter,
                Pos2::new((img_rect.right() - 88.0).max(sx + 10.0), img_rect.top() + 12.0),
                after_lbl,
                accent,
            );
        } else {
            painter.image(proc_tex.id(), img_rect, full_uv, Color32::WHITE);
        }
    } else {
        painter.image(proc_tex.id(), img_rect, full_uv, Color32::WHITE);
    }

    // Optional Vintage Bokeh focus crosshair & sharp-zone ellipse
    if !state.crop_mode
        && !hold_before
        && state.media_mode == MediaMode::Photo
        && state.recipe.vintage_bokeh.active
        && state.show_focus_overlay
    {
        let bk = &state.recipe.vintage_bokeh;
        let fx_pos = Pos2::new(
            img_rect.left() + img_rect.width() * bk.focus_x.clamp(0.0, 1.0),
            img_rect.top() + img_rect.height() * bk.focus_y.clamp(0.0, 1.0),
        );
        let cyan = Color32::from_rgb(56, 182, 255);
        let overlay_accent = Color32::from_rgba_unmultiplied(cyan.r(), cyan.g(), cyan.b(), 205);
        let ring_accent = Color32::from_rgba_unmultiplied(cyan.r(), cyan.g(), cyan.b(), 130);

        painter.line_segment(
            [fx_pos - Vec2::new(11.0, 0.0), fx_pos + Vec2::new(11.0, 0.0)],
            Stroke::new(1.4_f32, overlay_accent),
        );
        painter.line_segment(
            [fx_pos - Vec2::new(0.0, 11.0), fx_pos + Vec2::new(0.0, 11.0)],
            Stroke::new(1.4_f32, overlay_accent),
        );
        painter.circle_stroke(fx_pos, 4.0, Stroke::new(1.3_f32, overlay_accent));

        if bk.depth_source != DepthSource::ExternalMap || depth_map.is_none() {
            let aspect = img_rect.width() / img_rect.height().max(1.0);
            let norm = (0.5 * aspect).hypot(0.5);
            let r_norm = bk.focus_radius.clamp(0.02, 0.85) * norm;
            let za_sqrt = bk.zone_aspect.clamp(0.3, 3.0).sqrt();
            let rx_px = (r_norm * za_sqrt / aspect.max(0.1)) * img_rect.width();
            let ry_px = (r_norm / za_sqrt) * img_rect.height();
            let ang = bk.zone_angle_deg.clamp(-90.0, 90.0).to_radians();
            let (sa, ca) = ang.sin_cos();

            let segs = 48;
            for i in (0..segs).step_by(2) {
                let t0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
                let t1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
                let pt = |t: f32| {
                    let lx = t.cos() * rx_px;
                    let ly = t.sin() * ry_px;
                    Pos2::new(fx_pos.x + lx * ca - ly * sa, fx_pos.y + lx * sa + ly * ca)
                };
                painter.line_segment([pt(t0), pt(t1)], Stroke::new(1.1_f32, ring_accent));
            }
        }
    }

    // Interactive Drag-Box Crop Overlay
    if state.crop_mode {
        draw_crop_overlay(ui, &painter, state, img_rect, &response);
    }

    // Floating bottom-left film & telemetry HUD pill
    let stock_name = state.active_film_display_name();
    let format_mm = state.recipe.runtime.camera.film_format_mm;
    let dims_txt = state
        .effective_rotated_dims()
        .map(|(rw, rh)| format!("{rw}×{rh}"))
        .unwrap_or_default();
    let rot_suffix = if state.recipe.rotation.is_identity() {
        String::new()
    } else {
        format!(" · {}°", state.recipe.rotation.degrees_cw())
    };
    let mm_str = format!("{format_mm:.1}");
    let hud = if state.media_mode == MediaMode::Video {
        if state.video.preview_busy {
            state.tr("canvas.video_rendering").to_string()
        } else {
            let total = state
                .video
                .total_frames()
                .map(|n| n.to_string())
                .unwrap_or_else(|| "?".to_string());
            let shown_frame = state.video.last_preview_frame.unwrap_or(state.video.frame);
            let frame = (shown_frame + 1).to_string();
            let mut text = state.tr_fmt(
                "canvas.video_hud",
                &[("frame", &frame), ("total", &total), ("stock", &stock_name)],
            );
            text.push_str(&rot_suffix);
            if let Some(ms) = state.video.last_preview_ms {
                text.push_str(&format!(" · {ms} ms"));
            }
            text
        }
    } else if state.preview_rendering {
        state.tr_fmt(
            "canvas.rendering_hud",
            &[("stock", &stock_name), ("mm", &mm_str)],
        )
    } else {
        let ms = state
            .last_render_ms
            .map(|m| format!(" · {m} ms"))
            .unwrap_or_default();
        format!(
            "{stock_name}  ·  {format_mm:.1} mm  ·  {dims_txt}{rot_suffix}  ·  {}{ms}",
            state.recipe.export.output_color_space.display_name()
        )
    };
    draw_hud_pill(
        &painter,
        Pos2::new(safe_rect.left() + 12.0, safe_rect.bottom() - 32.0),
        &hud,
        if (state.media_mode == MediaMode::Video && state.video.preview_busy)
            || state.preview_rendering
        {
            accent
        } else {
            theme.c_text()
        },
    );

    Some(img_rect)
}

fn draw_crop_overlay(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    state: &mut StudioAppState,
    img_rect: Rect,
    canvas_resp: &egui::Response,
) {
    let theme = state.theme.clone();
    let lang = state.lang();
    let emerald = Color32::from_rgb(46, 204, 158);
    let mut s = state.crop_draft.sanitized();
    let img_w = img_rect.width().max(1.0);
    let img_h = img_rect.height().max(1.0);
    let (eff_w, eff_h) = state.effective_rotated_dims().unwrap_or((img_w as u32, img_h as u32));
    let target_ar = s.aspect.target_ratio(s.orientation, eff_w, eff_h);

    let box_rect = Rect::from_min_max(
        Pos2::new(img_rect.left() + s.x0 * img_w, img_rect.top() + s.y0 * img_h),
        Pos2::new(img_rect.left() + s.x1 * img_w, img_rect.top() + s.y1 * img_h),
    );

    let hit_radius = 12.0_f32;
    let classify_hit = |p: Pos2| -> CropDragKind {
        let near = |a: f32, b: f32| (a - b).abs() <= hit_radius;
        let l = near(p.x, box_rect.left());
        let r = near(p.x, box_rect.right());
        let t = near(p.y, box_rect.top());
        let b = near(p.y, box_rect.bottom());
        if t && l { return CropDragKind::ResizeNW; }
        if t && r { return CropDragKind::ResizeNE; }
        if b && r { return CropDragKind::ResizeSE; }
        if b && l { return CropDragKind::ResizeSW; }
        if t && p.x > box_rect.left() && p.x < box_rect.right() { return CropDragKind::ResizeN; }
        if b && p.x > box_rect.left() && p.x < box_rect.right() { return CropDragKind::ResizeS; }
        if l && p.y > box_rect.top() && p.y < box_rect.bottom() { return CropDragKind::ResizeW; }
        if r && p.y > box_rect.top() && p.y < box_rect.bottom() { return CropDragKind::ResizeE; }
        if box_rect.contains(p) { return CropDragKind::Move; }
        if img_rect.contains(p) { return CropDragKind::NewBox; }
        CropDragKind::None
    };

    if let Some(hover) = ui.input(|i| i.pointer.hover_pos()) {
        let kind = if state.crop_drag != CropDragKind::None {
            state.crop_drag
        } else {
            classify_hit(hover)
        };
        let cursor = match kind {
            CropDragKind::ResizeNW | CropDragKind::ResizeSE => CursorIcon::ResizeNwSe,
            CropDragKind::ResizeNE | CropDragKind::ResizeSW => CursorIcon::ResizeNeSw,
            CropDragKind::ResizeN | CropDragKind::ResizeS => CursorIcon::ResizeVertical,
            CropDragKind::ResizeE | CropDragKind::ResizeW => CursorIcon::ResizeHorizontal,
            CropDragKind::Move => CursorIcon::Grab,
            CropDragKind::NewBox => CursorIcon::Crosshair,
            CropDragKind::None => CursorIcon::Default,
        };
        ui.ctx().set_cursor_icon(cursor);
    }

    if canvas_resp.drag_started() {
        if let Some(pos) = canvas_resp.interact_pointer_pos() {
            let kind = classify_hit(pos);
            state.crop_drag = kind;
            let u = ((pos.x - img_rect.left()) / img_w).clamp(0.0, 1.0);
            let v = ((pos.y - img_rect.top()) / img_h).clamp(0.0, 1.0);
            state.crop_drag_anchor = [u, v];
            state.crop_drag_start_box = [s.x0, s.y0, s.x1, s.y1];
        }
    }
    if canvas_resp.drag_stopped() {
        state.crop_drag = CropDragKind::None;
    }

    if state.crop_drag != CropDragKind::None && canvas_resp.dragged() {
        if let Some(pos) = canvas_resp.interact_pointer_pos() {
            let u = ((pos.x - img_rect.left()) / img_w).clamp(0.0, 1.0);
            let v = ((pos.y - img_rect.top()) / img_h).clamp(0.0, 1.0);
            let [ax, ay] = state.crop_drag_anchor;
            let [mut bx0, mut by0, mut bx1, mut by1] = state.crop_drag_start_box;
            let img_ar = eff_w.max(1) as f32 / eff_h.max(1) as f32;

            match state.crop_drag {
                CropDragKind::Move => {
                    let bw = bx1 - bx0;
                    let bh = by1 - by0;
                    let dx = u - ax;
                    let dy = v - ay;
                    bx0 = (bx0 + dx).clamp(0.0, 1.0 - bw);
                    by0 = (by0 + dy).clamp(0.0, 1.0 - bh);
                    bx1 = bx0 + bw;
                    by1 = by0 + bh;
                }
                CropDragKind::NewBox => {
                    let mut x0 = ax.min(u);
                    let mut x1 = ax.max(u);
                    let mut y0 = ay.min(v);
                    let mut y1 = ay.max(v);
                    if let Some(tar) = target_ar {
                        let norm_ratio = tar as f32 / img_ar;
                        let w = (x1 - x0).max(0.04);
                        let h = (w / norm_ratio).clamp(0.04, 1.0);
                        let eff_w_n = (h * norm_ratio).clamp(0.04, 1.0);
                        if u >= ax { x1 = (x0 + eff_w_n).min(1.0); } else { x0 = (x1 - eff_w_n).max(0.0); }
                        if v >= ay { y1 = (y0 + h).min(1.0); } else { y0 = (y1 - h).max(0.0); }
                    }
                    bx0 = x0;
                    by0 = y0;
                    bx1 = x1;
                    by1 = y1;
                }
                kind => {
                    let min_s = 0.04_f32;
                    match kind {
                        CropDragKind::ResizeNW => { bx0 = u.min(bx1 - min_s); by0 = v.min(by1 - min_s); }
                        CropDragKind::ResizeN => { by0 = v.min(by1 - min_s); }
                        CropDragKind::ResizeNE => { bx1 = u.max(bx0 + min_s); by0 = v.min(by1 - min_s); }
                        CropDragKind::ResizeE => { bx1 = u.max(bx0 + min_s); }
                        CropDragKind::ResizeSE => { bx1 = u.max(bx0 + min_s); by1 = v.max(by0 + min_s); }
                        CropDragKind::ResizeS => { by1 = v.max(by0 + min_s); }
                        CropDragKind::ResizeSW => { bx0 = u.min(bx1 - min_s); by1 = v.max(by0 + min_s); }
                        CropDragKind::ResizeW => { bx0 = u.min(bx1 - min_s); }
                        _ => {}
                    }
                    if let Some(tar) = target_ar {
                        let norm_ratio = tar as f32 / img_ar;
                        let w = (bx1 - bx0).max(min_s);
                        let h = (w / norm_ratio).clamp(min_s, 1.0);
                        let w_clamped = (h * norm_ratio).clamp(min_s, 1.0);
                        if matches!(kind, CropDragKind::ResizeNW | CropDragKind::ResizeSW | CropDragKind::ResizeW) {
                            bx0 = (bx1 - w_clamped).max(0.0);
                        } else {
                            bx1 = (bx0 + w_clamped).min(1.0);
                        }
                        if matches!(kind, CropDragKind::ResizeNW | CropDragKind::ResizeNE | CropDragKind::ResizeN) {
                            by0 = (by1 - h).max(0.0);
                        } else {
                            by1 = (by0 + h).min(1.0);
                        }
                    }
                }
            }
            s.x0 = bx0;
            s.y0 = by0;
            s.x1 = bx1;
            s.y1 = by1;
            s.active = true;
            state.crop_draft = s.sanitized();
            s = state.crop_draft;
        }
    }

    // Recalculate box_rect after any drag
    let box_rect = Rect::from_min_max(
        Pos2::new(img_rect.left() + s.x0 * img_w, img_rect.top() + s.y0 * img_h),
        Pos2::new(img_rect.left() + s.x1 * img_w, img_rect.top() + s.y1 * img_h),
    );

    // Darkened outer mask (4 strips around box_rect)
    let mask = Color32::from_rgba_unmultiplied(8, 9, 12, 168);
    if box_rect.top() > img_rect.top() {
        painter.rect_filled(Rect::from_min_max(img_rect.min, Pos2::new(img_rect.right(), box_rect.top())), 0.0, mask);
    }
    if box_rect.bottom() < img_rect.bottom() {
        painter.rect_filled(Rect::from_min_max(Pos2::new(img_rect.left(), box_rect.bottom()), img_rect.max), 0.0, mask);
    }
    if box_rect.left() > img_rect.left() {
        painter.rect_filled(Rect::from_min_max(Pos2::new(img_rect.left(), box_rect.top()), Pos2::new(box_rect.left(), box_rect.bottom())), 0.0, mask);
    }
    if box_rect.right() < img_rect.right() {
        painter.rect_filled(Rect::from_min_max(Pos2::new(box_rect.right(), box_rect.top()), Pos2::new(img_rect.right(), box_rect.bottom())), 0.0, mask);
    }

    // Rule-of-thirds 3×3 grid inside box
    let grid_col = Color32::from_rgba_unmultiplied(255, 255, 255, 95);
    for t in [1.0 / 3.0_f32, 2.0 / 3.0_f32] {
        let gx = box_rect.left() + box_rect.width() * t;
        let gy = box_rect.top() + box_rect.height() * t;
        painter.line_segment([Pos2::new(gx, box_rect.top()), Pos2::new(gx, box_rect.bottom())], Stroke::new(0.8_f32, grid_col));
        painter.line_segment([Pos2::new(box_rect.left(), gy), Pos2::new(box_rect.right(), gy)], Stroke::new(0.8_f32, grid_col));
    }

    // Crisp outer border & 8 corner/edge handles
    painter.rect_stroke(box_rect, 0.0, Stroke::new(1.8_f32, emerald), egui::StrokeKind::Inside);
    let handles = [
        box_rect.left_top(),
        Pos2::new(box_rect.center().x, box_rect.top()),
        box_rect.right_top(),
        Pos2::new(box_rect.right(), box_rect.center().y),
        box_rect.right_bottom(),
        Pos2::new(box_rect.center().x, box_rect.bottom()),
        box_rect.left_bottom(),
        Pos2::new(box_rect.left(), box_rect.center().y),
    ];
    for h in handles {
        let hr = Rect::from_center_size(h, Vec2::new(9.0, 9.0));
        painter.rect_filled(hr, CornerRadius::same(2), Color32::WHITE);
        painter.rect_stroke(hr, CornerRadius::same(2), Stroke::new(1.2_f32, emerald), egui::StrokeKind::Inside);
    }

    // Floating mini action bar below crop box (`Übernehmen | Zurücksetzen | Abbrechen`)
    let cw = ((s.x1 - s.x0) * eff_w as f32).round().max(1.0) as u32;
    let ch = ((s.y1 - s.y0) * eff_h as f32).round().max(1.0) as u32;
    let bar_pos = Pos2::new(
        (box_rect.center().x - 140.0).clamp(img_rect.left(), (img_rect.right() - 280.0).max(img_rect.left())),
        (box_rect.bottom() + 10.0).min(img_rect.bottom() - 36.0).max(img_rect.top() + 8.0),
    );
    let bar_rect = Rect::from_min_size(bar_pos, Vec2::new(280.0, 32.0));
    painter.rect_filled(bar_rect, CornerRadius::same(8), Color32::from_rgba_unmultiplied(18, 20, 26, 232));
    painter.rect_stroke(bar_rect, CornerRadius::same(8), Stroke::new(1.0_f32, theme.c_glass_border()), egui::StrokeKind::Inside);

    ui.allocate_ui_at_rect(bar_rect.shrink2(Vec2::new(6.0, 4.0)), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(5.0, 0.0);
            ui.label(egui::RichText::new(format!("{cw}×{ch}")).monospace().small().color(theme.c_muted()));
            if ui.add(egui::Button::new(egui::RichText::new(tr(lang, "crop.apply")).color(Color32::from_rgb(16, 18, 22))).fill(emerald)).clicked() {
                state.apply_crop_draft();
            }
            if ui.small_button(tr(lang, "crop.reset")).clicked() {
                state.reset_crop();
            }
            if ui.small_button(tr(lang, "app.cancel")).clicked() {
                state.cancel_crop_mode();
            }
        });
    });
}

fn draw_video_waiting(painter: &egui::Painter, rect: Rect, state: &StudioAppState) {
    let theme = &state.theme;
    let text = if state.video.loading {
        state.tr("video.loading")
    } else {
        state.tr("canvas.video_waiting")
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(14.0),
        if state.video.loading {
            theme.c_accent()
        } else {
            theme.c_muted()
        },
    );
}

fn draw_empty_welcome(painter: &egui::Painter, rect: Rect, state: &StudioAppState) {
    let theme = &state.theme;
    let center = rect.center();
    let card_w = (rect.width() - 32.0).clamp(260.0, 540.0);
    let card_h = (rect.height() - 32.0).clamp(220.0, 300.0);
    let card = Rect::from_center_size(center, Vec2::new(card_w, card_h));
    let scale = (card_w / 540.0).clamp(0.68, 1.0);
    let r = CornerRadius::same(16);

    painter.rect_filled(card, r, theme.c_panel_surface());
    painter.rect_stroke(
        card,
        r,
        Stroke::new(1.0_f32, theme.c_glass_border()),
        egui::StrokeKind::Inside,
    );

    let logo_w = (card_w - 44.0).clamp(210.0, 420.0);
    let logo_h = (122.0 * scale).clamp(84.0, 122.0);
    let logo_well = Rect::from_center_size(
        center - Vec2::new(0.0, card_h * 0.18),
        Vec2::new(logo_w, logo_h),
    );
    painter.rect_filled(logo_well, CornerRadius::same(10), Color32::from_rgba_unmultiplied(12, 14, 18, 190));
    painter.rect_stroke(
        logo_well,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, theme.c_glass_border()),
        egui::StrokeKind::Inside,
    );
    painter.text(
        logo_well.center(),
        Align2::CENTER_CENTER,
        ASCII_LOGO_HERO,
        FontId::monospace((12.2 * scale).max(8.5)),
        theme.c_accent(),
    );

    painter.text(
        center + Vec2::new(0.0, card_h * 0.11),
        Align2::CENTER_CENTER,
        "L A T E R N A   M A G I C A",
        FontId::proportional((20.0 * scale).max(14.0)),
        theme.c_text(),
    );
    painter.text(
        center + Vec2::new(0.0, card_h * 0.20),
        Align2::CENTER_CENTER,
        state.tr("canvas.welcome_tagline"),
        FontId::proportional((12.5 * scale).max(10.0)),
        theme.c_muted(),
    );
    painter.text(
        center + Vec2::new(0.0, card_h * 0.30),
        Align2::CENTER_CENTER,
        state.tr("canvas.welcome_drop"),
        FontId::proportional((12.8 * scale).max(10.0)),
        theme.c_text(),
    );
    painter.text(
        center + Vec2::new(0.0, card_h * 0.39),
        Align2::CENTER_CENTER,
        state.tr("canvas.welcome_features"),
        FontId::proportional((11.2 * scale).max(9.5)),
        theme.c_muted(),
    );
}

fn draw_hud_pill(painter: &egui::Painter, pos: Pos2, label: &str, text_color: Color32) {
    let font = FontId::proportional(11.2);
    let galley = painter.layout_no_wrap(label.to_string(), font.clone(), text_color);
    let badge_rect = Rect::from_min_size(pos, Vec2::new((galley.size().x + 20.0).max(60.0), 23.0));
    painter.rect_filled(
        badge_rect,
        CornerRadius::same(7),
        Color32::from_rgba_unmultiplied(14, 16, 22, 198),
    );
    painter.rect_stroke(
        badge_rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(badge_rect.center().x - galley.size().x * 0.5, badge_rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
}
