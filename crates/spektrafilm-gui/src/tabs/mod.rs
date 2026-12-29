pub mod darkroom;
pub mod defects;
pub mod double_exposure;
pub mod film;
pub mod frame;
pub mod grain;
pub mod lut;
pub mod optics;
pub mod reference_match;
pub mod scanner;
pub mod setup;
pub mod video;

use egui::{CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use spektrafilm_studio::WorkflowMode;

use crate::components::{engraved_divider, pill_button, pill_button_enabled};
use crate::panels::PanelAction;
use crate::state::{InspectorTab, MediaMode, StudioAppState};

/// Render the unified Laterna Magica right inspector: workflow mode bar + 9 modular tabs.
pub fn show_studio_inspector(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let mut action = PanelAction::None;
    let theme = state.theme.clone();
    let panel_inner_w = ui.available_width().max(180.0);
    ui.set_max_width(panel_inner_w);

    // Workflow mode segmented bar at top of inspector (wraps cleanly on narrow panels)
    Frame::new()
        .fill(theme.c_card_surface())
        .stroke(Stroke::new(1.0_f32, theme.c_glass_border()))
        .corner_radius(CornerRadius::same(theme.corner_radius.saturating_add(1)))
        .inner_margin(Margin::symmetric(7, 6))
        .show(ui, |ui| {
            // Subtract inner_margin (14) + stroke (2) so the frame stays strictly inside panel_inner_w
            let mode_w = (panel_inner_w - 16.0).max(140.0);
            ui.set_max_width(mode_w);
            ui.set_width(mode_w);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                let lang = state.lang();
                for (mode, label_key, tip_key) in [
                    (
                        WorkflowMode::Spektrafilm,
                        "app.mode_spektrafilm",
                        "app.mode_spektrafilm_tip",
                    ),
                    (
                        WorkflowMode::SpektrafilmPlusLut,
                        "app.mode_film_lut",
                        "app.mode_film_lut_tip",
                    ),
                    (
                        WorkflowMode::LutPlusAnalogOptics,
                        "app.mode_lut_optics",
                        "app.mode_lut_optics_tip",
                    ),
                ] {
                    let active = state.recipe.mode == mode;
                    if pill_button(ui, &theme, spektrafilm_studio::tr(lang, label_key), active)
                        .on_hover_text(spektrafilm_studio::tr(lang, tip_key))
                        .clicked()
                    {
                        state.set_mode(mode);
                    }
                }
            });
        });

    ui.add_space(7.0);

    // 9 tactile studio category tabs (direct `pill_button_enabled` so horizontal_wrapped wraps cleanly!)
    ui.horizontal_wrapped(|ui| {
        ui.set_max_width(panel_inner_w);
        ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
        let lang = state.lang();
        for &tab in InspectorTab::ALL {
            let disabled = state.recipe.mode == WorkflowMode::LutPlusAnalogOptics
                && matches!(tab, InspectorTab::Film | InspectorTab::Darkroom);
            let active = state.active_tab == tab;
            if pill_button_enabled(ui, &theme, tab.label_for(lang), active, !disabled).clicked() {
                state.active_tab = tab;
                if tab == InspectorTab::Video
                    && state.video.path.is_some()
                    && state.media_mode != MediaMode::Video
                {
                    state.media_mode = MediaMode::Video;
                    state.video.preview_dirty = true;
                }
            }
        }
    });

    ui.add_space(5.0);
    engraved_divider(ui);
    ui.add_space(6.0);

    // Scrollable active tab body locked to panel width so nothing ever overflows horizontally
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let scroll_w = (panel_inner_w - 8.0).max(170.0);
            ui.set_max_width(scroll_w);
            match state.active_tab {
                InspectorTab::Film => film::show(ui, state),
                InspectorTab::Match => action = reference_match::show(ui, state),
                InspectorTab::Double => action = double_exposure::show(ui, state),
                InspectorTab::Optics => action = optics::show(ui, state),
                InspectorTab::Grain => grain::show(ui, state),
                InspectorTab::Darkroom => darkroom::show(ui, state),
                InspectorTab::Frame => frame::show(ui, state),
                InspectorTab::Scanner => scanner::show(ui, state),
                InspectorTab::Defects => defects::show(ui, state),
                InspectorTab::Video => action = video::show(ui, state),
                InspectorTab::Lut => action = lut::show(ui, state),
                InspectorTab::Setup => action = setup::show(ui, state),
            }

            ui.add_space(8.0);
            ui.label(
                RichText::new(state.tr("tab.footer_reset_hint"))
                    .small()
                    .color(theme.c_muted()),
            );
            ui.add_space(12.0);
        });

    action
}
