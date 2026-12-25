use egui::{ComboBox, RichText, Slider, Ui};
use spektrafilm_lut::LutColorSpace;
use spektrafilm_studio::{LutPlacement, WorkflowMode};

use crate::state::StudioAppState;
use crate::theme::{ACCENT_AMBER, TEXT_MUTED};

pub enum PanelAction {
    None,
    ImportLutDialog,
    ImportPresetBundleDialog,
    ExportPresetBundleDialog,
    OpenS9LutExportDialog,
}

/// Focused darkroom right sidebar (~12 core sliders + collapsed Expert drawer).
pub fn show_right_panel(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let mut action = PanelAction::None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.set_min_width(310.0);

        // Workflow Mode selector
        ui.label(RichText::new("WORKFLOW-MODUS").strong().color(ACCENT_AMBER));
        ui.horizontal_wrapped(|ui| {
            let mut mode = state.recipe.mode;
            ui.radio_value(&mut mode, WorkflowMode::Spektrafilm, "Spektrafilm");
            ui.radio_value(&mut mode, WorkflowMode::SpektrafilmPlusLut, "Film + LUT");
            ui.radio_value(&mut mode, WorkflowMode::LutPlusAnalogOptics, "LUT + Optik");
            state.set_mode(mode);
        });
        ui.add_space(4.0);
        ui.separator();

        // 1. Preset / Look
        egui::CollapsingHeader::new(RichText::new("1. Preset / Look").strong())
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut state.recipe.name);
                });
                let selected_label = state
                    .selected_preset_id
                    .as_deref()
                    .and_then(|id| state.presets.iter().find(|p| p.id == id))
                    .map(|p| p.name.as_str())
                    .unwrap_or("— Gespeichertes Preset wählen —");
                let mut load_id: Option<String> = None;
                ComboBox::from_id_salt("preset_combo")
                    .selected_text(selected_label)
                    .width(280.0)
                    .show_ui(ui, |ui| {
                        for p in &state.presets {
                            if ui
                                .selectable_label(
                                    state.selected_preset_id.as_deref() == Some(p.id.as_str()),
                                    &p.name,
                                )
                                .clicked()
                            {
                                load_id = Some(p.id.clone());
                            }
                        }
                    });
                if let Some(id) = load_id {
                    if let Err(e) = state.load_preset_by_id(&id) {
                        state.error_message = Some(format!("{e:#}"));
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Preset speichern").clicked() {
                        if let Err(e) = state.save_current_preset() {
                            state.error_message = Some(format!("{e:#}"));
                        }
                    }
                    if ui.button("Bundle Export").on_hover_text("Exportiert Rezept + LUT als .sfpreset.zip für Android/PC").clicked() {
                        action = PanelAction::ExportPresetBundleDialog;
                    }
                    if ui.button("Import").clicked() {
                        action = PanelAction::ImportPresetBundleDialog;
                    }
                });
            });

        // 2. Film & Papier (Modes 1 & 2)
        if state.recipe.mode != WorkflowMode::LutPlusAnalogOptics {
            egui::CollapsingHeader::new(RichText::new("2. Film & Papier").strong())
                .default_open(true)
                .show(ui, |ui| {
                    let mut changed = false;
                    ComboBox::from_label("Film")
                        .selected_text(&state.recipe.film_profile)
                        .width(210.0)
                        .show_ui(ui, |ui| {
                            for f in &state.film_profiles {
                                if ui
                                    .selectable_value(&mut state.recipe.film_profile, f.clone(), f)
                                    .changed()
                                {
                                    state.recipe.print_profile = None;
                                    changed = true;
                                }
                            }
                        });

                    if ui
                        .checkbox(&mut state.recipe.scan_film, "Negativ direkt scannen (ohne Papier)")
                        .changed()
                    {
                        changed = true;
                    }

                    if !state.recipe.scan_film {
                        let paper_label = state
                            .recipe
                            .print_profile
                            .as_deref()
                            .unwrap_or("Auto (Standard-Papier)");
                        ComboBox::from_label("Papier")
                            .selected_text(paper_label)
                            .width(210.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(state.recipe.print_profile.is_none(), "Auto (Standard-Papier)")
                                    .clicked()
                                {
                                    state.recipe.print_profile = None;
                                    changed = true;
                                }
                                for p in &state.print_profiles {
                                    if ui
                                        .selectable_label(
                                            state.recipe.print_profile.as_deref() == Some(p.as_str()),
                                            p,
                                        )
                                        .clicked()
                                    {
                                        state.recipe.print_profile = Some(p.clone());
                                        changed = true;
                                    }
                                }
                            });
                    }

                    changed |= ui
                        .add(
                            Slider::new(&mut state.recipe.runtime.camera.exposure_compensation_ev, -3.0..=3.0)
                                .text("Belichtung (EV)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            Slider::new(&mut state.recipe.runtime.enlarger.y_filter_shift, -30.0..=30.0)
                                .text("Wärme (Y-Filter)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            Slider::new(&mut state.recipe.runtime.enlarger.m_filter_shift, -30.0..=30.0)
                                .text("Tint (M-Filter)"),
                        )
                        .changed();

                    if changed {
                        state.mark_dirty();
                    }
                });
        }

        // 3. Lumix LUT
        egui::CollapsingHeader::new(RichText::new("3. Lumix LUT (.cube / .vlt)").strong())
            .default_open(state.recipe.mode != WorkflowMode::Spektrafilm)
            .show(ui, |ui| {
                let mut changed = false;
                if state.recipe.mode != WorkflowMode::Spektrafilm {
                    let lut_label = state
                        .recipe
                        .lut
                        .lut_name
                        .as_deref()
                        .or(state.recipe.lut.lut_id.as_deref())
                        .unwrap_or("— Keine LUT gewählt —");
                    ComboBox::from_label("LUT")
                        .selected_text(lut_label)
                        .width(210.0)
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(state.recipe.lut.lut_id.is_none(), "Keine").clicked() {
                                state.recipe.lut.lut_id = None;
                                state.recipe.lut.lut_name = None;
                                changed = true;
                            }
                            for l in &state.luts {
                                if ui
                                    .selectable_label(
                                        state.recipe.lut.lut_id.as_deref() == Some(l.id.as_str()),
                                        format!("{} ({}³)", l.display_name, l.size),
                                    )
                                    .clicked()
                                {
                                    state.recipe.lut.lut_id = Some(l.id.clone());
                                    state.recipe.lut.lut_name = Some(l.display_name.clone());
                                    state.recipe.lut.input_space = l.detected_space;
                                    changed = true;
                                }
                            }
                        });

                    let mut pct = state.recipe.lut.strength * 100.0;
                    if ui.add(Slider::new(&mut pct, 0.0..=100.0).text("Stärke %")).changed() {
                        state.recipe.lut.strength = pct / 100.0;
                        changed = true;
                    }

                    ComboBox::from_label("LUT-Raum")
                        .selected_text(match state.recipe.lut.input_space {
                            LutColorSpace::Srgb => "Standard / sRGB",
                            LutColorSpace::AdobeRgb => "Adobe RGB",
                            LutColorSpace::VLog => "Panasonic V-Log",
                        })
                        .show_ui(ui, |ui| {
                            changed |= ui
                                .selectable_value(&mut state.recipe.lut.input_space, LutColorSpace::Srgb, "Standard / sRGB")
                                .changed();
                            changed |= ui
                                .selectable_value(&mut state.recipe.lut.input_space, LutColorSpace::AdobeRgb, "Adobe RGB")
                                .changed();
                            changed |= ui
                                .selectable_value(&mut state.recipe.lut.input_space, LutColorSpace::VLog, "Panasonic V-Log")
                                .changed();
                        });

                    if state.recipe.mode == WorkflowMode::SpektrafilmPlusLut {
                        ui.horizontal(|ui| {
                            ui.label("Position:");
                            changed |= ui
                                .radio_value(&mut state.recipe.lut.placement, LutPlacement::PostFilm, "Nach Film")
                                .changed();
                            changed |= ui
                                .radio_value(&mut state.recipe.lut.placement, LutPlacement::PreFilm, "Vor Film")
                                .changed();
                        });
                    }
                } else {
                    ui.label(
                        RichText::new("Tipp: Wechsle oben auf 'Film + LUT' oder 'LUT + Optik', um deine Lumix-LUT anzuwenden.")
                            .small()
                            .color(TEXT_MUTED),
                    );
                }

                ui.horizontal(|ui| {
                    if ui.button(".cube / .vlt laden…").clicked() {
                        action = PanelAction::ImportLutDialog;
                    }
                    if ui.button("S9 .cube Export…").clicked() {
                        action = PanelAction::OpenS9LutExportDialog;
                    }
                });

                if changed {
                    state.mark_dirty();
                }
            });

        // 4. Analog-Textur & KI-Kunst-Vorbereitung
        egui::CollapsingHeader::new(RichText::new("4. Analog-Textur & Optik").strong())
            .default_open(true)
            .show(ui, |ui| {
                let mut changed = false;

                if state.recipe.mode == WorkflowMode::LutPlusAnalogOptics {
                    changed |= ui
                        .add(
                            Slider::new(&mut state.recipe.runtime.camera.exposure_compensation_ev, -3.0..=3.0)
                                .text("Belichtung (EV)"),
                        )
                        .changed();
                }

                changed |= ui
                    .checkbox(&mut state.recipe.runtime.film_render.grain.active, "Physikalisches Filmkorn")
                    .changed();
                if state.recipe.runtime.film_render.grain.active {
                    let mut area = state.recipe.runtime.film_render.grain.agx_particle_area_um2 as f32;
                    if ui
                        .add(Slider::new(&mut area, 0.05_f32..=1.2_f32).text("Korngröße"))
                        .changed()
                    {
                        state.recipe.runtime.film_render.grain.agx_particle_area_um2 = area as f64;
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label("Format:");
                        for (label, mm) in [("Halb", 24.0_f32), ("35mm", 35.0), ("120", 56.0)] {
                            if ui
                                .selectable_label(
                                    (state.recipe.runtime.camera.film_format_mm - mm).abs() < 1.0,
                                    label,
                                )
                                .clicked()
                            {
                                state.recipe.runtime.camera.film_format_mm = mm;
                                changed = true;
                            }
                        }
                    });
                }

                changed |= ui
                    .checkbox(&mut state.recipe.runtime.film_render.halation.active, "Halation (Lichthof)")
                    .changed();
                if state.recipe.runtime.film_render.halation.active {
                    let mut hal = state.recipe.runtime.film_render.halation.halation_amount as f32;
                    if ui
                        .add(Slider::new(&mut hal, 0.0_f32..=2.5_f32).text("Halation-Stärke"))
                        .changed()
                    {
                        state.recipe.runtime.film_render.halation.halation_amount = hal as f64;
                        changed = true;
                    }
                }

                changed |= ui
                    .checkbox(
                        &mut state.recipe.runtime.camera.diffusion_filter.active,
                        "Black Pro Mist (Glow)",
                    )
                    .changed();
                if state.recipe.runtime.camera.diffusion_filter.active {
                    changed |= ui
                        .add(
                            Slider::new(&mut state.recipe.runtime.camera.diffusion_filter.strength, 0.0..=1.0)
                                .text("Glow-Stärke"),
                        )
                        .changed();
                }

                ui.separator();
                ui.label(RichText::new("S24-JPG & KI-Kunst Glättung").small().color(TEXT_MUTED));
                changed |= ui
                    .add(
                        Slider::new(&mut state.recipe.preconditioning.softening_sigma, 0.0..=2.0)
                            .text("Entschärfung"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        Slider::new(&mut state.recipe.preconditioning.highlight_headroom, 0.0..=1.0)
                            .text("Spitzlicht-Schutz"),
                    )
                    .changed();

                if changed {
                    state.mark_dirty();
                }
            });

        // Collapsed Expert parameters (keeps main UI clean & Darktable-free!)
        egui::CollapsingHeader::new(RichText::new("Experten-Parameter").color(TEXT_MUTED))
            .default_open(false)
            .show(ui, |ui| {
                let mut changed = false;
                changed |= ui
                    .checkbox(&mut state.recipe.runtime.camera.auto_exposure, "Auto-Belichtung (Film)")
                    .changed();
                changed |= ui
                    .checkbox(&mut state.recipe.runtime.film_render.dir_couplers.active, "DIR-Coupler")
                    .changed();
                if state.recipe.runtime.film_render.dir_couplers.active {
                    let mut amt = state.recipe.runtime.film_render.dir_couplers.amount as f32;
                    if ui
                        .add(Slider::new(&mut amt, 0.0_f32..=2.0_f32).text("Coupler-Stärke"))
                        .changed()
                    {
                        state.recipe.runtime.film_render.dir_couplers.amount = amt as f64;
                        changed = true;
                    }
                }
                changed |= ui
                    .add(
                        Slider::new(&mut state.recipe.runtime.enlarger.preflash_exposure, 0.0..=0.15)
                            .text("Papier-Preflash"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        Slider::new(&mut state.recipe.runtime.scanner.unsharp_mask[1], 0.0..=2.0)
                            .text("Scanner-Schärfe"),
                    )
                    .changed();
                changed |= ui
                    .checkbox(&mut state.recipe.runtime.film_render.grain.monochrome, "Monochrom-Korn")
                    .changed();
                if changed {
                    state.mark_dirty();
                }
            });
    });

    action
}
