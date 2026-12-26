use std::ops::RangeInclusive;

use egui::{Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Slider, Stroke, Ui};

use crate::theme::StudioThemeConfig;

/// Elevated darkroom card container with subtle hairline border and optional muted subtitle.
pub fn section_card(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    title: &str,
    subtitle: Option<&str>,
    add_contents: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .fill(theme.c_card())
        .stroke(Stroke::new(1.0_f32, theme.c_border()))
        .corner_radius(CornerRadius::same(theme.corner_radius.saturating_add(1)))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).strong().size(13.0).color(theme.c_text()));
            });
            if let Some(sub) = subtitle {
                ui.label(RichText::new(sub).small().color(theme.c_muted()));
            }
            ui.add_space(4.0);
            add_contents(ui);
        });
    ui.add_space(6.0);
}

/// Clean studio slider: label on the left, tabular monospace value + subtle reset button on the right,
/// and a full-width precision track below. Returns `true` when modified.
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

    ui.horizontal(|ui| {
        let lbl = ui.label(RichText::new(label).color(theme.c_text()));
        if !tooltip.is_empty() {
            lbl.on_hover_text(tooltip);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if is_modified {
                if ui
                    .small_button(RichText::new("↺").color(theme.c_muted()))
                    .on_hover_text(format!("Auf Standard ({default_val:.decimals$}{unit}) zurücksetzen"))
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
        });
    });

    ui.scope(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 6.0).max(120.0);
        let resp = ui.add(Slider::new(value, range).show_value(false));
        if resp.double_clicked() {
            *value = default_val;
            changed = true;
        }
        if !tooltip.is_empty() {
            resp.clone().on_hover_text(tooltip);
        }
        changed |= resp.changed();
    });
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

/// Sleek rounded pill button used for segmented controls, film format chips, and category filters.
pub fn pill_button(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    label: &str,
    active: bool,
) -> egui::Response {
    let (fill, text_color, stroke) = if active {
        (
            theme.c_accent_soft(),
            theme.c_accent(),
            Stroke::new(1.2_f32, theme.c_accent()),
        )
    } else {
        (
            theme.c_elevated(),
            theme.c_text(),
            Stroke::new(1.0_f32, theme.c_border()),
        )
    };

    let btn = egui::Button::new(RichText::new(label).color(text_color).size(12.0))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(theme.corner_radius));
    ui.add(btn)
}

/// Primary accent CTA button (e.g. Export, Save, Install Update).
pub fn accent_button(
    ui: &mut Ui,
    theme: &StudioThemeConfig,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .strong()
            .color(Color32::from_rgb(16, 15, 13)),
    )
    .fill(theme.c_accent())
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(theme.corner_radius));
    ui.add_enabled(enabled, btn)
}

/// Compact pill badge (`DIA`, `NEGATIV`, `KINO`, `S/W`, `Adobe RGB`, `NEU`).
pub fn pill_badge(ui: &mut Ui, text: &str, tint: Color32) {
    let bg = Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 34);
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 120)))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).strong().color(tint));
        });
}

/// Distinct semantic tint color for each film/paper badge.
pub fn badge_color_for_kind(badge: &str, theme: &StudioThemeConfig) -> Color32 {
    match badge {
        "ORIG" => Color32::from_rgb(162, 174, 188),
        "DIA" => Color32::from_rgb(104, 198, 232),
        "S/W DIA" | "S/W" => Color32::from_rgb(196, 198, 206),
        "KINO" | "KINO-PRINT" => Color32::from_rgb(240, 142, 92),
        "PAPIER" => Color32::from_rgb(138, 204, 156),
        _ => theme.c_accent(),
    }
}
