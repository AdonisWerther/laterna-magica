use egui::{ComboBox, RichText, Slider};
use spektrafilm_lut::LutColorSpace;
use spektrafilm_studio::{ExportBackend, ExportFormat, WorkingColorSpace};

use crate::components::ASCII_LOGO_HERO;
use crate::state::StudioAppState;
use crate::theme::{ACCENT_AMBER, TEXT_MUTED};

pub enum DialogAction {
    None,
    StartFullExport,
    StartBatchExport,
    StartS9LutExport,
}

/// Modal dialogs for 100% Full-Res Export, Batch Folder Export, Lumix S9 .cube Export, and About/Licenses.
pub fn show_dialogs(ctx: &egui::Context, state: &mut StudioAppState, busy_export: bool) -> DialogAction {
    let mut action = DialogAction::None;

    if state.show_export_dialog {
        let mut open = true;
        egui::Window::new("Export in 100% Originalauflösung")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if let Some((w, h)) = state.image_dims {
                    ui.label(
                        RichText::new(format!("Ausgabegröße: {w} × {h} px (100% Original – kein Downscaling)"))
                            .strong()
                            .color(ACCENT_AMBER),
                    );
                }
                ui.add_space(6.0);

                ComboBox::from_label("Dateiformat")
                    .selected_text(match state.recipe.export.format {
                        ExportFormat::Jpeg => "JPEG (.jpg)",
                        ExportFormat::Png8 => "PNG 8-Bit (.png)",
                        ExportFormat::Png16 => "PNG 16-Bit (.png)",
                        ExportFormat::Tiff16 => "TIFF 16-Bit (.tif)",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.recipe.export.format, ExportFormat::Jpeg, "JPEG (.jpg)");
                        ui.selectable_value(&mut state.recipe.export.format, ExportFormat::Png8, "PNG 8-Bit (.png)");
                        ui.selectable_value(&mut state.recipe.export.format, ExportFormat::Png16, "PNG 16-Bit (.png)");
                        ui.selectable_value(&mut state.recipe.export.format, ExportFormat::Tiff16, "TIFF 16-Bit (.tif)");
                    });

                if state.recipe.export.format == ExportFormat::Jpeg {
                    ui.add(
                        Slider::new(&mut state.recipe.export.jpeg_quality, 70..=100)
                            .text("JPEG-Qualität"),
                    );
                }

                ComboBox::from_label("Farbraum (+ ICC)")
                    .selected_text(state.recipe.export.output_color_space.display_name())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut state.recipe.export.output_color_space,
                            WorkingColorSpace::AdobeRgb,
                            "Adobe RGB (1998)",
                        );
                        ui.selectable_value(
                            &mut state.recipe.export.output_color_space,
                            WorkingColorSpace::Srgb,
                            "sRGB",
                        );
                    });

                ComboBox::from_label("Rechenkern")
                    .selected_text(match state.recipe.export.backend {
                        ExportBackend::GpuF32 => "GPU Schnell (f32)",
                        ExportBackend::CpuF64 => "CPU Referenz (höchste Präzision)",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.recipe.export.backend, ExportBackend::GpuF32, "GPU Schnell (f32)");
                        ui.selectable_value(&mut state.recipe.export.backend, ExportBackend::CpuF64, "CPU Referenz (höchste Präzision)");
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!busy_export && state.current_image_path.is_some(), egui::Button::new("Speichern unter…"))
                        .clicked()
                    {
                        action = DialogAction::StartFullExport;
                    }
                    if ui.button("Schließen").clicked() {
                        state.show_export_dialog = false;
                    }
                });
            });
        if !open {
            state.show_export_dialog = false;
        }
    }

    if state.show_batch_dialog {
        let mut open = true;
        egui::Window::new("Stapelverarbeitung (Batch)")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("Wendet das aktuelle Rezept auf alle Bilder (RAW/JPG/PNG/TIFF) in 100% Originalauflösung an.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Quellordner wählen…").clicked() {
                        state.batch_input_dir = rfd::FileDialog::new().pick_folder();
                    }
                    let txt = state
                        .batch_input_dir
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "— keiner —".to_string());
                    ui.label(RichText::new(txt).small().color(TEXT_MUTED));
                });
                ui.horizontal(|ui| {
                    if ui.button("Zielordner wählen…").clicked() {
                        state.batch_output_dir = rfd::FileDialog::new().pick_folder();
                    }
                    let txt = state
                        .batch_output_dir
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "— keiner —".to_string());
                    ui.label(RichText::new(txt).small().color(TEXT_MUTED));
                });
                ui.add_space(10.0);
                let ready = !busy_export
                    && state.batch_input_dir.is_some()
                    && state.batch_output_dir.is_some();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(ready, egui::Button::new("Batch starten"))
                        .clicked()
                    {
                        action = DialogAction::StartBatchExport;
                    }
                    if ui.button("Schließen").clicked() {
                        state.show_batch_dialog = false;
                    }
                });
            });
        if !open {
            state.show_batch_dialog = false;
        }
    }

    if state.show_s9_lut_dialog {
        let mut open = true;
        egui::Window::new("Lumix S9 / LUMIX Lab .cube Export")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("Backt den aktuellen Farblook (ohne Korn/Halation) als 33-Punkt Lumix-.cube-Datei.");
                ui.add_space(6.0);
                ComboBox::from_label("Kamera-Basisprofil")
                    .selected_text(match state.s9_export_space {
                        LutColorSpace::VLog => "Panasonic V-Log (#LUMIXPHOTOSTYLE VLOG)",
                        LutColorSpace::Srgb => "Standard / sRGB (#LUMIXPHOTOSTYLE STD)",
                        LutColorSpace::AdobeRgb => "Adobe RGB (#LUMIXPHOTOSTYLE STD)",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.s9_export_space, LutColorSpace::VLog, "Panasonic V-Log (#LUMIXPHOTOSTYLE VLOG)");
                        ui.selectable_value(&mut state.s9_export_space, LutColorSpace::Srgb, "Standard / sRGB (#LUMIXPHOTOSTYLE STD)");
                        ui.selectable_value(&mut state.s9_export_space, LutColorSpace::AdobeRgb, "Adobe RGB (#LUMIXPHOTOSTYLE STD)");
                    });
                ui.add(Slider::new(&mut state.s9_export_size, 17..=33).text("LUT-Größe (S9 = 33)"));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!busy_export, egui::Button::new(".cube exportieren…"))
                        .clicked()
                    {
                        action = DialogAction::StartS9LutExport;
                    }
                    if ui.button("Schließen").clicked() {
                        state.show_s9_lut_dialog = false;
                    }
                });
            });
        if !open {
            state.show_s9_lut_dialog = false;
        }
    }

    if state.show_about_dialog {
        let mut open = true;
        egui::Window::new("Über Laterna Magica")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(ASCII_LOGO_HERO)
                        .monospace()
                        .size(11.5)
                        .color(state.theme.c_accent()),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Laterna Magica")
                        .strong()
                        .size(18.0)
                        .color(state.theme.c_text()),
                );
                ui.label("Physikalische Analogfilm-Dunkelkammer, Fotopapier-Rahmen & Lumix-LUT-Studio (100% Originalauflösung)");
                ui.add_space(6.0);
                ui.label("Film modeling powered by spektrafilm (Andrea Volpato), spektrafilm-rs & Negs (Noah Haasis).");
                ui.label(
                    RichText::new("Software: GNU GPL v3.0  •  Film-/Papierprofile & Spektral-LUTs: CC BY-SA 4.0")
                        .small()
                        .color(TEXT_MUTED),
                );
                ui.label(
                    RichText::new("Tipp: Leertaste = Original vergleichen | Strg+Z = Zurück | Doppelklick = Zoom zurücksetzen")
                        .small()
                        .color(TEXT_MUTED),
                );
            });
        if !open {
            state.show_about_dialog = false;
        }
    }

    action
}
