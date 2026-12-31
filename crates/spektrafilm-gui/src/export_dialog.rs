use egui::{ComboBox, RichText, Slider};
use spektrafilm_lut::LutColorSpace;
use spektrafilm_studio::{
    CURRENT_APP_VERSION, ExportBackend, ExportFormat, WorkingColorSpace, tr, tr_fmt,
};

use crate::components::ASCII_LOGO_HERO;
use crate::glass::{GlassBackdrop, paint_frosted_panel};
use crate::panels::PanelAction;
use crate::state::{AppUpdatePhase, MediaMode, StudioAppState};
use crate::tabs::{setup as setup_tab, video as video_tab};
use crate::theme::ACCENT_AMBER;

pub enum DialogAction {
    None,
    StartFullExport,
    StartBatchExport,
    StartS9LutExport,
    StartVideoExport,
    SavePresetAndClose,
    DiscardAndClose,
    DownloadAppUpdate,
    CancelAppUpdateDownload,
    ApplyAppUpdateAndRestart,
    OpenAppReleaseInBrowser,
}

const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(145, 150, 158);

/// Full-workspace Export view for `WorkspaceView::Export` (Photo, Batch & Video export cards).
pub fn show_export_workspace(
    ui: &mut egui::Ui,
    state: &mut StudioAppState,
    backdrop: &GlassBackdrop,
    busy_export: bool,
) -> DialogAction {
    let mut action = DialogAction::None;
    let theme = state.theme.clone();
    let lang = state.lang();
    let outer = ui.available_rect_before_wrap();
    let card_rect = outer.shrink2(egui::Vec2::new(10.0, 6.0));
    paint_frosted_panel(
        ui.painter(),
        card_rect,
        egui::CornerRadius::same(theme.corner_radius.saturating_add(2)),
        backdrop,
        &theme,
    );

    let inner = card_rect.shrink2(egui::Vec2::new(20.0, 16.0));
    ui.allocate_ui_at_rect(inner, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("export_workspace_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let sw = (inner.width() - 10.0).max(200.0);
                ui.set_max_width(sw);

                ui.label(
                    RichText::new(tr(lang, "export.workspace_title"))
                        .heading()
                        .strong()
                        .color(theme.c_text()),
                );
                ui.add_space(10.0);

                // Photo single-file export card
                crate::components::section_card(
                    ui,
                    &theme,
                    tr(lang, "export.dialog_title"),
                    None,
                    |ui| {
                        if let Some((w, h)) = state.image_dims {
                            let (cw, ch) = spektrafilm_studio::transformed_dimensions(
                                w,
                                h,
                                state.recipe.rotation,
                                &state.recipe.crop,
                                false,
                            );
                            let (ow, oh) = if state.recipe.paper_frame.active {
                                spektrafilm_studio::paper_frame::framed_dimensions(
                                    cw,
                                    ch,
                                    &state.recipe.paper_frame,
                                    false,
                                )
                            } else {
                                (cw, ch)
                            };
                            let ws = ow.to_string();
                            let hs = oh.to_string();
                            ui.label(
                                RichText::new(tr_fmt(lang, "export.output_size", &[("w", &ws), ("h", &hs)]))
                                    .strong()
                                    .color(ACCENT_AMBER),
                            );
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new(tr(lang, "export.file_format")).small().color(TEXT_MUTED));
                        ComboBox::from_id_salt("ws_export_fmt")
                            .selected_text(match state.recipe.export.format {
                                ExportFormat::Jpeg => "JPEG (.jpg)",
                                ExportFormat::Png8 => "PNG 8-Bit (.png)",
                                ExportFormat::Png16 => "PNG 16-Bit (.png)",
                                ExportFormat::Tiff16 => "TIFF 16-Bit (.tif)",
                            })
                            .width(220.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.recipe.export.format, ExportFormat::Jpeg, "JPEG (.jpg)");
                                ui.selectable_value(&mut state.recipe.export.format, ExportFormat::Png8, "PNG 8-Bit (.png)");
                                ui.selectable_value(&mut state.recipe.export.format, ExportFormat::Png16, "PNG 16-Bit (.png)");
                                ui.selectable_value(&mut state.recipe.export.format, ExportFormat::Tiff16, "TIFF 16-Bit (.tif)");
                            });
                        if state.recipe.export.format == ExportFormat::Jpeg {
                            ui.add(
                                Slider::new(&mut state.recipe.export.jpeg_quality, 70..=100)
                                    .text(tr(lang, "export.jpeg_quality")),
                            );
                        }
                        ui.label(RichText::new(tr(lang, "export.color_space")).small().color(TEXT_MUTED));
                        ComboBox::from_id_salt("ws_export_cs")
                            .selected_text(state.recipe.export.output_color_space.display_name())
                            .width(220.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.recipe.export.output_color_space, WorkingColorSpace::AdobeRgb, "Adobe RGB (1998)");
                                ui.selectable_value(&mut state.recipe.export.output_color_space, WorkingColorSpace::Srgb, "sRGB");
                            });
                        ui.label(RichText::new(tr(lang, "export.backend")).small().color(TEXT_MUTED));
                        ComboBox::from_id_salt("ws_export_backend")
                            .selected_text(match state.recipe.export.backend {
                                ExportBackend::GpuF32 => tr(lang, "export.backend_gpu"),
                                ExportBackend::CpuF64 => tr(lang, "export.backend_cpu"),
                            })
                            .width(220.0)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut state.recipe.export.backend, ExportBackend::GpuF32, tr(lang, "export.backend_gpu"));
                                ui.selectable_value(&mut state.recipe.export.backend, ExportBackend::CpuF64, tr(lang, "export.backend_cpu"));
                            });
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            if state.media_mode == MediaMode::Video {
                                let ready = !busy_export
                                    && !state.video.exporting
                                    && state.video.path.is_some()
                                    && state.video.info.is_some();
                                if crate::components::accent_button(ui, &theme, tr(lang, "video.export_start"), ready).clicked() {
                                    action = DialogAction::StartVideoExport;
                                }
                            } else {
                                let ready = !busy_export && state.current_image_path.is_some();
                                if crate::components::accent_button(ui, &theme, tr(lang, "export.save_as"), ready).clicked() {
                                    action = DialogAction::StartFullExport;
                                }
                            }
                            if crate::components::pill_button(ui, &theme, tr(lang, "export.batch_title"), false).clicked() {
                                state.show_batch_dialog = true;
                            }
                            if crate::components::pill_button(ui, &theme, tr(lang, "export.s9_title"), false).clicked() {
                                state.show_s9_lut_dialog = true;
                            }
                        });
                    },
                );

                // Video encoder card when a video is loaded
                if state.media_mode == MediaMode::Video || state.video.path.is_some() {
                    crate::components::section_card(
                        ui,
                        &theme,
                        tr(lang, "video.export_dialog_title"),
                        Some(tr(lang, "video.export_dialog_desc")),
                        |ui| {
                            let _ = video_tab::show_encoder_controls(ui, state);
                        },
                    );
                }

                ui.add_space(12.0);
            });
    });

    action
}

/// Modal frosted Setup & Updates window (`state.show_setup_dialog`).
pub fn show_setup_modal(ctx: &egui::Context, state: &mut StudioAppState) -> PanelAction {
    if !state.show_setup_dialog {
        return PanelAction::None;
    }
    let mut panel_action = PanelAction::None;
    let lang = state.lang();
    let mut open = true;
    egui::Window::new(tr(lang, "setup.modal_title"))
        .id(egui::Id::new("setup_modal_window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([460.0, 580.0])
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("setup_modal_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let sw = (ui.available_width() - 8.0).max(200.0);
                    ui.set_max_width(sw);
                    panel_action = setup_tab::show(ui, state);
                });
        });
    if !open {
        state.show_setup_dialog = false;
    }
    panel_action
}

/// Modal dialogs for 100% Full-Res Export, Batch Folder Export, Lumix S9 .cube Export, About/Licenses,
/// and unsaved-changes close confirmation.
pub fn show_dialogs(ctx: &egui::Context, state: &mut StudioAppState, busy_export: bool) -> DialogAction {
    let mut action = DialogAction::None;
    let lang = state.lang();
    let export_running = busy_export || state.video.exporting;

    if state.show_export_dialog {
        let mut open = true;
        egui::Window::new(tr(lang, "export.dialog_title"))
            .id(egui::Id::new("export_dialog_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if let Some((w, h)) = state.image_dims {
                    let (cw, ch) = spektrafilm_studio::transformed_dimensions(
                        w,
                        h,
                        state.recipe.rotation,
                        &state.recipe.crop,
                        false,
                    );
                    let (ow, oh) = if state.recipe.paper_frame.active {
                        spektrafilm_studio::paper_frame::framed_dimensions(
                            cw,
                            ch,
                            &state.recipe.paper_frame,
                            false,
                        )
                    } else {
                        (cw, ch)
                    };
                    let ws = ow.to_string();
                    let hs = oh.to_string();
                    ui.label(
                        RichText::new(tr_fmt(lang, "export.output_size", &[("w", &ws), ("h", &hs)]))
                            .strong()
                            .color(ACCENT_AMBER),
                    );
                }
                ui.add_space(6.0);

                ComboBox::from_label(tr(lang, "export.file_format"))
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
                            .text(tr(lang, "export.jpeg_quality")),
                    );
                }

                ComboBox::from_label(tr(lang, "export.color_space"))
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

                ComboBox::from_label(tr(lang, "export.backend"))
                    .selected_text(match state.recipe.export.backend {
                        ExportBackend::GpuF32 => tr(lang, "export.backend_gpu"),
                        ExportBackend::CpuF64 => tr(lang, "export.backend_cpu"),
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut state.recipe.export.backend,
                            ExportBackend::GpuF32,
                            tr(lang, "export.backend_gpu"),
                        );
                        ui.selectable_value(
                            &mut state.recipe.export.backend,
                            ExportBackend::CpuF64,
                            tr(lang, "export.backend_cpu"),
                        );
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !busy_export && state.current_image_path.is_some(),
                            egui::Button::new(tr(lang, "export.save_as")),
                        )
                        .clicked()
                    {
                        action = DialogAction::StartFullExport;
                    }
                    if ui.button(tr(lang, "app.close")).clicked() {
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
        egui::Window::new(tr(lang, "export.batch_title"))
            .id(egui::Id::new("batch_dialog_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(tr(lang, "export.batch_desc"));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(tr(lang, "export.batch_src_btn")).clicked() {
                        state.batch_input_dir = rfd::FileDialog::new().pick_folder();
                    }
                    let txt = state
                        .batch_input_dir
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| tr(lang, "export.batch_none").to_string());
                    ui.label(RichText::new(txt).small().color(TEXT_MUTED));
                });
                ui.horizontal(|ui| {
                    if ui.button(tr(lang, "export.batch_dst_btn")).clicked() {
                        state.batch_output_dir = rfd::FileDialog::new().pick_folder();
                    }
                    let txt = state
                        .batch_output_dir
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| tr(lang, "export.batch_none").to_string());
                    ui.label(RichText::new(txt).small().color(TEXT_MUTED));
                });
                ui.add_space(10.0);
                let ready = !busy_export
                    && state.batch_input_dir.is_some()
                    && state.batch_output_dir.is_some();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(ready, egui::Button::new(tr(lang, "export.batch_start")))
                        .clicked()
                    {
                        action = DialogAction::StartBatchExport;
                    }
                    if ui.button(tr(lang, "app.close")).clicked() {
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
        egui::Window::new(tr(lang, "export.s9_title"))
            .id(egui::Id::new("s9_lut_dialog_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(tr(lang, "export.s9_desc"));
                ui.add_space(6.0);
                ComboBox::from_label(tr(lang, "export.s9_base"))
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
                ui.add(Slider::new(&mut state.s9_export_size, 17..=33).text(tr(lang, "export.s9_size")));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!busy_export, egui::Button::new(tr(lang, "export.s9_btn")))
                        .clicked()
                    {
                        action = DialogAction::StartS9LutExport;
                    }
                    if ui.button(tr(lang, "app.close")).clicked() {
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
        egui::Window::new(tr(lang, "export.about_title"))
            .id(egui::Id::new("about_dialog_window"))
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
                    RichText::new(concat!("Laterna Magica v", env!("CARGO_PKG_VERSION")))
                        .strong()
                        .size(18.0)
                        .color(state.theme.c_text()),
                );
                ui.label(tr(lang, "export.about_sub"));
                ui.add_space(6.0);
                ui.label(tr(lang, "export.about_credits"));
                ui.label(
                    RichText::new(tr(lang, "export.about_license"))
                        .small()
                        .color(TEXT_MUTED),
                );
                ui.label(
                    RichText::new(tr(lang, "export.about_shortcuts"))
                        .small()
                        .color(TEXT_MUTED),
                );
            });
        if !open {
            state.show_about_dialog = false;
        }
    }

    if state.video.show_export_dialog {
        let mut open = true;
        egui::Window::new(tr(lang, "video.export_dialog_title"))
            .id(egui::Id::new("video_export_dialog_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(tr(lang, "video.export_dialog_desc"));
                if let (Some(path), Some(info)) = (&state.video.path, &state.video.info) {
                    let fname = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    ui.add_space(3.0);
                    let (eff_w, eff_h) = spektrafilm_studio::transformed_dimensions(
                        info.width,
                        info.height,
                        state.recipe.rotation,
                        &state.recipe.crop,
                        true,
                    );
                    let dims_info = if (eff_w, eff_h) != (info.width, info.height) {
                        format!("{}×{} → {}×{} px", info.width, info.height, eff_w, eff_h)
                    } else {
                        format!("{}×{} px", info.width, info.height)
                    };
                    ui.label(
                        RichText::new(format!(
                            "{} · {} · {:.3} fps",
                            fname,
                            dims_info,
                            info.fps.as_f64()
                        ))
                        .small()
                        .color(TEXT_MUTED),
                    );
                    let range = state.video.trim_range();
                    let frame_count = range.frame_count.unwrap_or(0);
                    let trim_txt = tr(lang, "video.export_dialog_range")
                        .replace("{start}", &(range.start_frame + 1).to_string())
                        .replace("{count}", &frame_count.to_string());
                    ui.label(RichText::new(trim_txt).small().color(TEXT_MUTED));
                }
                ui.add_space(8.0);
                let _ = video_tab::show_encoder_controls(ui, state);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let ready = !busy_export
                        && !state.video.exporting
                        && state.video.path.is_some()
                        && state.video.info.is_some();
                    if ui
                        .add_enabled(ready, egui::Button::new(tr(lang, "video.export_start")))
                        .clicked()
                    {
                        action = DialogAction::StartVideoExport;
                    }
                    if ui.button(tr(lang, "app.close")).clicked() {
                        state.video.show_export_dialog = false;
                    }
                });
            });
        if !open {
            state.video.show_export_dialog = false;
        }
    }

    if state.show_close_confirm_dialog {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            state.show_close_confirm_dialog = false;
        } else {
            let mut open = true;
            let has_unsaved = state.has_unsaved_changes();
            egui::Window::new(tr(lang, "dialog.close_title"))
                .id(egui::Id::new("close_confirm_dialog_window"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_max_width(420.0);
                    let body_key = if export_running {
                        "dialog.close_export_running"
                    } else {
                        "dialog.close_unsaved_body"
                    };
                    ui.label(tr(lang, body_key));
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                !export_running && has_unsaved,
                                egui::Button::new(tr(lang, "dialog.close_save_preset")),
                            )
                            .clicked()
                        {
                            action = DialogAction::SavePresetAndClose;
                        }
                        let discard_key = if export_running {
                            "dialog.close_abort_and_quit"
                        } else {
                            "dialog.close_discard"
                        };
                        if ui.button(tr(lang, discard_key)).clicked() {
                            action = DialogAction::DiscardAndClose;
                        }
                        if ui.button(tr(lang, "app.cancel")).clicked() {
                            state.show_close_confirm_dialog = false;
                        }
                    });
                });
            if !open {
                state.show_close_confirm_dialog = false;
            }
        }
    }

    if state.show_app_update_dialog {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            state.show_app_update_dialog = false;
        } else {
            let mut open = true;
            egui::Window::new(tr(lang, "dialog.app_update_title"))
                .id(egui::Id::new("app_update_dialog_window"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_max_width(440.0);
                    let new_ver = state
                        .app_update_staged
                        .as_ref()
                        .map(|s| s.version.as_str())
                        .or_else(|| state.app_update_release.as_ref().map(|r| r.version.as_str()))
                        .unwrap_or(CURRENT_APP_VERSION);
                    ui.label(
                        RichText::new(tr_fmt(
                            lang,
                            "dialog.app_update_version",
                            &[("old", CURRENT_APP_VERSION), ("new", new_ver)],
                        ))
                        .strong()
                        .color(ACCENT_AMBER),
                    );

                    if let Some(ref staged) = state.app_update_staged {
                        let short_sha = &staged.sha256[..staged.sha256.len().min(16)];
                        ui.label(
                            RichText::new(tr_fmt(
                                lang,
                                "dialog.app_update_sha_ok",
                                &[("sha", short_sha)],
                            ))
                            .small()
                            .color(state.theme.c_secondary()),
                        );
                    }

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr(lang, "dialog.app_update_user_safe"))
                            .small()
                            .color(TEXT_MUTED),
                    );

                    if let AppUpdatePhase::Downloading(p) = state.app_update_phase {
                        ui.add_space(6.0);
                        ui.add(
                            egui::ProgressBar::new(p.clamp(0.0, 1.0))
                                .desired_width(380.0)
                                .show_percentage(),
                        );
                    }

                    let notes = state
                        .app_update_staged
                        .as_ref()
                        .map(|s| s.release_notes.as_str())
                        .or_else(|| state.app_update_release.as_ref().map(|r| r.body.as_str()))
                        .unwrap_or("");
                    ui.add_space(6.0);
                    ui.label(RichText::new(tr(lang, "dialog.app_update_notes")).small().strong());
                    egui::ScrollArea::vertical()
                        .id_salt("app_update_notes_scroll")
                        .max_height(180.0)
                        .show(ui, |ui| {
                            let display_notes = if notes.trim().is_empty() {
                                tr(lang, "dialog.app_update_no_notes")
                            } else {
                                notes.trim()
                            };
                            ui.label(RichText::new(display_notes).small());
                        });

                    if export_running {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(tr(lang, "dialog.app_update_export_busy"))
                                .small()
                                .color(egui::Color32::from_rgb(245, 165, 95)),
                        );
                    } else if state.has_unsaved_changes() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(tr(lang, "dialog.app_update_unsaved_warn"))
                                .small()
                                .color(egui::Color32::from_rgb(245, 165, 95)),
                        );
                    }

                    if !state.app_update_portable_install {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(tr(lang, "setup.app_update_dev_hint"))
                                .small()
                                .color(TEXT_MUTED),
                        );
                    }

                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        match state.app_update_phase {
                            AppUpdatePhase::Downloading(_) => {
                                if ui.button(tr(lang, "app.cancel")).clicked() {
                                    action = DialogAction::CancelAppUpdateDownload;
                                }
                            }
                            AppUpdatePhase::ReadyToInstall => {
                                let lbl = tr_fmt(
                                    lang,
                                    "setup.app_update_install_btn",
                                    &[("ver", new_ver)],
                                );
                                if ui
                                    .add_enabled(
                                        state.app_update_portable_install && !export_running,
                                        egui::Button::new(lbl),
                                    )
                                    .clicked()
                                {
                                    action = DialogAction::ApplyAppUpdateAndRestart;
                                }
                            }
                            AppUpdatePhase::Available => {
                                if state.app_update_portable_install {
                                    let lbl = tr_fmt(
                                        lang,
                                        "setup.app_update_download_btn",
                                        &[("ver", new_ver)],
                                    );
                                    if ui.button(lbl).clicked() {
                                        action = DialogAction::DownloadAppUpdate;
                                    }
                                }
                            }
                            _ => {}
                        }
                        if state.app_update_release.is_some() || state.app_update_staged.is_some() {
                            if ui.button(tr(lang, "setup.app_update_open_gh")).clicked() {
                                action = DialogAction::OpenAppReleaseInBrowser;
                            }
                        }
                        if ui.button(tr(lang, "app.close")).clicked() {
                            state.show_app_update_dialog = false;
                        }
                    });
                });
            if !open {
                state.show_app_update_dialog = false;
            }
        }
    }

    action
}
