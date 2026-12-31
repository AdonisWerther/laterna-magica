use std::ops::RangeInclusive;

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect, RichText,
    Sense, Stroke, TextureId, Ui, Vec2,
};

use spektrafilm_studio::tr_fmt;

use crate::theme::{ModuleAccent, StudioThemeConfig};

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
/// circular knob, parameterized by `accent` color for the 7-color module system.
#[allow(clippy::too_many_arguments)]
pub fn studio_slider_f32_accent(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    accent: Color32,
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
            let val_color = if is_modified { accent } else { theme.c_muted() };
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

    let knob_r = 7.0_f32;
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
        let track_h = 4.5_f32;
        let track_rect = Rect::from_min_max(
            Pos2::new(track_left, cy - track_h * 0.5),
            Pos2::new(track_right, cy + track_h * 0.5),
        );

        // 1. Recessed dark channel groove
        p.rect_filled(track_rect, CornerRadius::same(3), Color32::from_rgba_unmultiplied(12, 14, 18, 200));
        p.rect_stroke(
            track_rect,
            CornerRadius::same(3),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
            egui::StrokeKind::Inside,
        );

        // 2. Active illuminated accent track
        let t = ((*value - min_v) / span).clamp(0.0, 1.0);
        let knob_x = track_left + t * track_w;
        if t > 0.005 {
            let active_rect = Rect::from_min_max(
                Pos2::new(track_left, cy - track_h * 0.5),
                Pos2::new(knob_x.max(track_left + 3.0), cy + track_h * 0.5),
            );
            p.rect_filled(active_rect, CornerRadius::same(3), accent);
        }

        // 3. Machined circular hardware knob
        let knob_center = Pos2::new(knob_x, cy);
        let knob_fill = if resp.hovered() || resp.dragged() {
            Color32::from_rgb(
                theme.bg_elevated[0].saturating_add(18),
                theme.bg_elevated[1].saturating_add(18),
                theme.bg_elevated[2].saturating_add(20),
            )
        } else {
            Color32::from_rgb(232, 234, 240)
        };
        p.circle_filled(knob_center, knob_r, knob_fill);
        p.circle_stroke(
            knob_center,
            knob_r,
            Stroke::new(
                1.2_f32,
                if resp.hovered() || resp.dragged() {
                    accent
                } else {
                    Color32::from_rgba_unmultiplied(0, 0, 0, 110)
                },
            ),
        );
        let center_dot = if is_modified || resp.dragged() {
            accent
        } else {
            Color32::from_rgba_unmultiplied(30, 32, 38, 180)
        };
        p.circle_filled(knob_center, 2.0, center_dot);
    }

    ui.add_space(2.0);
    changed
}

/// Custom-painted recessed analog groove slider using the active theme accent.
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
    studio_slider_f32_accent(
        ui,
        theme,
        theme.c_accent(),
        label,
        value,
        range,
        default_val,
        decimals,
        unit,
        tooltip,
    )
}

/// `f64` accent-colored variant of `studio_slider_f32_accent`.
#[allow(clippy::too_many_arguments)]
pub fn studio_slider_f64_accent(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    accent: Color32,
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
    if studio_slider_f32_accent(
        ui,
        theme,
        accent,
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
    studio_slider_f64_accent(
        ui,
        theme,
        theme.c_accent(),
        label,
        value,
        range,
        default_val,
        decimals,
        unit,
        tooltip,
    )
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

/// Sleek pill toggle switch (`32×18 px`) matching the v1.1.0 Milchglas design sheets.
pub fn toggle_switch(
    ui: &mut Ui,
    value: &mut bool,
    accent: Color32,
    enabled: bool,
) -> egui::Response {
    let desired = Vec2::new(32.0, 18.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);
    if enabled && resp.clicked() {
        *value = !*value;
    }
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let radius = CornerRadius::same(9);
        let fill = if !enabled {
            Color32::from_rgba_unmultiplied(255, 255, 255, 16)
        } else if *value {
            accent
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 34)
        };
        p.rect_filled(rect, radius, fill);
        p.rect_stroke(
            rect,
            radius,
            Stroke::new(
                1.0_f32,
                if *value && enabled {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 60)
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 30)
                },
            ),
            egui::StrokeKind::Inside,
        );
        let t = ui.ctx().animate_bool_responsive(resp.id, *value);
        let knob_x = egui::lerp((rect.left() + 9.0)..=(rect.right() - 9.0), t);
        let knob_col = if enabled {
            if *value {
                Color32::from_rgb(20, 22, 26)
            } else {
                Color32::from_rgb(218, 222, 230)
            }
        } else {
            Color32::from_rgba_unmultiplied(160, 164, 172, 120)
        };
        p.circle_filled(Pos2::new(knob_x, rect.center().y), 6.2, knob_col);
    }
    resp
}

/// Recessed segmented pill control (`In-Kamera | Sandwich | Split-Print`, etc.).
/// Returns the clicked segment index, if any.
pub fn segmented_tabs(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    accent: Color32,
    items: &[(&str, bool)],
    enabled: bool,
) -> Option<usize> {
    if items.is_empty() {
        return None;
    }
    let avail_w = ui.available_width().max(120.0);
    let mut clicked_idx = None;
    let count = items.len() as f32;
    let seg_gap = 2.0_f32;
    let inner_pad = 3.0_f32;
    let bar_h = 28.0_f32;
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, bar_h), Sense::hover());

    if ui.is_rect_visible(bar_rect) {
        let p = ui.painter();
        let cr = CornerRadius::same(theme.corner_radius);
        p.rect_filled(bar_rect, cr, Color32::from_rgba_unmultiplied(12, 14, 18, 175));
        p.rect_stroke(
            bar_rect,
            cr,
            Stroke::new(1.0_f32, theme.c_glass_border()),
            egui::StrokeKind::Inside,
        );
    }

    let inner_w = (avail_w - inner_pad * 2.0 - seg_gap * (count - 1.0)).max(20.0);
    let seg_w = inner_w / count;
    let font = FontId::proportional(11.3 * theme.font_scale.clamp(0.85, 1.3));

    for (idx, &(label, active)) in items.iter().enumerate() {
        let x0 = bar_rect.left() + inner_pad + idx as f32 * (seg_w + seg_gap);
        let seg_rect = Rect::from_min_size(
            Pos2::new(x0, bar_rect.top() + inner_pad),
            Vec2::new(seg_w, bar_h - inner_pad * 2.0),
        );
        let id = ui.id().with(("seg_tab", idx, label));
        let sense = if enabled { Sense::click() } else { Sense::hover() };
        let resp = ui.interact(seg_rect, id, sense);
        if enabled && resp.clicked() {
            clicked_idx = Some(idx);
        }
        if ui.is_rect_visible(seg_rect) {
            let p = ui.painter();
            let cr = CornerRadius::same(theme.corner_radius.saturating_sub(2).max(4));
            if active {
                p.rect_filled(
                    seg_rect,
                    cr,
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 46),
                );
                p.rect_stroke(
                    seg_rect,
                    cr,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 155)),
                    egui::StrokeKind::Inside,
                );
            } else if enabled && resp.hovered() {
                p.rect_filled(seg_rect, cr, Color32::from_rgba_unmultiplied(255, 255, 255, 16));
            }
            let text_col = if !enabled {
                Color32::from_rgba_unmultiplied(150, 155, 165, 120)
            } else if active {
                accent
            } else {
                theme.c_text()
            };
            let galley = p.layout_no_wrap(label.to_string(), font.clone(), text_col);
            let clip = p.with_clip_rect(seg_rect.shrink2(Vec2::new(4.0, 0.0)));
            let tx = if galley.size().x <= seg_rect.width() - 8.0 {
                seg_rect.center().x - galley.size().x * 0.5
            } else {
                seg_rect.left() + 4.0
            };
            clip.galley(Pos2::new(tx, seg_rect.center().y - galley.size().y * 0.5), galley, text_col);
        }
    }
    clicked_idx
}

/// Minimal underline text filter tabs (used for film categories in the film browser).
pub fn text_filter_tabs(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    accent: Color32,
    items: &[(&str, bool)],
) -> Option<usize> {
    let mut clicked = None;
    let font = FontId::proportional(11.6 * theme.font_scale.clamp(0.85, 1.3));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 4.0);
        for (idx, &(label, active)) in items.iter().enumerate() {
            let color = if active {
                accent
            } else {
                theme.c_muted()
            };
            let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), color);
            let desired = Vec2::new(galley.size().x + 4.0, galley.size().y + 7.0);
            let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
            if resp.clicked() {
                clicked = Some(idx);
            }
            if ui.is_rect_visible(rect) {
                let p = ui.painter();
                let draw_col = if active {
                    accent
                } else if resp.hovered() {
                    theme.c_text()
                } else {
                    theme.c_muted()
                };
                p.text(
                    Pos2::new(rect.center().x, rect.top() + galley.size().y * 0.5 + 1.0),
                    Align2::CENTER_CENTER,
                    label,
                    font.clone(),
                    draw_col,
                );
                if active {
                    p.line_segment(
                        [
                            Pos2::new(rect.left() + 1.0, rect.bottom() - 1.5),
                            Pos2::new(rect.right() - 1.0, rect.bottom() - 1.5),
                        ],
                        Stroke::new(2.0_f32, accent),
                    );
                }
            }
        }
    });
    clicked
}

/// Top workspace tab (`Katalog | Entwickeln | Match | Doppel | Export`) with glowing bottom underline.
pub fn top_workspace_tab(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    label: &str,
    active: bool,
) -> egui::Response {
    let font = FontId::proportional(12.6 * theme.font_scale.clamp(0.85, 1.3));
    let accent = theme.c_accent();
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), theme.c_text());
    let desired = Vec2::new((galley.size().x + 18.0).max(46.0), 30.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let hovered = resp.hovered();
        if active {
            p.rect_filled(
                rect.shrink2(Vec2::new(2.0, 3.0)),
                CornerRadius::same(7),
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 26),
            );
        } else if hovered {
            p.rect_filled(
                rect.shrink2(Vec2::new(2.0, 3.0)),
                CornerRadius::same(7),
                Color32::from_rgba_unmultiplied(255, 255, 255, 14),
            );
        }
        let col = if active {
            theme.c_text()
        } else if hovered {
            theme.c_text()
        } else {
            theme.c_muted()
        };
        p.text(rect.center(), Align2::CENTER_CENTER, label, font, col);
        if active {
            let ul_inset = (rect.width() * 0.2).max(6.0);
            p.line_segment(
                [
                    Pos2::new(rect.left() + ul_inset, rect.bottom() - 2.0),
                    Pos2::new(rect.right() - ul_inset, rect.bottom() - 2.0),
                ],
                Stroke::new(2.2_f32, accent),
            );
        }
    }
    resp
}

/// Compact frosted icon/glyph button for top bar & filmstrip chrome.
pub fn icon_button(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    icon: &str,
    active: bool,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let font = FontId::proportional(13.0 * theme.font_scale.clamp(0.85, 1.3));
    let desired = Vec2::new(26.0, 24.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut resp) = ui.allocate_exact_size(desired, sense);
    if !tooltip.is_empty() {
        resp = resp.on_hover_text(tooltip);
    }
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let cr = CornerRadius::same(7);
        let accent = theme.c_accent();
        let (fill, stroke, col) = if !enabled {
            (
                Color32::TRANSPARENT,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 14)),
                Color32::from_rgba_unmultiplied(theme.text_muted[0], theme.text_muted[1], theme.text_muted[2], 95),
            )
        } else if active {
            (
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 44),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 155)),
                accent,
            )
        } else if resp.hovered() {
            (
                Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                Stroke::new(1.0_f32, theme.c_glass_border()),
                theme.c_text(),
            )
        } else {
            (
                Color32::from_rgba_unmultiplied(255, 255, 255, 8),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
                theme.c_text(),
            )
        };
        p.rect_filled(rect, cr, fill);
        p.rect_stroke(rect, cr, stroke, egui::StrokeKind::Inside);
        p.text(rect.center(), Align2::CENTER_CENTER, icon, font, col);
    }
    resp
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccordionHeaderAction {
    None,
    Toggled,
    ResetClicked,
    EnableToggled(bool),
}

/// Color-coded frosted accordion module for the v1.1.0 right inspector bar.
#[allow(clippy::too_many_arguments)]
pub fn module_accordion(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    accent: ModuleAccent,
    id_salt: &str,
    title: &str,
    status_text: Option<&str>,
    mini_thumb: Option<TextureId>,
    expanded: bool,
    toggle_value: Option<bool>,
    show_reset: bool,
    reset_tooltip: &str,
    add_contents: impl FnOnce(&mut Ui),
) -> AccordionHeaderAction {
    let mut header_action = AccordionHeaderAction::None;
    let outer_w = (ui.available_width() - 4.0).max(150.0);
    let inner_w = (outer_w - 22.0).max(110.0);
    let cr = CornerRadius::same(theme.corner_radius);
    let ac = accent.color();

    let resp = Frame::new()
        .fill(if expanded {
            accent.body_bg()
        } else {
            Color32::from_rgba_unmultiplied(22, 24, 30, 110)
        })
        .stroke(Stroke::new(1.0_f32, accent.border(expanded)))
        .corner_radius(cr)
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_max_width(outer_w);
            ui.set_width(outer_w);

            // Header bar
            let hdr_h = 34.0_f32;
            let (hdr_rect, _) = ui.allocate_exact_size(Vec2::new(outer_w, hdr_h), Sense::hover());
            if ui.is_rect_visible(hdr_rect) {
                let p = ui.painter();
                let hdr_cr = if expanded {
                    CornerRadius {
                        nw: cr.nw,
                        ne: cr.ne,
                        sw: 0,
                        se: 0,
                    }
                } else {
                    cr
                };
                p.rect_filled(hdr_rect, hdr_cr, accent.header_bg(expanded));
                // Left accent indicator bar when expanded
                if expanded {
                    let stripe = Rect::from_min_size(
                        Pos2::new(hdr_rect.left() + 1.0, hdr_rect.top() + 6.0),
                        Vec2::new(3.0, hdr_rect.height() - 12.0),
                    );
                    p.rect_filled(stripe, CornerRadius::same(2), ac);
                } else {
                    p.circle_filled(Pos2::new(hdr_rect.left() + 12.0, hdr_rect.center().y), 3.6, ac);
                }
            }

            // Lay out header controls inside hdr_rect without overlapping interactive hit regions.
            let mut right_cursor = hdr_rect.right() - 8.0;

            // Chevron indicator (far right)
            let chev_rect = Rect::from_center_size(
                Pos2::new(right_cursor - 8.0, hdr_rect.center().y),
                Vec2::new(18.0, 22.0),
            );
            let chev_resp = ui.interact(
                chev_rect,
                ui.id().with((id_salt, "chev")),
                Sense::click(),
            );
            if chev_resp.clicked() {
                header_action = AccordionHeaderAction::Toggled;
            }
            if ui.is_rect_visible(chev_rect) {
                ui.painter().text(
                    chev_rect.center(),
                    Align2::CENTER_CENTER,
                    if expanded { "▾" } else { "▸" },
                    FontId::proportional(12.0),
                    if chev_resp.hovered() { ac } else { theme.c_muted() },
                );
            }
            right_cursor -= 20.0;

            // Optional reset button
            if show_reset {
                let rst_rect = Rect::from_center_size(
                    Pos2::new(right_cursor - 10.0, hdr_rect.center().y),
                    Vec2::new(20.0, 20.0),
                );
                let mut rst_resp = ui.interact(
                    rst_rect,
                    ui.id().with((id_salt, "rst")),
                    Sense::click(),
                );
                if !reset_tooltip.is_empty() {
                    rst_resp = rst_resp.on_hover_text(reset_tooltip);
                }
                if rst_resp.clicked() {
                    header_action = AccordionHeaderAction::ResetClicked;
                }
                if ui.is_rect_visible(rst_rect) {
                    if rst_resp.hovered() {
                        ui.painter().rect_filled(
                            rst_rect,
                            CornerRadius::same(5),
                            Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                        );
                    }
                    ui.painter().text(
                        rst_rect.center(),
                        Align2::CENTER_CENTER,
                        "↺",
                        FontId::proportional(11.5),
                        if rst_resp.hovered() { ac } else { theme.c_muted() },
                    );
                }
                right_cursor -= 23.0;
            }

            // Optional inline enable toggle switch
            if let Some(mut val) = toggle_value {
                let tog_rect = Rect::from_center_size(
                    Pos2::new(right_cursor - 16.0, hdr_rect.center().y),
                    Vec2::new(32.0, 18.0),
                );
                let tog_resp = ui.interact(
                    tog_rect,
                    ui.id().with((id_salt, "toggle")),
                    Sense::click(),
                );
                if tog_resp.clicked() {
                    val = !val;
                    header_action = AccordionHeaderAction::EnableToggled(val);
                }
                if ui.is_rect_visible(tog_rect) {
                    let p = ui.painter();
                    let rad = CornerRadius::same(9);
                    p.rect_filled(
                        tog_rect,
                        rad,
                        if val { ac } else { Color32::from_rgba_unmultiplied(255, 255, 255, 34) },
                    );
                    let t = ui.ctx().animate_bool_responsive(tog_resp.id, val);
                    let kx = egui::lerp((tog_rect.left() + 9.0)..=(tog_rect.right() - 9.0), t);
                    p.circle_filled(
                        Pos2::new(kx, tog_rect.center().y),
                        6.0,
                        if val {
                            Color32::from_rgb(20, 22, 26)
                        } else {
                            Color32::from_rgb(220, 224, 232)
                        },
                    );
                }
                right_cursor -= 38.0;
            }

            // Optional tiny preview thumbnail (e.g., active Match reference thumbnail)
            if let Some(tex_id) = mini_thumb {
                let thumb_rect = Rect::from_center_size(
                    Pos2::new(right_cursor - 10.0, hdr_rect.center().y),
                    Vec2::new(18.0, 18.0),
                );
                if ui.is_rect_visible(thumb_rect) {
                    ui.painter().image(
                        tex_id,
                        thumb_rect,
                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    ui.painter().rect_stroke(
                        thumb_rect,
                        CornerRadius::same(3),
                        Stroke::new(1.0_f32, ac),
                        egui::StrokeKind::Inside,
                    );
                }
                right_cursor -= 24.0;
            }

            // Clickable title + status region covering remaining space
            let title_left = hdr_rect.left() + if expanded { 12.0 } else { 22.0 };
            let title_area = Rect::from_min_max(
                Pos2::new(title_left, hdr_rect.top()),
                Pos2::new(right_cursor.max(title_left + 40.0), hdr_rect.bottom()),
            );
            let hdr_resp = ui.interact(
                title_area,
                ui.id().with((id_salt, "hdr")),
                Sense::click(),
            );
            if hdr_resp.clicked() && header_action == AccordionHeaderAction::None {
                header_action = AccordionHeaderAction::Toggled;
            }

            if ui.is_rect_visible(title_area) {
                let p = ui.painter().with_clip_rect(title_area);
                let title_font = FontId::proportional(12.6 * theme.font_scale.clamp(0.85, 1.3));
                let title_col = if expanded { theme.c_text() } else { Color32::from_rgb(220, 224, 232) };
                let title_galley = p.layout_no_wrap(title.to_string(), title_font, title_col);
                let ty = title_area.center().y - title_galley.size().y * 0.5;
                let title_w = title_galley.size().x;
                p.galley(Pos2::new(title_area.left(), ty), title_galley, title_col);

                if let Some(status) = status_text {
                    if !status.is_empty() {
                        let avail_status_w = title_area.right() - (title_area.left() + title_w + 8.0);
                        if avail_status_w > 26.0 {
                            let s_font = FontId::proportional(10.6 * theme.font_scale.clamp(0.85, 1.25));
                            let mut job = egui::text::LayoutJob::simple_singleline(
                                status.to_string(),
                                s_font,
                                if expanded { ac } else { theme.c_muted() },
                            );
                            job.wrap = egui::text::TextWrapping {
                                max_width: avail_status_w,
                                max_rows: 1,
                                break_anywhere: true,
                                overflow_character: Some('…'),
                            };
                            let s_galley = p.layout_job(job);
                            let sx = (title_area.right() - s_galley.size().x - 2.0)
                                .max(title_area.left() + title_w + 8.0);
                            p.galley(
                                Pos2::new(sx, title_area.center().y - s_galley.size().y * 0.5),
                                s_galley,
                                if expanded { ac } else { theme.c_muted() },
                            );
                        }
                    }
                }
            }

            if expanded {
                ui.painter().line_segment(
                    [
                        Pos2::new(hdr_rect.left() + 1.0, hdr_rect.bottom()),
                        Pos2::new(hdr_rect.right() - 1.0, hdr_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, accent.border(false)),
                );
                Frame::new()
                    .inner_margin(Margin::symmetric(10, 9))
                    .show(ui, |ui| {
                        ui.set_max_width(inner_w);
                        ui.set_width(inner_w);
                        add_contents(ui);
                    });
            }
        });

    let _ = resp;
    ui.add_space(6.0);
    header_action
}
