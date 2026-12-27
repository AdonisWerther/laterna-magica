use std::ops::RangeInclusive;

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    Sense, Stroke, Ui, Vec2,
};

use spektrafilm_studio::tr_fmt;

use crate::theme::StudioThemeConfig;

/// Handcrafted ASCII lantern-projector emblem for the Laterna Magica hero canvas & About dialog.
pub const ASCII_LOGO_HERO: &str = "\
        .---.\n\
       |=====|\n\
     .-'-----'-.      .  ·  .\n\
    |  LATERNA  |====(o)──────> [ ░▒▓ ]\n\
    |  MAGICA   |====( )──────> [ ▓▒░ ]\n\
     '-._____.-'      '  ·  '\n\
       /|   |\\";

/// Compact ASCII lantern mark for top toolbar / headers.
pub const ASCII_LOGO_COMPACT: &str = "[=|=(o)>]";

/// Engraved tactile horizontal hardware groove divider (1px dark + 1px subtle specular lip).
pub fn engraved_divider(ui: &mut Ui) {
    let w = ui.available_width().max(8.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 4.0), Sense::hover());
    let p = ui.painter();
    let y = rect.center().y;
    p.line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
        Stroke::new(1.0_f32, Color32::from_black_alpha(115)),
    );
    p.line_segment(
        [Pos2::new(rect.left(), y + 1.0), Pos2::new(rect.right(), y + 1.0)],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 14)),
    );
}

/// Tactile Analog Hardware card container with toggleable soft dual drop-shadow + top-left bevel,
/// generous calm spacing, and an engraved header groove.
pub fn section_card(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    title: &str,
    subtitle: Option<&str>,
    add_contents: impl FnOnce(&mut Ui),
) {
    let r = theme.corner_radius.saturating_add(3);
    let shadow = if theme.tactile_shadows {
        egui::epaint::Shadow {
            offset: [3, 4],
            blur: 11,
            spread: 0,
            color: Color32::from_black_alpha(110),
        }
    } else {
        egui::epaint::Shadow::NONE
    };

    // Reserve margin on the right for tactile drop-shadow, frame stroke (2 px), & scrollbar clearance
    let outer_w = (ui.available_width() - 6.0).max(150.0);
    let inner_w = (outer_w - 30.0).max(110.0);

    let resp = Frame::new()
        .fill(theme.c_card_surface())
        .stroke(Stroke::new(1.0_f32, theme.c_glass_border()))
        .corner_radius(CornerRadius::same(r))
        .shadow(shadow)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_max_width(inner_w);
            ui.set_width(inner_w);
            ui.label(
                RichText::new(title)
                    .strong()
                    .size(13.2)
                    .color(theme.c_text()),
            );
            if let Some(sub) = subtitle {
                ui.label(RichText::new(sub).small().color(theme.c_muted()));
            }
            ui.add_space(3.0);
            engraved_divider(ui);
            ui.add_space(5.0);
            add_contents(ui);
        });

    // Subtle top-left specular light-bevel arc simulating machined analog chassis / smoked glass lighting
    if theme.tactile_shadows || theme.glass_ui {
        let card_rect = resp.response.rect;
        let p = ui.painter();
        let inset = (r as f32).min(card_rect.width() * 0.25);
        p.line_segment(
            [
                Pos2::new(card_rect.left() + inset, card_rect.top() + 1.0),
                Pos2::new(card_rect.right() - inset, card_rect.top() + 1.0),
            ],
            Stroke::new(1.0_f32, theme.c_bevel_light()),
        );
    }

    ui.add_space(9.0);
}

/// Custom-painted recessed analog groove slider with glowing active bar and tactile machined
/// circular knob (top-left light point + soft cast shadow when `tactile_shadows` is enabled).
#[allow(clippy::too_many_arguments)]
pub fn studio_slider_f32(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    label: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    default_val: f32,
    decimals: usize,
    unit: &str,
    tooltip: &str,
) -> bool {
    let mut changed = false;
    let is_modified = (*value - default_val).abs() > 1e-4;

    let row_w = ui.available_width().max(80.0);
    ui.allocate_ui_with_layout(
        Vec2::new(row_w, 18.0),
        Layout::right_to_left(Align::Center),
        |ui| {
            if is_modified {
                let def_val_str = format!("{default_val:.decimals$}{unit}");
                let reset_tip = tr_fmt(
                    theme.language.resolve(),
                    "app.slider_reset_tip",
                    &[("val", &def_val_str)],
                );
                if ui
                    .small_button(RichText::new("↺").color(theme.c_muted()))
                    .on_hover_text(reset_tip)
                    .clicked()
                {
                    *value = default_val;
                    changed = true;
                }
            }
            let val_txt = format!("{value:.decimals$}{unit}");
            let val_color = if is_modified {
                theme.c_accent()
            } else {
                theme.c_muted()
            };
            ui.label(RichText::new(val_txt).monospace().color(val_color));

            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let lbl = ui.add(egui::Label::new(RichText::new(label).color(theme.c_text())).truncate());
                if !tooltip.is_empty() {
                    lbl.on_hover_text(format!("{label}\n{tooltip}"));
                } else {
                    lbl.on_hover_text(label);
                }
            });
        },
    );

    let min_v = *range.start();
    let max_v = *range.end();
    let span = (max_v - min_v).max(1e-6);

    let desired_w = (ui.available_width() - 2.0).max(60.0);
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(desired_w, 22.0), Sense::click_and_drag());

    let knob_r = 7.5_f32;
    let track_left = rect.left() + knob_r;
    let track_right = rect.right() - knob_r;
    let track_w = (track_right - track_left).max(1.0);

    if resp.double_clicked() {
        *value = default_val;
        changed = true;
    } else if (resp.dragged() || resp.clicked()) && resp.interact_pointer_pos().is_some() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - track_left) / track_w).clamp(0.0, 1.0);
            let new_val = (min_v + t * span).clamp(min_v, max_v);
            if (new_val - *value).abs() > 1e-6 {
                *value = new_val;
                changed = true;
            }
        }
    }

    if !tooltip.is_empty() {
        resp = resp.on_hover_text(tooltip);
    }

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let cy = rect.center().y;
        let track_h = 5.0_f32;
        let track_rect = Rect::from_min_max(
            Pos2::new(track_left, cy - track_h * 0.5),
            Pos2::new(track_right, cy + track_h * 0.5),
        );

        // 1. Recessed dark channel groove (inset look)
        p.rect_filled(track_rect, CornerRadius::same(3), theme.c_recessed());
        if theme.tactile_shadows {
            // Subtle bottom specular edge of groove + top inner shadow
            p.line_segment(
                [
                    Pos2::new(track_left + 2.0, track_rect.bottom() + 0.5),
                    Pos2::new(track_right - 2.0, track_rect.bottom() + 0.5),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
            );
            p.line_segment(
                [
                    Pos2::new(track_left + 2.0, track_rect.top() + 0.5),
                    Pos2::new(track_right - 2.0, track_rect.top() + 0.5),
                ],
                Stroke::new(1.0_f32, Color32::from_black_alpha(150)),
            );
        } else {
            p.rect_stroke(
                track_rect,
                CornerRadius::same(3),
                Stroke::new(1.0_f32, theme.c_border()),
                egui::StrokeKind::Inside,
            );
        }

        // 2. Active illuminated accent track
        let t = ((*value - min_v) / span).clamp(0.0, 1.0);
        let knob_x = track_left + t * track_w;
        let active_rect = Rect::from_min_max(
            Pos2::new(track_left, cy - track_h * 0.5),
            Pos2::new(knob_x.max(track_left + 3.0), cy + track_h * 0.5),
        );
        let accent = theme.c_accent();
        if theme.tactile_shadows && t > 0.01 {
            p.rect_filled(
                active_rect.expand(1.5),
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 34),
            );
        }
        p.rect_filled(active_rect, CornerRadius::same(3), accent);

        // 3. Machined circular hardware knob with top-left light point & soft drop shadow
        let knob_center = Pos2::new(knob_x, cy);
        if theme.tactile_shadows {
            p.circle_filled(
                knob_center + Vec2::new(1.5, 2.5),
                knob_r + 1.0,
                Color32::from_black_alpha(135),
            );
        }
        let knob_fill = if resp.hovered() || resp.dragged() {
            Color32::from_rgb(
                theme.bg_elevated[0].saturating_add(16),
                theme.bg_elevated[1].saturating_add(16),
                theme.bg_elevated[2].saturating_add(18),
            )
        } else {
            theme.c_elevated()
        };
        p.circle_filled(knob_center, knob_r, knob_fill);
        p.circle_stroke(
            knob_center,
            knob_r,
            Stroke::new(
                1.1_f32,
                if resp.hovered() || resp.dragged() {
                    accent
                } else {
                    theme.c_border()
                },
            ),
        );
        // Specular light dot at top-left of machined knob (Screenshot 1 tactile signature!)
        if theme.tactile_shadows {
            p.circle_filled(
                knob_center + Vec2::new(-2.2, -2.2),
                2.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 42),
            );
        }
        // Small center indicator dot glowing in accent when modified/active
        let center_dot = if is_modified || resp.dragged() {
            accent
        } else {
            theme.c_muted()
        };
        p.circle_filled(knob_center, 1.8, center_dot);
    }

    ui.add_space(2.0);
    changed
}

/// `f64` variant of `studio_slider_f32` for precision physical parameters (grain, halation, DIR, morph).
#[allow(clippy::too_many_arguments)]
pub fn studio_slider_f64(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    label: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
    default_val: f64,
    decimals: usize,
    unit: &str,
    tooltip: &str,
) -> bool {
    let mut v32 = *value as f32;
    let r32 = (*range.start() as f32)..=(*range.end() as f32);
    if studio_slider_f32(
        ui,
        theme,
        label,
        &mut v32,
        r32,
        default_val as f32,
        decimals,
        unit,
        tooltip,
    ) {
        *value = v32 as f64;
        true
    } else {
        false
    }
}

/// Tactile Analog Hardware Key button (soft shadow + top-left specular highlight when raised;
/// subtle inset + glowing accent rim when active).
pub fn pill_button(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    label: &str,
    active: bool,
) -> egui::Response {
    pill_button_enabled(ui, theme, label, active, true)
}

/// Tactile Analog Hardware Key button with direct `enabled` flag so it can be placed directly
/// inside `ui.horizontal_wrapped(...)` without wrapping in a child `add_enabled_ui` scope
/// (which breaks line wrapping in egui).
pub fn pill_button_enabled(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    label: &str,
    active: bool,
    enabled: bool,
) -> egui::Response {
    let font = FontId::proportional(11.8 * theme.font_scale.clamp(0.85, 1.35));
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        font.clone(),
        if active { theme.c_accent() } else { theme.c_text() },
    );
    let pad = Vec2::new(9.0, 5.0);
    let dot_space = if active { 7.0 } else { 0.0 };
    let desired = Vec2::new(
        (galley.size().x + pad.x * 2.0 + dot_space).max(26.0),
        (galley.size().y + pad.y * 2.0).max(24.0),
    );
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let r = CornerRadius::same(theme.corner_radius);
        let hovered = enabled && resp.hovered();
        let pressed = enabled && resp.is_pointer_button_down_on();
        let accent = theme.c_accent();

        if enabled && theme.tactile_shadows && !active && !pressed {
            // Soft bottom-right hardware cast shadow
            p.rect_filled(
                rect.translate(Vec2::new(1.5, 2.5)),
                r,
                Color32::from_black_alpha(115),
            );
            // Subtle top-left light-point lift halo
            p.rect_filled(
                rect.translate(Vec2::new(-0.8, -0.8)),
                r,
                Color32::from_rgba_unmultiplied(255, 255, 255, 14),
            );
        }

        let (fill, stroke, text_col) = if !enabled {
            let muted = theme.c_muted();
            (
                theme.c_card(),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(muted.r(), muted.g(), muted.b(), 45)),
                Color32::from_rgba_unmultiplied(muted.r(), muted.g(), muted.b(), 120),
            )
        } else if active {
            (
                if theme.tactile_shadows {
                    theme.c_recessed()
                } else {
                    theme.c_accent_soft()
                },
                Stroke::new(1.25_f32, accent),
                accent,
            )
        } else if pressed {
            (
                theme.c_recessed(),
                Stroke::new(1.0_f32, accent),
                theme.c_text(),
            )
        } else if hovered {
            (
                Color32::from_rgb(
                    theme.bg_elevated[0].saturating_add(10),
                    theme.bg_elevated[1].saturating_add(10),
                    theme.bg_elevated[2].saturating_add(12),
                ),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150)),
                theme.c_text(),
            )
        } else {
            (
                theme.c_elevated_surface(),
                Stroke::new(1.0_f32, theme.c_glass_border()),
                theme.c_text(),
            )
        };

        p.rect_filled(rect, r, fill);
        p.rect_stroke(rect, r, stroke, egui::StrokeKind::Inside);

        // Top-left specular highlight rim on raised tactile keys
        if enabled && theme.tactile_shadows && !active && !pressed {
            let inset = (theme.corner_radius as f32).min(rect.width() * 0.28);
            p.line_segment(
                [
                    Pos2::new(rect.left() + inset, rect.top() + 1.0),
                    Pos2::new(rect.right() - inset, rect.top() + 1.0),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 24)),
            );
        }

        if active && enabled {
            // Subtle glowing indicator dot on the left of active key
            let dot_c = Pos2::new(rect.left() + 8.0, rect.center().y);
            if theme.tactile_shadows {
                p.circle_filled(
                    dot_c,
                    4.0,
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 55),
                );
            }
            p.circle_filled(dot_c, 2.2, accent);
            let text_pos = Pos2::new(rect.center().x + 3.5, rect.center().y);
            p.text(text_pos, Align2::CENTER_CENTER, label, font, text_col);
        } else {
            p.text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
        }
    }

    resp
}

/// Primary illuminated tactile CTA button (inspired by Screenshot 1's signature hero control).
pub fn accent_button(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let font = FontId::proportional(12.4 * theme.font_scale.clamp(0.85, 1.35));
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::from_rgb(18, 17, 15));
    let desired = Vec2::new(
        (galley.size().x + 26.0).max(52.0),
        (galley.size().y + 12.0).max(27.0),
    );
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let r = CornerRadius::same(theme.corner_radius.saturating_add(2));
        let accent = theme.c_accent();
        let hovered = enabled && resp.hovered();

        if enabled && theme.tactile_shadows {
            // Ambient warm glow underneath the primary hardware CTA
            p.rect_filled(
                rect.expand(2.2).translate(Vec2::new(0.0, 2.0)),
                r,
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), if hovered { 68 } else { 42 }),
            );
            p.rect_filled(
                rect.translate(Vec2::new(1.5, 3.0)),
                r,
                Color32::from_black_alpha(120),
            );
        }

        let fill = if !enabled {
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 65)
        } else if hovered {
            Color32::from_rgb(
                accent.r().saturating_add(14),
                accent.g().saturating_add(14),
                accent.b().saturating_add(10),
            )
        } else {
            accent
        };

        p.rect_filled(rect, r, fill);
        if enabled && theme.tactile_shadows {
            let inset = (theme.corner_radius as f32).min(rect.width() * 0.25);
            p.line_segment(
                [
                    Pos2::new(rect.left() + inset, rect.top() + 1.2),
                    Pos2::new(rect.right() - inset, rect.top() + 1.2),
                ],
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 85)),
            );
        }

        let text_col = if enabled {
            Color32::from_rgb(18, 17, 15)
        } else {
            Color32::from_rgba_unmultiplied(22, 21, 19, 140)
        };
        p.text(rect.center(), Align2::CENTER_CENTER, label, font, text_col);
    }

    resp
}

/// Compact pill badge (`DIA`, `NEGATIV`, `KINO`, `S/W`, `Adobe RGB`, `ORIG`).
/// Directly allocated (no child `Frame::show` Ui) so it wraps cleanly inside `ui.horizontal_wrapped(...)`.
pub fn pill_badge(ui: &mut Ui, text: &str, tint: Color32) {
    let font = FontId::proportional(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), tint);
    let desired = Vec2::new(galley.size().x + 14.0, (galley.size().y + 5.0).max(18.0));
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 30);
        let stroke = Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 115),
        );
        let r = CornerRadius::same(5);
        p.rect_filled(rect, r, bg);
        p.rect_stroke(rect, r, stroke, egui::StrokeKind::Inside);
        p.text(rect.center(), Align2::CENTER_CENTER, text, font, tint);
    }
}

pub fn badge_color_for_kind(badge_key: &str, theme: &StudioThemeConfig) -> Color32 {
    match badge_key {
        "orig" | "ORIG" => Color32::from_rgb(164, 170, 182),
        "slide" | "DIA" | "SLIDE" | "DIAPO" => Color32::from_rgb(104, 198, 232),
        "bw" | "bw_slide" | "S/W" | "S/W DIA" | "B&W" | "N&B" | "B/N" => {
            Color32::from_rgb(196, 198, 206)
        }
        "cinema" | "cine_print" | "KINO" | "KINO-PRINT" | "CINE" | "CINÉ" => {
            Color32::from_rgb(240, 142, 92)
        }
        "paper" | "PAPIER" | "PAPER" | "PAPEL" | "CARTA" => Color32::from_rgb(138, 204, 156),
        _ => theme.c_accent(),
    }
}
