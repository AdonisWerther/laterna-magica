use egui::{Color32, CornerRadius, Stroke, Style, Visuals};

pub const BG_CANVAS: Color32 = Color32::from_rgb(18, 18, 20);
pub const BG_PANEL: Color32 = Color32::from_rgb(26, 26, 30);
pub const BG_CARD: Color32 = Color32::from_rgb(34, 34, 40);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(224, 159, 62);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 234, 228);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(154, 152, 146);

/// Apply a calm, darkroom-inspired visual theme with warm safe-light amber accents.
pub fn apply_darkroom_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = BG_PANEL;
    visuals.panel_fill = BG_PANEL;
    visuals.extreme_bg_color = BG_CANVAS;
    visuals.faint_bg_color = BG_CARD;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(224, 159, 62, 65);
    visuals.selection.stroke = Stroke::new(1.2, ACCENT_AMBER);
    visuals.widgets.inactive.bg_fill = BG_CARD;
    visuals.widgets.inactive.corner_radius = CornerRadius::same(5);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(46, 46, 54);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_AMBER);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(5);
    visuals.widgets.active.bg_fill = Color32::from_rgb(56, 52, 46);
    visuals.widgets.active.bg_stroke = Stroke::new(1.2, ACCENT_AMBER);
    visuals.widgets.active.corner_radius = CornerRadius::same(5);

    let mut style = Style::default();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.slider_width = 165.0;
    ctx.set_style(style);
}
