use std::path::Path;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, Style,
    TextStyle, Visuals,
};
use serde::{Deserialize, Serialize};
use spektrafilm_studio::AppLanguage;

fn default_true() -> bool {
    true
}

fn default_false() -> bool {
    false
}

fn default_recessed() -> [u8; 3] {
    [21, 23, 26]
}

fn default_glass_opacity() -> f32 {
    0.74
}

fn default_ambient_bg_opacity() -> f32 {
    0.06
}

/// 7-color module accent system matching the Laterna Magica v1.1.0 Milchglas design sheets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleAccent {
    Film,
    Optics,
    GrainHalation,
    MatchDouble,
    LabFrame,
    VideoVhs,
    ScanLut,
}

impl ModuleAccent {
    pub const ALL: &'static [ModuleAccent] = &[
        Self::Film,
        Self::Optics,
        Self::GrainHalation,
        Self::MatchDouble,
        Self::LabFrame,
        Self::VideoVhs,
        Self::ScanLut,
    ];

    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Film => [230, 169, 74],           // Amber #E6A94A
            Self::Optics => [56, 182, 255],         // Cyan #38B6FF
            Self::GrainHalation => [228, 92, 92],   // Coral #E45C5C
            Self::MatchDouble => [168, 98, 245],    // Violet #A862F5
            Self::LabFrame => [46, 204, 158],       // Emerald #2ECC9E
            Self::VideoVhs => [108, 122, 245],      // Indigo #6C7AF5
            Self::ScanLut => [154, 168, 188],       // Silver/Slate #9AA8BC
        }
    }

    pub fn color(self) -> Color32 {
        let [r, g, b] = self.rgb();
        Color32::from_rgb(r, g, b)
    }

    pub fn header_bg(self, expanded: bool) -> Color32 {
        let [r, g, b] = self.rgb();
        Color32::from_rgba_unmultiplied(r, g, b, if expanded { 42 } else { 24 })
    }

    pub fn body_bg(self) -> Color32 {
        let [r, g, b] = self.rgb();
        Color32::from_rgba_unmultiplied(r, g, b, 11)
    }

    pub fn border(self, expanded: bool) -> Color32 {
        let [r, g, b] = self.rgb();
        Color32::from_rgba_unmultiplied(r, g, b, if expanded { 118 } else { 58 })
    }

    pub fn soft(self) -> Color32 {
        let [r, g, b] = self.rgb();
        Color32::from_rgba_unmultiplied(r, g, b, 36)
    }
}

const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/icon/laterna_magica_256.png");

/// Decode the embedded stylized 2D Laterna Magica icon for the window titlebar & taskbar.
pub fn load_app_icon() -> egui::IconData {
    let img = image::load_from_memory(APP_ICON_PNG)
        .expect("embedded laterna_magica_256.png must decode")
        .into_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}

/// Editable, live-reloadable Laterna Magica UI design tokens persisted to `user/ui_theme.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioThemeConfig {
    pub preset_name: String,
    pub bg_canvas: [u8; 3],
    pub bg_topbar: [u8; 3],
    pub bg_panel: [u8; 3],
    pub bg_card: [u8; 3],
    pub bg_elevated: [u8; 3],
    #[serde(default = "default_recessed")]
    pub bg_recessed: [u8; 3],
    pub border_subtle: [u8; 3],
    pub accent: [u8; 3],
    pub accent_secondary: [u8; 3],
    pub text_primary: [u8; 3],
    pub text_muted: [u8; 3],
    pub corner_radius: u8,
    pub font_scale: f32,
    pub sidebar_width: f32,
    /// Toggleable tactile hardware drop shadows & light-bevel depth on cards, keys, and sliders.
    #[serde(default = "default_false")]
    pub tactile_shadows: bool,
    /// Toggleable physical print-card drop shadow around the photograph on the viewing canvas.
    #[serde(default = "default_false")]
    pub canvas_card_shadow: bool,
    /// Variante A: App-internal semi-transparent floating smoked-glass UI over the full-bleed canvas.
    #[serde(default = "default_true")]
    pub glass_ui: bool,
    /// Opacity of the frosted Milchglas panels & menus (`0.45..=0.96`; `0.74` = 26% translucent).
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: f32,
    /// Subtle blurred ambient photo visibility behind the entire app (`0.0..=0.20`; default `0.06`).
    #[serde(default = "default_ambient_bg_opacity")]
    pub ambient_bg_opacity: f32,
    /// Display language preference (`auto` = OS language, or `de`/`en`/`fr`/`es`/`it`).
    #[serde(default)]
    pub language: AppLanguage,
    /// Automatically check GitHub Releases for newer Laterna Magica versions at startup.
    #[serde(default = "default_true")]
    pub auto_check_app_updates: bool,
    /// Automatically download and SHA-256-verify newer portable Windows releases in the background.
    #[serde(default = "default_true")]
    pub auto_download_app_updates: bool,
}

impl Default for StudioThemeConfig {
    fn default() -> Self {
        Self::laterna_tactile()
    }
}

impl StudioThemeConfig {
    /// Laterna Magica Tactile Analog Hardware (default): color-neutral matte obsidian/charcoal
    /// chassis with warm projector-lantern amber glow.
    pub fn laterna_tactile() -> Self {
        Self {
            preset_name: "Laterna Tactile".into(),
            bg_canvas: [20, 21, 23],
            bg_topbar: [28, 30, 34],
            bg_panel: [30, 32, 36],
            bg_card: [36, 39, 43],
            bg_elevated: [44, 47, 53],
            bg_recessed: [21, 23, 26],
            border_subtle: [54, 58, 66],
            accent: [230, 169, 74],
            accent_secondary: [110, 178, 212],
            text_primary: [236, 234, 228],
            text_muted: [145, 150, 158],
            corner_radius: 10,
            font_scale: 1.0,
            sidebar_width: 364.0,
            tactile_shadows: false,
            canvas_card_shadow: false,
            glass_ui: true,
            glass_opacity: default_glass_opacity(),
            ambient_bg_opacity: default_ambient_bg_opacity(),
            language: AppLanguage::Auto,
            auto_check_app_updates: true,
            auto_download_app_updates: true,
        }
    }

    /// Studio Mint Tactile: neutral matte charcoal with muted studio-green tactile glow.
    pub fn studio_mint() -> Self {
        Self {
            preset_name: "Studio Mint".into(),
            bg_canvas: [20, 21, 23],
            bg_topbar: [28, 30, 33],
            bg_panel: [30, 32, 35],
            bg_card: [36, 38, 42],
            bg_elevated: [44, 47, 52],
            bg_recessed: [21, 22, 25],
            border_subtle: [54, 57, 64],
            accent: [91, 184, 117],
            accent_secondary: [116, 182, 210],
            text_primary: [238, 240, 238],
            text_muted: [144, 150, 156],
            corner_radius: 10,
            font_scale: 1.0,
            sidebar_width: 364.0,
            tactile_shadows: false,
            canvas_card_shadow: false,
            glass_ui: true,
            glass_opacity: default_glass_opacity(),
            ambient_bg_opacity: default_ambient_bg_opacity(),
            language: AppLanguage::Auto,
            auto_check_app_updates: true,
            auto_download_app_updates: true,
        }
    }

    /// Clean Leica-inspired cool graphite with copper-red hardware accents.
    pub fn leica_graphite() -> Self {
        Self {
            preset_name: "Leica Graphit".into(),
            bg_canvas: [19, 20, 22],
            bg_topbar: [27, 28, 32],
            bg_panel: [29, 30, 34],
            bg_card: [36, 38, 43],
            bg_elevated: [45, 48, 54],
            bg_recessed: [20, 21, 25],
            border_subtle: [56, 59, 68],
            accent: [222, 92, 74],
            accent_secondary: [120, 186, 162],
            text_primary: [240, 241, 244],
            text_muted: [150, 154, 164],
            corner_radius: 10,
            font_scale: 1.0,
            sidebar_width: 364.0,
            tactile_shadows: false,
            canvas_card_shadow: false,
            glass_ui: true,
            glass_opacity: default_glass_opacity(),
            ambient_bg_opacity: default_ambient_bg_opacity(),
            language: AppLanguage::Auto,
            auto_check_app_updates: true,
            auto_download_app_updates: true,
        }
    }

    /// Legacy alias kept for compatibility.
    pub fn darkroom_warm() -> Self {
        Self::laterna_tactile()
    }

    /// Legacy alias kept for compatibility.
    pub fn kino_midnight() -> Self {
        Self::studio_mint()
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
    pub fn c_recessed(&self) -> Color32 { rgb(self.bg_recessed) }
    pub fn c_border(&self) -> Color32 { rgb(self.border_subtle) }
    pub fn c_accent(&self) -> Color32 { rgb(self.accent) }
    pub fn c_accent_soft(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(self.accent[0], self.accent[1], self.accent[2], 38)
    }
    pub fn c_accent_glow(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(self.accent[0], self.accent[1], self.accent[2], 78)
    }
    pub fn c_secondary(&self) -> Color32 { rgb(self.accent_secondary) }
    pub fn c_text(&self) -> Color32 { rgb(self.text_primary) }
    pub fn c_muted(&self) -> Color32 { rgb(self.text_muted) }
    pub fn c_bevel_light(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(255, 255, 255, 36)
    }
    pub fn c_shadow_cast(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(0, 0, 0, 128)
    }

    fn glass_alpha(&self, scale: f32) -> u8 {
        ((self.glass_opacity.clamp(0.45, 0.96) * scale).clamp(0.32, 0.96) * 255.0).round() as u8
    }

    pub fn c_topbar_surface(&self) -> Color32 {
        rgba(self.bg_topbar, self.glass_alpha(0.98))
    }
    pub fn c_panel_surface(&self) -> Color32 {
        rgba(self.bg_panel, self.glass_alpha(0.92))
    }
    pub fn c_card_surface(&self) -> Color32 {
        rgba(self.bg_card, self.glass_alpha(0.76))
    }
    pub fn c_elevated_surface(&self) -> Color32 {
        rgba(self.bg_elevated, self.glass_alpha(0.88))
    }
    pub fn c_glass_border(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(255, 255, 255, 32)
    }
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn rgba(c: [u8; 3], a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], a)
}

// Legacy constant aliases kept for any callers / badges
pub const BG_CANVAS: Color32 = Color32::from_rgb(20, 21, 23);
pub const BG_PANEL: Color32 = Color32::from_rgb(30, 32, 36);
pub const BG_CARD: Color32 = Color32::from_rgb(36, 39, 43);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(230, 169, 74);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 234, 228);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(145, 150, 158);

/// Install clean Windows system fonts (`Segoe UI` + `Cascadia Mono`/`Consolas`) with safe fallback.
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
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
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

/// Apply the unified Laterna Magica tactile hardware theme to the `egui::Context`.
pub fn apply_studio_theme(ctx: &egui::Context, cfg: &StudioThemeConfig) {
    let r = cfg.corner_radius.clamp(2, 14);
    let accent = cfg.c_accent();
    let border = cfg.c_border();

    let mut visuals = Visuals::dark();
    visuals.window_fill = cfg.c_panel_surface();
    visuals.panel_fill = cfg.c_panel_surface();
    visuals.extreme_bg_color = cfg.c_recessed();
    visuals.faint_bg_color = cfg.c_card_surface();
    visuals.override_text_color = Some(cfg.c_text());
    visuals.window_corner_radius = CornerRadius::same(r + 3);
    visuals.window_stroke = Stroke::new(1.0_f32, cfg.c_glass_border());
    visuals.menu_corner_radius = CornerRadius::same(r);
    visuals.popup_shadow = if cfg.tactile_shadows {
        egui::epaint::Shadow {
            offset: [3, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(150),
        }
    } else {
        egui::epaint::Shadow::NONE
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
        cfg.bg_elevated[0].saturating_add(10),
        cfg.bg_elevated[1].saturating_add(10),
        cfg.bg_elevated[2].saturating_add(12),
    );
    visuals.widgets.hovered.weak_bg_fill = cfg.c_elevated();
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(r);

    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(
        cfg.accent[0],
        cfg.accent[1],
        cfg.accent[2],
        58,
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
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(11.0, 5.5);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.slider_width = 216.0;
    style.spacing.interact_size = egui::vec2(36.0, 26.0);
    style.spacing.scroll.bar_width = 6.0;

    style.text_styles = [
        (TextStyle::Small, FontId::new(11.5 * scale, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(13.0 * scale, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(12.2 * scale, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(16.5 * scale, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(11.8 * scale, FontFamily::Monospace)),
    ]
    .into();

    ctx.set_style(style);
}

/// Backward-compatible helper using default theme.
pub fn apply_darkroom_theme(ctx: &egui::Context) {
    install_studio_fonts(ctx);
    apply_studio_theme(ctx, &StudioThemeConfig::default());
}
