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

use egui::{CornerRadius, Frame, Margin, Pos2, Rect, ScrollArea, Stroke, Ui, Vec2};
use spektrafilm_studio::{tr, tr_fmt};

use crate::components::{AccordionHeaderAction, module_accordion};
use crate::histogram::{PreviewHistogram, paint_empty_histogram};
use crate::panels::PanelAction;
use crate::state::{AccordionModule, StudioAppState};

/// Render the v1.1.0 Milchglas Right Bar: pinned RGB Histogram well at top
/// followed by 9 scrollable, color-coded accordion modules across 7 module accents.
pub fn show_studio_inspector(
    ui: &mut Ui,
    state: &mut StudioAppState,
    histogram: Option<&PreviewHistogram>,
) -> PanelAction {
    let mut action = PanelAction::None;
    let theme = state.theme.clone();
    let lang = state.lang();
    let panel_inner_w = ui.available_width().max(180.0);
    ui.set_max_width(panel_inner_w);

    // Pinned RGB Histogram at top of Right Bar (never scrolls out of view)
    let hist_w = (panel_inner_w - 4.0).max(160.0);
    let hist_h = 96.0_f32;
    let (hist_rect, _) = ui.allocate_exact_size(Vec2::new(hist_w, hist_h), egui::Sense::hover());
    if let Some(hist) = histogram {
        hist.paint_with_label(ui.painter(), hist_rect, tr(lang, "hist.title"), &theme);
    } else {
        paint_empty_histogram(
            ui.painter(),
            hist_rect,
            tr(lang, "hist.title"),
            tr(lang, "hist.empty"),
            &theme,
        );
    }

    ui.add_space(6.0);

    // Scrollable 9 color-coded accordion modules
    ScrollArea::vertical()
        .id_salt("right_bar_accordions_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let scroll_w = (panel_inner_w - 8.0).max(168.0);
            ui.set_max_width(scroll_w);

            // 1. Film (Amber #E6A94A)
            {
                let m = AccordionModule::Film;
                let expanded = state.expanded_modules.contains(&m);
                let status = state.active_film_display_name();
                let hdr = module_accordion(
                    ui,
                    &theme,
                    m.accent(),
                    m.id_salt(),
                    m.label_for(lang),
                    Some(&status),
                    None,
                    expanded,
                    None,
                    true,
                    tr(lang, "mod.reset_tip"),
                    |ui| {
                        film::show(ui, state);
                    },
                );
                handle_hdr_action(state, m, hdr, None);
            }

            // 2. Optics (Cyan #38B6FF)
            {
                let m = AccordionModule::Optics;
                let expanded = state.expanded_modules.contains(&m);
                let active_any = state.recipe.vintage_bokeh.active
                    || state.recipe.chromatic_aberration.active
                    || state.recipe.runtime.camera.lens_blur_um > 0.01;
                let status = if state.recipe.vintage_bokeh.active {
                    "Helios / Bokeh"
                } else if state.recipe.chromatic_aberration.active {
                    "CA"
                } else {
                    ""
                };
                let hdr = module_accordion(
                    ui,
                    &theme,
                    m.accent(),
                    m.id_salt(),
                    m.label_for(lang),
                    (!status.is_empty()).then_some(status),
                    None,
                    expanded,
                    Some(active_any),
                    true,
                    tr(lang, "mod.reset_tip"),
                    |ui| {
                        let a = optics::show(ui, state);
                        if !matches!(a, PanelAction::None) {
                            action = a;
                        }
                    },
                );
                handle_hdr_action(
                    state,
                    m,
                    hdr,
                    Some(|st: &mut StudioAppState, on: bool| {
                        st.recipe.vintage_bokeh.active = on;
                        if !on {
                            st.focus_pick_mode = false;
                        }
                        st.mark_dirty();
                    }),
                );
            }

            // 3. Grain & Halation (Coral #E45C5C)
            {
                let m = AccordionModule::GrainHalation;
                let expanded = state.expanded_modules.contains(&m);
                let any_on = state.recipe.runtime.film_render.grain.active
                    || state.recipe.runtime.film_render.halation.active;
                let status = match (
                    state.recipe.runtime.film_render.grain.active,
                    state.recipe.runtime.film_render.halation.active,
                ) {
                    (true, true) => Some(tr(lang, "mod.status_grain_hal")),
                    (true, false) => Some(tr(lang, "mod.status_grain")),
                    (false, true) => Some(tr(lang, "mod.status_hal")),
                    (false, false) => None,
                };
                let hdr = module_accordion(
                    ui,
                    &theme,
                    m.accent(),
                    m.id_salt(),
                    m.label_for(lang),
                    status,
                    None,
                    expanded,
                    Some(any_on),
                    true,
                    tr(lang, "mod.reset_tip"),
                    |ui| {
                        grain::show(ui, state);
                    },
                );
                handle_hdr_action(
                    state,
                    m,
                    hdr,
                    Some(|st: &mut StudioAppState, on: bool| {
                        st.recipe.runtime.film_render.grain.active = on;
                        st.recipe.runtime.film_render.halation.active = on;
                        st.mark_dirty();
                    }),
                );
            }

            // 4. Analog Reference Match (Violet #A862F5)
            {
                let m = AccordionModule::ReferenceMatch;
                let expanded = state.expanded_modules.contains(&m);
                let mini_tex = state.reference_thumb_tex.as_ref().map(|t| t.id());
                let status_owned = if state.recipe.reference_grade.active {
                    let name = if state.recipe.reference_grade.reference_name.is_empty() {
                        state.active_film_display_name()
                    } else {
                        state.recipe.reference_grade.reference_name.clone()
                    };
                    Some(tr_fmt(lang, "mod.status_active_name", &[("name", &name)]))
                } else {
                    None
                };
                let hdr = module_accordion(
                    ui,
                    &theme,
                    m.accent(),
                    m.id_salt(),
                    m.label_for(lang),
                    status_owned.as_deref(),
                    mini_tex,
                    expanded,
                    Some(state.recipe.reference_grade.active),
                    true,
                    tr(lang, "mod.reset_tip"),
                    |ui| {
                        let a = reference_match::show(ui, state);
                        if !matches!(a, PanelAction::None) {
                            action = a;
                        }
                    },
                );
                handle_hdr_action(
                    state,
                    m,
                    hdr,
                    Some(|st: &mut StudioAppState, on: bool| {
                        if on {
                            st.recipe.reference_grade.active = true;
                            st.mark_dirty();
                        } else {
                            st.clear_reference_grade();
                        }
                    }),
                );
            }

            // 5. Double Exposure (Violet #A862F5)
            {
                let m = AccordionModule::DoubleExposure;
                let expanded = state.expanded_modules.contains(&m);
                let has_exp2 = state.second_exposure_path.is_some();
                let exp2_name = state
                    .second_exposure_path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().to_string());
                let hdr = module_accordion(
                    ui,
                    &theme,
                    m.accent(),
                    m.id_salt(),
                    m.label_for(lang),
                    if state.recipe.double_exposure.active {
                        exp2_name.as_deref()
                    } else if has_exp2 {
                        Some(tr(lang, "mod.status_ready"))
                    } else {
                        None
                    },
                    state.second_exposure_thumb_tex.as_ref().map(|t| t.id()),
                    expanded,
                    Some(state.recipe.double_exposure.active),
                    true,
                    tr(lang, "mod.reset_tip"),
                    |ui| {
                        let a = double_exposure::show(ui, state);
                        if !matches!(a, PanelAction::None) {
                            action = a;
                        }
                    },
                );
                handle_hdr_action(
                    state,
                    m,
                    hdr,
                    Some(|st: &mut StudioAppState, on: bool| {
                        st.recipe.double_exposure.active = on;
                        st.mark_dirty();
                    }),
                );
            }

            // 6. Lab, Crop & Frame (Emerald #2ECC9E)
            {
                let m = AccordionModule::Frame;
                let expanded = state.expanded_modules.contains(&m);
                let status_owned = if state.recipe.paper_frame.active {
                    Some(state.recipe.paper_frame.preset_id.clone())
                } else if state.recipe.crop.is_active() {
                    Some(tr(lang, "crop.badge").to_string())
                } else if !state.recipe.rotation.is_identity() {
                    Some(format!("{}°", state.recipe.rotation.degrees_cw()))
                } else {
                    None
                };
                let hdr = module_accordion(
                    ui,
                    &theme,
                    m.accent(),
                    m.id_salt(),
                    m.label_for(lang),
                    status_owned.as_deref(),
                    None,
                    expanded,
                    Some(state.recipe.paper_frame.active),
                    true,
                    tr(lang, "mod.reset_tip"),
                    |ui| {
                        frame::show(ui, state);
                    },
                );
                handle_hdr_action(
                    state,
                    m,
                    hdr,
                    Some(|st: &mut StudioAppState, on: bool| {
                        st.recipe.paper_frame.active = on;
                        if on && st.recipe.paper_frame.preset_id == "off" {
                            st.recipe.paper_frame.preset_id = "custom".to_string();
                        }
                        st.mark_dirty();
                    }),
                );
            }

            // 7. Video & Analog VHS (Indigo #6C7AF5) — 7th module accent!
            {
                let m = AccordionModule::VideoVhs;
                let expanded = state.expanded_modules.contains(&m);
                let active_vhs = state.recipe.analog_video.enabled;
                let status = if active_vhs {
                    Some(match state.recipe.analog_video.model {
                        spektrafilm_studio::AnalogVideoModel::VhsPhys => "VHS-Phys",
                        spektrafilm_studio::AnalogVideoModel::NtscRs => "NTSC-RS",
                    })
                } else {
                    None
                };
                let hdr = module_accordion(
                    ui,
                    &theme,
                    m.accent(),
                    m.id_salt(),
                    m.label_for(lang),
                    status,
                    None,
                    expanded,
                    Some(active_vhs),
                    true,
                    tr(lang, "mod.reset_tip"),
                    |ui| {
                        let a = video::show(ui, state);
                        if !matches!(a, PanelAction::None) {
                            action = a;
                        }
                    },
                );
                handle_hdr_action(
                    state,
                    m,
                    hdr,
                    Some(|st: &mut StudioAppState, on: bool| {
                        st.recipe.analog_video.enabled = on;
                        st.mark_dirty();
                    }),
                );
            }

            // 8. Scan & Defects (Silver/Slate #9AA8BC)
            {
                let m = AccordionModule::ScannerDefects;
                let expanded = state.expanded_modules.contains(&m);
                let any_defects = state.recipe.analog_defects.light_leaks.active
                    || state.recipe.analog_defects.scratches.active
                    || state.recipe.scanner_fx.light_noise_amount > 0.005;
                let hdr = module_accordion(
                    ui,
                    &theme,
                    m.accent(),
                    m.id_salt(),
                    m.label_for(lang),
                    any_defects.then_some("FX"),
                    None,
                    expanded,
                    None,
                    true,
                    tr(lang, "mod.reset_tip"),
                    |ui| {
                        scanner::show(ui, state);
                        ui.add_space(6.0);
                        defects::show(ui, state);
                    },
                );
                handle_hdr_action(state, m, hdr, None);
            }

            // 9. LUT & Workflow (Silver/Slate #9AA8BC)
            {
                let m = AccordionModule::Lut;
                let expanded = state.expanded_modules.contains(&m);
                let status_owned = state.recipe.lut.lut_name.clone();
                let hdr = module_accordion(
                    ui,
                    &theme,
                    m.accent(),
                    m.id_salt(),
                    m.label_for(lang),
                    status_owned.as_deref(),
                    None,
                    expanded,
                    None,
                    true,
                    tr(lang, "mod.reset_tip"),
                    |ui| {
                        let a = lut::show(ui, state);
                        if !matches!(a, PanelAction::None) {
                            action = a;
                        }
                    },
                );
                handle_hdr_action(state, m, hdr, None);
            }

            ui.add_space(4.0);
            Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(16, 18, 24, 96))
                .stroke(Stroke::new(1.0_f32, theme.c_glass_border()))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_max_width((scroll_w - 20.0).max(120.0));
                    ui.label(
                        egui::RichText::new(tr(lang, "tab.footer_reset_hint"))
                            .small()
                            .color(theme.c_muted()),
                    );
                });
            let _ = (Pos2::ZERO, Rect::NOTHING);
            ui.add_space(12.0);
        });

    action
}

fn handle_hdr_action(
    state: &mut StudioAppState,
    module: AccordionModule,
    hdr: AccordionHeaderAction,
    on_toggle: Option<fn(&mut StudioAppState, bool)>,
) {
    match hdr {
        AccordionHeaderAction::None => {}
        AccordionHeaderAction::Toggled => state.toggle_module(module),
        AccordionHeaderAction::ResetClicked => state.reset_module(module),
        AccordionHeaderAction::EnableToggled(val) => {
            if let Some(f) = on_toggle {
                f(state, val);
            }
        }
    }
}
