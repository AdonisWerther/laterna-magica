pub mod darkroom;
pub mod defects;
pub mod film;
pub mod grain;
pub mod lut;
pub mod optics;
pub mod scanner;
pub mod setup;

use egui::{CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use spektrafilm_studio::WorkflowMode;

use crate::components::pill_button;
use crate::panels::PanelAction;
use crate::state::{InspectorTab, StudioAppState};

/// Render the sleek studio right inspector: workflow mode bar + 7 modular category tabs.
pub fn show_studio_inspector(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let mut action = PanelAction::None;
    let theme = state.theme.clone();

    // Workflow mode segmented bar at top of inspector
    Frame::new()
        .fill(theme.c_card())
        .stroke(Stroke::new(1.0_f32, theme.c_border()))
        .corner_radius(CornerRadius::same(theme.corner_radius))
        .inner_margin(Margin::symmetric(6, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                for (mode, label, tip) in [
                    (
                        WorkflowMode::Spektrafilm,
                        "Spektrafilm",
                        "Reine physikalische Analogfilm-Simulation (Film + Papier/Scan)",
                    ),
                    (
                        WorkflowMode::SpektrafilmPlusLut,
                        "Film + LUT",
                        "Spektrafilm kombiniert mit deiner Lumix .cube/.vlt LUT",
                    ),
                    (
                        WorkflowMode::LutPlusAnalogOptics,
                        "LUT + Optik",
                        "Deine Lumix-LUT mit authentischer Halation, Diffusion, Korn & Scanner-Optik",
                    ),
                ] {
                    let active = state.recipe.mode == mode;
                    if pill_button(ui, &theme, label, active)
                        .on_hover_text(tip)
                        .clicked()
                    {
                        state.set_mode(mode);
                    }
                }
            });
        });

    ui.add_space(6.0);

    // 7 compact studio category tabs
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for &tab in InspectorTab::ALL {
            let disabled = state.recipe.mode == WorkflowMode::LutPlusAnalogOptics
                && matches!(tab, InspectorTab::Film | InspectorTab::Darkroom);
            let active = state.active_tab == tab;
            ui.add_enabled_ui(!disabled, |ui| {
                if pill_button(ui, &theme, tab.label(), active).clicked() {
                    state.active_tab = tab;
                }
            });
        }
    });

    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);

    // Scrollable active tab body
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            match state.active_tab {
                InspectorTab::Film => film::show(ui, state),
                InspectorTab::Optics => action = optics::show(ui, state),
                InspectorTab::Grain => grain::show(ui, state),
                InspectorTab::Darkroom => darkroom::show(ui, state),
                InspectorTab::Scanner => scanner::show(ui, state),
                InspectorTab::Defects => defects::show(ui, state),
                InspectorTab::Lut => action = lut::show(ui, state),
                InspectorTab::Setup => action = setup::show(ui, state),
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Doppelklick auf Regler oder ↺ setzt Einzelwert zurück")
                        .small()
                        .color(theme.c_muted()),
                );
            });
            ui.add_space(12.0);
        });

    action
}
