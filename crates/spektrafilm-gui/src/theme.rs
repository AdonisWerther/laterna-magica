use std::path::Path;

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, Style, TextStyle, Visuals};
use serde::{Deserialize, Serialize};

/// Editable, live-reloadable UI design tokens persisted to `user/ui_theme.json`.
/// Users and developers can tweak look & feel without recompiling.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioThemeConfig {
    pub preset_name: String,
    pub bg_canvas: [u8; 3],
    pub bg_topbar: [u8; 3],
    pub bg_panel: [u8; 3],
    pub bg_card: [u8; 3],
    pub bg_elevated: [u8; 3],
    pub border_subtle: [u8; 3],
    pub accent: [u8; 3],
    pub accent_secondary: [u8; 3],
    pub text_primary: [u8; 3],
    pub text_muted: [u8; 3],
    pub corner_radius: u8,
    pub font_scale: f32,
    pub sidebar_width: f32,
}

impl Default for StudioThemeConfig {
    fn default() -> Self {
        Self::darkroom_warm()
    }
}

impl StudioThemeConfig {
    /// Warm obsidian darkroom with soft tungsten amber accents (default).
    pub fn darkroom_warm() -> Self {
        Self {
            preset_name: "Dunkelkammer Warm".into(),
            bg_canvas: [13, 13, 15],
            bg_topbar: [20, 20, 24],
            bg_panel: [22, 22, 26],
            bg_card: [30, 30, 36],
            bg_elevated: [40, 40, 48],
            border_subtle: [50, 50, 58],
            accent: [232, 168, 72],
            accent_secondary: [110, 178, 212],
            text_primary: [240, 238, 232],
            text_muted: [152, 150, 145],
            corner_radius: 7,
            font_scale: 1.0,
            sidebar_width: 368.0,
        }
    }

    /// Clean Leica-inspired cool graphite with copper-red accents.
    pub fn leica_graphite() -> Self {
        Self {
            preset_name: "Leica Graphit".into(),
            bg_canvas: [15, 16, 18],
            bg_topbar: [23, 24, 27],
            bg_panel: [25, 26, 30],
            bg_card: [33, 35, 40],
            bg_elevated: [44, 46, 53],
            border_subtle: [56, 59, 68],
            accent: [222, 92, 74],
            accent_secondary: [120, 186, 162],
            text_primary: [242, 243, 246],
            text_muted: [154, 158, 168],
            corner_radius: 6,
            font_scale: 1.0,
            sidebar_width: 368.0,
        }
    }

    /// Deep cinema midnight slate with warm Kodak gold highlights.
    pub fn kino_midnight() -> Self {
        Self {
            preset_name: "Kino Midnight".into(),
            bg_canvas: [11, 13, 19],
            bg_topbar: [17, 20, 28],
            bg_panel: [19, 23, 32],
            bg_card: [26, 31, 43],
            bg_elevated: [36, 43, 58],
            border_subtle: [49, 58, 76],
            accent: [244, 190, 74],
            accent_secondary: [106, 198, 190],
            text_primary: [236, 240, 248],
            text_muted: [142, 153, 174],
            corner_radius: 8,
            font_scale: 1.0,
            sidebar_width: 368.0,
        }
    }

    pub fn load_or_default(path: &Path) -> Self {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(cfg) = serde_json::from_str::<Self>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn c_canvas(&self) -> Color32 { rgb(self.bg_canvas) }
    pub fn c_topbar(&self) -> Color32 { rgb(self.bg_topbar) }
    pub fn c_panel(&self) -> Color32 { rgb(self.bg_panel) }
    pub fn c_card(&self) -> Color32 { rgb(self.bg_card) }
    pub fn c_elevated(&self) -> Color32 { rgb(self.bg_elevated) }
    pub fn c_border(&self) -> Color32 { rgb(self.border_subtle) }
    pub fn c_accent(&self) -> Color32 { rgb(self.accent) }
    pub fn c_accent_soft(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(self.accent[0], self.accent[1], self.accent[2], 42)
    }
    pub fn c_secondary(&self) -> Color32 { rgb(self.accent_secondary) }
    pub fn c_text(&self) -> Color32 { rgb(self.text_primary) }
    pub fn c_muted(&self) -> Color32 { rgb(self.text_muted) }
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

// Legacy constant aliases kept for any callers / badges
pub const BG_CANVAS: Color32 = Color32::from_rgb(13, 13, 15);
pub const BG_PANEL: Color32 = Color32::from_rgb(22, 22, 26);
pub const BG_CARD: Color32 = Color32::from_rgb(30, 30, 36);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(232, 168, 72);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(240, 238, 232);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(152, 150, 145);

/// Install clean Windows system fonts (`Segoe UI` + `Consolas`) with safe fallback.
pub fn install_studio_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let proportional_candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\SegUIVar.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ];
    for path in proportional_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("studio_sans".to_owned(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "studio_sans".to_owned());
            break;
        }
    }

    let mono_candidates = [
        r"C:\Windows\Fonts\consola.ttf",
        r"C:\Windows\Fonts\CascadiaMono.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("studio_mono".to_owned(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "studio_mono".to_owned());
            break;
        }
    }

    ctx.set_fonts(fonts);
}

/// Apply the customizable darkroom studio theme to the `egui::Context`.
pub fn apply_studio_theme(ctx: &egui::Context, cfg: &StudioThemeConfig) {
    let r = cfg.corner_radius.clamp(2, 14);
    let accent = cfg.c_accent();
    let border = cfg.c_border();

    let mut visuals = Visuals::dark();
    visuals.window_fill = cfg.c_panel();
    visuals.panel_fill = cfg.c_panel();
    visuals.extreme_bg_color = cfg.c_canvas();
    visuals.faint_bg_color = cfg.c_card();
    visuals.override_text_color = Some(cfg.c_text());
    visuals.window_corner_radius = CornerRadius::same(r + 2);
    visuals.window_stroke = Stroke::new(1.0_f32, border);
    visuals.menu_corner_radius = CornerRadius::same(r);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };

    visuals.selection.bg_fill = cfg.c_accent_soft();
    visuals.selection.stroke = Stroke::new(1.2_f32, accent);

    visuals.widgets.noninteractive.bg_fill = cfg.c_card();
    visuals.widgets.noninteractive.weak_bg_fill = cfg.c_card();
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(r);

    visuals.widgets.inactive.bg_fill = cfg.c_elevated();
    visuals.widgets.inactive.weak_bg_fill = cfg.c_card();
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(r);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(
        cfg.bg_elevated[0].saturating_add(14),
        cfg.bg_elevated[1].saturating_add(14),
        cfg.bg_elevated[2].saturating_add(16),
    );
    visuals.widgets.hovered.weak_bg_fill = cfg.c_elevated();
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(r);

    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(
        cfg.accent[0],
        cfg.accent[1],
        cfg.accent[2],
        65,
    );
    visuals.widgets.active.bg_stroke = Stroke::new(1.3_f32, accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(r);

    visuals.widgets.open.bg_fill = cfg.c_elevated();
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.open.corner_radius = CornerRadius::same(r);

    visuals.slider_trailing_fill = true;

    let scale = cfg.font_scale.clamp(0.85, 1.35);
    let mut style = Style::default();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.slider_width = 210.0;
    style.spacing.interact_size = egui::vec2(36.0, 26.0);
    style.spacing.scroll.bar_width = 7.0;

    style.text_styles = [
        (TextStyle::Small, FontId::new(11.5 * scale, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(13.0 * scale, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(12.5 * scale, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(16.5 * scale, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.0 * scale, FontFamily::Monospace)),
    ]
    .into();

    ctx.set_style(style);
}

/// Backward-compatible helper using default theme.
pub fn apply_darkroom_theme(ctx: &egui::Context) {
    install_studio_fonts(ctx);
    apply_studio_theme(ctx, &StudioThemeConfig::default());
}
