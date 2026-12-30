use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use spektrafilm_studio::tr;

use crate::components::{pill_button, pill_button_enabled};
use crate::state::StudioAppState;

/// Actions emitted by the interactive video timeline and transport bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoTransportAction {
    None,
    TogglePlayback,
    StepFrame(i64),
    JumpFrame(u64),
    ScrubToFrame(u64),
    SetTrimIn,
    SetTrimOut,
}

/// Render the video timeline track (with trim bounds and playhead) plus playback/trim controls.
///
/// Uses direct `pill_button` / `pill_button_enabled` widgets inside `ui.horizontal_wrapped`
/// so controls wrap cleanly at narrow window widths without overflowing.
pub fn show_transport_bar(
    ui: &mut Ui,
    state: &StudioAppState,
    playing: bool,
    loop_enabled: &mut bool,
) -> VideoTransportAction {
    let theme = &state.theme;
    let lang = state.lang();
    let has_clip = state.video.info.is_some() && state.video.path.is_some() && !state.video.loading;
    let mut action = VideoTransportAction::None;

    // 1. Custom-painted 34 px timeline track with trim region and playhead.
    if let Some(total) = state.video.total_frames().filter(|n| *n > 0) {
        let last = total.saturating_sub(1);
        let width = ui.available_width().max(80.0);
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let corner = CornerRadius::same(6);
        painter.rect_filled(rect, corner, theme.c_recessed());
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(1.0_f32, theme.c_border()),
            StrokeKind::Inside,
        );

        let pad = 10.0;
        let track = Rect::from_min_max(
            Pos2::new(rect.left() + pad, rect.center().y - 3.0),
            Pos2::new(rect.right() - pad, rect.center().y + 3.0),
        );
        painter.rect_filled(track, CornerRadius::same(3), theme.c_canvas());

        let x_frac = |frac: f32| track.left() + frac.clamp(0.0, 1.0) * track.width();
        let (trim_in, trim_out) = state.video.clamped_trim();
        let total_f = total.max(1) as f32;
        let out_frame = trim_out.unwrap_or(total).min(total);
        let sel_left = x_frac(trim_in as f32 / total_f);
        let sel_right = x_frac(out_frame as f32 / total_f);
        let sel_rect = Rect::from_min_max(
            Pos2::new(sel_left, track.top() - 2.0),
            Pos2::new(sel_right.max(sel_left + 1.0), track.bottom() + 2.0),
        );
        painter.rect_filled(
            sel_rect,
            CornerRadius::same(3),
            theme.c_accent().gamma_multiply(0.55),
        );
        painter.line_segment(
            [
                Pos2::new(sel_left, rect.top() + 6.0),
                Pos2::new(sel_left, rect.bottom() - 6.0),
            ],
            Stroke::new(2.0_f32, theme.c_accent()),
        );
        painter.line_segment(
            [
                Pos2::new(sel_right, rect.top() + 6.0),
                Pos2::new(sel_right, rect.bottom() - 6.0),
            ],
            Stroke::new(2.0_f32, theme.c_accent()),
        );

        let frame = state.video.frame.min(last);
        let playhead_x = x_frac((frame as f32 + 0.5) / total_f);
        painter.line_segment(
            [
                Pos2::new(playhead_x, rect.top() + 3.0),
                Pos2::new(playhead_x, rect.bottom() - 3.0),
            ],
            Stroke::new(2.0_f32, Color32::WHITE),
        );
        painter.circle_filled(
            Pos2::new(playhead_x, rect.top() + 5.0),
            4.0,
            theme.c_accent(),
        );

        if (response.clicked() || response.dragged()) && has_clip {
            if let Some(pos) = response.interact_pointer_pos() {
                let frac = ((pos.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
                let new_frame = ((frac * total_f).floor() as u64).min(last);
                if playing || new_frame != state.video.frame {
                    action = VideoTransportAction::ScrubToFrame(new_frame);
                }
            }
        }
    } else {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width().max(80.0), 34.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::same(6), theme.c_recessed());
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            tr(lang, "video.no_clip"),
            FontId::proportional(11.5),
            theme.c_muted(),
        );
    }

    ui.add_space(4.0);

    // 2. Wrap-safe transport controls row.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        let frame = state.video.frame;
        if pill_button_enabled(ui, theme, "|<", false, has_clip && frame > 0)
            .on_hover_text("Start")
            .clicked()
        {
            action = VideoTransportAction::JumpFrame(0);
        }
        if pill_button_enabled(ui, theme, "<", false, has_clip && frame > 0)
            .on_hover_text("−1 Frame (←)")
            .clicked()
        {
            action = VideoTransportAction::StepFrame(-1);
        }
        let play_label = if playing {
            tr(lang, "video.pause_btn")
        } else {
            tr(lang, "video.play_btn")
        };
        let can_play = has_clip && !state.video.exporting;
        if pill_button_enabled(ui, theme, play_label, playing, can_play)
            .on_hover_text("Space")
            .clicked()
        {
            action = VideoTransportAction::TogglePlayback;
        }
        let last = state.video.last_source_frame().unwrap_or(frame);
        if pill_button_enabled(ui, theme, ">", false, has_clip && frame < last)
            .on_hover_text("+1 Frame (→)")
            .clicked()
        {
            action = VideoTransportAction::StepFrame(1);
        }
        if pill_button_enabled(ui, theme, ">|", false, has_clip && frame < last)
            .on_hover_text("End")
            .clicked()
        {
            action = VideoTransportAction::JumpFrame(last);
        }
        if pill_button_enabled(ui, theme, tr(lang, "video.set_in"), false, has_clip)
            .on_hover_text("I")
            .clicked()
        {
            action = VideoTransportAction::SetTrimIn;
        }
        if pill_button_enabled(ui, theme, tr(lang, "video.set_out"), false, has_clip)
            .on_hover_text("O")
            .clicked()
        {
            action = VideoTransportAction::SetTrimOut;
        }
        ui.checkbox(loop_enabled, tr(lang, "video.loop_btn"));
        if let Some(total) = state.video.total_frames() {
            let txt = tr(lang, "video.frame_label")
                .replace("{frame}", &(frame.min(total.saturating_sub(1)) + 1).to_string())
                .replace("{total}", &total.to_string());
            ui.label(
                RichText::new(txt)
                    .small()
                    .monospace()
                    .color(theme.c_muted()),
            );
        }
    });

    let _ = pill_button;
    action
}
