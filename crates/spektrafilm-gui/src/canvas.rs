use egui::{Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};
use spektrafilm_studio::{DepthMapBuf, DepthSource};

use crate::components::ASCII_LOGO_HERO;
use crate::histogram::PreviewHistogram;
use crate::state::{CompareMode, MediaMode, StudioAppState};

/// Render the central darkroom preview canvas with cursor-anchored zoom, latched Split-Wipe handle,
/// Spacebar Original hold, Vintage Bokeh focus-point picking & overlay, live RGB histogram, and HUD.
/// `safe_insets` (`[left, top, right, bottom]`) reserves breathing room for floating semi-transparent
/// glass toolbars/panels when computing the default `Fit` framing, while allowing zoomed/panned photos
/// to glide seamlessly behind the translucent UI!
pub fn show_canvas(
    ui: &mut egui::Ui,
    state: &mut StudioAppState,
    processed_tex: Option<&TextureHandle>,
    original_tex: Option<&TextureHandle>,
    histogram: Option<&PreviewHistogram>,
    depth_map: Option<&DepthMapBuf>,
    safe_insets: [f32; 4],
) {
    let available = ui.available_rect_before_wrap();
    let (rect, response) = ui.allocate_exact_size(available.size(), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let theme = state.theme.clone();

    painter.rect_filled(rect, 0.0, theme.c_canvas());

    // Safe unobstructed viewport rect for initial Fit framing, empty welcome card & HUD overlays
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
        return;
    };

    let tex_size = proc_tex.size_vec2();
    let pad = 28.0;
    let fit_scale = ((safe_rect.width() - pad * 2.0).max(80.0) / tex_size.x.max(1.0))
        .min((safe_rect.height() - pad * 2.0).max(80.0) / tex_size.y.max(1.0))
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
                let img_center = safe_rect.center() + Vec2::new(state.pan[0], state.pan[1]);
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
    let center = safe_rect.center() + Vec2::new(state.pan[0], state.pan[1]);
    let img_rect = Rect::from_center_size(center, display_size);

    // Interactive Vintage Bokeh focus-point picking (Focus-Pick button or Shift+Click)
    let shift_held = ui.input(|i| i.modifiers.shift);
    let can_pick_focus = state.recipe.vintage_bokeh.active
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

    // Toggleable tactile print-card shadow & hairline frame around photograph
    let frame_rect = img_rect.expand(1.5);
    if theme.canvas_card_shadow {
        let is_framed = state.recipe.paper_frame.active;
        let offset = if is_framed { Vec2::new(6.0, 12.0) } else { Vec2::new(2.0, 6.0) };
        let alpha = if is_framed { 115 } else { 95 };
        painter.rect_filled(
            frame_rect.expand(if is_framed { 5.0 } else { 2.0 }).translate(offset),
            CornerRadius::same(if is_framed { 6 } else { 4 }),
            Color32::from_black_alpha(alpha / 2),
        );
        painter.rect_filled(
            frame_rect.translate(offset * 0.55),
            CornerRadius::same(3),
            Color32::from_black_alpha(alpha),
        );
    }
    painter.rect_stroke(
        frame_rect,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
        egui::StrokeKind::Outside,
    );

    let hold_before =
        state.media_mode == MediaMode::Photo && ui.input(|i| i.key_down(egui::Key::Space));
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
    } else if state.media_mode == MediaMode::Photo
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

            draw_hud_pill(
                &painter,
                img_rect.left_top() + Vec2::new(12.0, 12.0),
                state.tr("canvas.original_badge"),
                theme.c_muted(),
            );
            let analog_lbl = state.tr("canvas.analog_badge");
            draw_hud_pill(
                &painter,
                Pos2::new((img_rect.right() - 100.0).max(sx + 10.0), img_rect.top() + 12.0),
                analog_lbl,
                accent,
            );
        } else {
            painter.image(proc_tex.id(), img_rect, full_uv, Color32::WHITE);
        }
    } else {
        painter.image(proc_tex.id(), img_rect, full_uv, Color32::WHITE);
    }

    // Optional Vintage Bokeh focus-point crosshair & sharp-zone ring overlay (never baked into export)
    if !hold_before
        && state.media_mode == MediaMode::Photo
        && state.recipe.vintage_bokeh.active
        && state.show_focus_overlay
    {
        let bk = &state.recipe.vintage_bokeh;
        let fx_pos = Pos2::new(
            img_rect.left() + img_rect.width() * bk.focus_x.clamp(0.0, 1.0),
            img_rect.top() + img_rect.height() * bk.focus_y.clamp(0.0, 1.0),
        );
        let overlay_accent = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 200);
        let ring_accent = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 125);

        // Crosshair
        painter.line_segment(
            [fx_pos - Vec2::new(11.0, 0.0), fx_pos + Vec2::new(11.0, 0.0)],
            Stroke::new(1.5_f32, overlay_accent),
        );
        painter.line_segment(
            [fx_pos - Vec2::new(0.0, 11.0), fx_pos + Vec2::new(0.0, 11.0)],
            Stroke::new(1.5_f32, overlay_accent),
        );
        painter.circle_stroke(fx_pos, 4.0, Stroke::new(1.4_f32, overlay_accent));

        // Dashed sharp-zone ellipse for RadialZone / AutoAi (or fallback when no depth map loaded)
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

    // Optional live RGB/Luma histogram overlay in top-right corner of safe area
    if state.show_histogram && safe_rect.width() >= 240.0 {
        if let Some(hist) = histogram {
            let hist_rect = Rect::from_min_size(
                Pos2::new(safe_rect.right() - 208.0, safe_rect.top() + 10.0),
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
        .map(|(w, h)| {
            let (rw, rh) = state.recipe.rotation.rotated_dimensions(w, h);
            format!("{rw}×{rh}")
        })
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
        Pos2::new(safe_rect.left() + 14.0, safe_rect.bottom() - 32.0),
        &hud,
        if state.media_mode == MediaMode::Video {
            if state.video.preview_busy {
                accent
            } else {
                theme.c_text()
            }
        } else if state.preview_rendering {
            accent
        } else {
            theme.c_text()
        },
    );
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
    let card_w = (rect.width() - 32.0).clamp(260.0, 560.0);
    let card_h = (rect.height() - 32.0).clamp(220.0, 310.0);
    let card = Rect::from_center_size(center, Vec2::new(card_w, card_h));
    let scale = (card_w / 560.0).clamp(0.68, 1.0);
    let r = CornerRadius::same(16);

    if theme.tactile_shadows {
        painter.rect_filled(
            card.translate(Vec2::new(6.0, 10.0)),
            r,
            Color32::from_black_alpha(125),
        );
        painter.rect_filled(
            card.translate(Vec2::new(-1.5, -1.5)),
            r,
            Color32::from_rgba_unmultiplied(255, 255, 255, 12),
        );
    }
    painter.rect_filled(card, r, theme.c_card());
    painter.rect_stroke(
        card,
        r,
        Stroke::new(1.1_f32, theme.c_border()),
        egui::StrokeKind::Inside,
    );

    // Recessed instrument well for the handcrafted ASCII Laterna Magica lantern logo
    let logo_w = (card_w - 44.0).clamp(210.0, 430.0);
    let logo_h = (128.0 * scale).clamp(88.0, 128.0);
    let logo_well = Rect::from_center_size(
        center - Vec2::new(0.0, card_h * 0.18),
        Vec2::new(logo_w, logo_h),
    );
    painter.rect_filled(logo_well, CornerRadius::same(10), theme.c_recessed());
    painter.rect_stroke(
        logo_well,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, theme.c_border()),
        egui::StrokeKind::Inside,
    );
    painter.text(
        logo_well.center(),
        Align2::CENTER_CENTER,
        ASCII_LOGO_HERO,
        FontId::monospace((12.5 * scale).max(8.5)),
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
