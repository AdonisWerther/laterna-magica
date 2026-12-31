use egui::{ComboBox, RichText, Ui};
use spektrafilm_studio::{
    AppLanguage, CURRENT_APP_VERSION, DEFAULT_UPSTREAM_REPOS, WorkingColorSpace,
    detect_os_language, starter_looks, tr, tr_catalog, tr_fmt,
};

use crate::components::{accent_button, pill_button, pill_button_enabled, section_card, studio_slider_f32};
use crate::panels::PanelAction;
use crate::state::{AppUpdatePhase, StudioAppState};
use crate::theme::StudioThemeConfig;

pub fn show(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let theme = state.theme.clone();
    let lang = state.lang();
    let mut action = PanelAction::None;

    // 0. Language Switcher (Auto OS Language + DE / EN / FR / ES / IT)
    section_card(
        ui,
        &theme,
        tr(lang, "setup.lang_card_title"),
        Some(tr(lang, "setup.lang_card_sub")),
        |ui| {
            let os_code = detect_os_language().upper_code();
            let auto_label = tr_fmt(lang, "setup.lang_auto", &[("code", os_code)]);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                if pill_button(
                    ui,
                    &theme,
                    &auto_label,
                    state.theme.language == AppLanguage::Auto,
                )
                .clicked()
                {
                    state.set_language(AppLanguage::Auto);
                }
                for &choice in AppLanguage::EXPLICIT {
                    if pill_button(
                        ui,
                        &theme,
                        choice.autonym(),
                        state.theme.language == choice,
                    )
                    .clicked()
                    {
                        state.set_language(choice);
                    }
                }
            });
        },
    );

    // 1. Curated Starter Looks
    section_card(
        ui,
        &theme,
        tr(lang, "setup.starter_title"),
        Some(tr(lang, "setup.starter_sub")),
        |ui| {
            let looks = starter_looks();
            for look in &looks {
                let lbl = tr_catalog(
                    lang,
                    &format!("catalog.starter.{}.label", look.id),
                    &look.label,
                );
                let sub = tr_catalog(
                    lang,
                    &format!("catalog.starter.{}.subtitle", look.id),
                    &look.subtitle,
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 3.0);
                    if pill_button(ui, &theme, &lbl, false)
                        .on_hover_text(&sub)
                        .clicked()
                    {
                        let keep_cs = state.recipe.export.output_color_space;
                        let keep_fmt = state.recipe.export.format;
                        let keep_rot = state.recipe.rotation;
                        let keep_crop = state.recipe.crop;
                        state.recipe = look.recipe.clone();
                        state.recipe.export.output_color_space = keep_cs;
                        state.recipe.export.format = keep_fmt;
                        state.recipe.rotation = keep_rot;
                        state.recipe.crop = keep_crop;
                        state.recipe.randomize_defect_seeds();
                        state.mark_dirty();
                        state.status_message =
                            tr_fmt(lang, "status.starter_loaded", &[("name", &lbl)]);
                    }
                    ui.label(RichText::new(&sub).small().color(theme.c_muted()));
                });
                ui.add_space(2.0);
            }
        },
    );

    // 2. User Presets & Cross-Platform Bundle Transfer (Windows <-> Android)
    section_card(
        ui,
        &theme,
        tr(lang, "setup.presets_title"),
        Some(tr(lang, "setup.presets_sub")),
        |ui| {
            ui.horizontal(|ui| {
                ui.label(tr(lang, "setup.look_name"));
                let edit_w = (ui.available_width() - 4.0).max(100.0);
                ui.add(egui::TextEdit::singleline(&mut state.recipe.name).desired_width(edit_w));
            });
            ui.add_space(4.0);
            let selected_label = state
                .selected_preset_id
                .as_deref()
                .and_then(|id| state.presets.iter().find(|p| p.id == id))
                .map(|p| p.name.as_str())
                .unwrap_or(tr(lang, "setup.preset_select_placeholder"));
            let mut load_id: Option<String> = None;
            ComboBox::from_id_salt("setup_preset_combo")
                .selected_text(selected_label)
                .truncate()
                .width((ui.available_width() - 8.0).clamp(110.0, 320.0))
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

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if accent_button(ui, &theme, tr(lang, "setup.preset_save"), true).clicked() {
                    if let Err(e) = state.save_current_preset() {
                        state.error_message = Some(format!("{e:#}"));
                    }
                }
                if pill_button(ui, &theme, tr(lang, "setup.bundle_export"), false).clicked() {
                    action = PanelAction::ExportPresetBundleDialog;
                }
                if pill_button(ui, &theme, tr(lang, "setup.bundle_import"), false).clicked() {
                    action = PanelAction::ImportPresetBundleDialog;
                }
            });
        },
    );

    // 2b. Laterna Magica App Auto-Updater (GitHub Releases)
    section_card(
        ui,
        &theme,
        tr(lang, "setup.app_update_title"),
        Some(tr(lang, "setup.app_update_sub")),
        |ui| {
            ui.label(
                RichText::new(tr_fmt(
                    lang,
                    "setup.app_update_current",
                    &[("ver", CURRENT_APP_VERSION)],
                ))
                .small()
                .color(theme.c_text()),
            );

            let phase_text = match &state.app_update_phase {
                AppUpdatePhase::Idle => tr(lang, "setup.app_update_status_idle").to_string(),
                AppUpdatePhase::Checking => tr(lang, "setup.app_update_status_checking").to_string(),
                AppUpdatePhase::UpToDate => tr_fmt(
                    lang,
                    "setup.app_update_status_uptodate",
                    &[("ver", CURRENT_APP_VERSION)],
                ),
                AppUpdatePhase::Available => {
                    let v = state
                        .app_update_release
                        .as_ref()
                        .map(|r| r.version.as_str())
                        .unwrap_or("?");
                    tr_fmt(lang, "setup.app_update_status_available", &[("ver", v)])
                }
                AppUpdatePhase::Downloading(p) => {
                    let pct = ((p.clamp(0.0, 1.0) * 100.0).round() as u32).to_string();
                    tr_fmt(lang, "setup.app_update_status_downloading", &[("pct", &pct)])
                }
                AppUpdatePhase::ReadyToInstall => {
                    let v = state
                        .app_update_staged
                        .as_ref()
                        .map(|s| s.version.as_str())
                        .or_else(|| state.app_update_release.as_ref().map(|r| r.version.as_str()))
                        .unwrap_or("?");
                    tr_fmt(lang, "setup.app_update_status_ready", &[("ver", v)])
                }
                AppUpdatePhase::Error(err) => {
                    tr_fmt(lang, "setup.app_update_status_error", &[("error", err)])
                }
            };
            let phase_color = match &state.app_update_phase {
                AppUpdatePhase::Available | AppUpdatePhase::ReadyToInstall => theme.c_accent(),
                AppUpdatePhase::Error(_) => egui::Color32::from_rgb(245, 110, 110),
                _ => theme.c_secondary(),
            };
            ui.label(RichText::new(phase_text).small().color(phase_color));

            if let AppUpdatePhase::Downloading(p) = state.app_update_phase {
                ui.add_space(3.0);
                ui.add(
                    egui::ProgressBar::new(p.clamp(0.0, 1.0))
                        .desired_width((ui.available_width() - 8.0).max(120.0))
                        .show_percentage(),
                );
            }

            ui.add_space(4.0);
            if ui
                .checkbox(
                    &mut state.theme.auto_check_app_updates,
                    tr(lang, "setup.app_update_auto_check"),
                )
                .changed()
            {
                state.theme_dirty = true;
            }
            if ui
                .checkbox(
                    &mut state.theme.auto_download_app_updates,
                    tr(lang, "setup.app_update_auto_dl"),
                )
                .changed()
            {
                state.theme_dirty = true;
            }

            if !state.app_update_portable_install && state.app_update_release.is_some() {
                ui.add_space(3.0);
                ui.label(
                    RichText::new(tr(lang, "setup.app_update_dev_hint"))
                        .small()
                        .color(theme.c_muted()),
                );
            }

            ui.add_space(4.0);
            let is_checking = matches!(state.app_update_phase, AppUpdatePhase::Checking);
            let is_downloading = matches!(state.app_update_phase, AppUpdatePhase::Downloading(_));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                if pill_button_enabled(
                    ui,
                    &theme,
                    tr(lang, "setup.app_update_check_btn"),
                    false,
                    !is_checking && !is_downloading,
                )
                .clicked()
                {
                    action = PanelAction::CheckAppUpdate;
                }
                if is_downloading {
                    if pill_button(ui, &theme, tr(lang, "app.cancel"), false).clicked() {
                        action = PanelAction::CancelAppUpdateDownload;
                    }
                } else if matches!(state.app_update_phase, AppUpdatePhase::Available)
                    && state.app_update_portable_install
                {
                    if let Some(ref rel) = state.app_update_release {
                        let lbl = tr_fmt(
                            lang,
                            "setup.app_update_download_btn",
                            &[("ver", &rel.version)],
                        );
                        if accent_button(ui, &theme, &lbl, true).clicked() {
                            action = PanelAction::DownloadAppUpdate;
                        }
                    }
                } else if matches!(state.app_update_phase, AppUpdatePhase::ReadyToInstall) {
                    let v = state
                        .app_update_staged
                        .as_ref()
                        .map(|s| s.version.as_str())
                        .unwrap_or("?");
                    let lbl = tr_fmt(lang, "setup.app_update_install_btn", &[("ver", v)]);
                    if accent_button(ui, &theme, &lbl, state.app_update_portable_install).clicked() {
                        action = PanelAction::ApplyAppUpdateAndRestart;
                    }
                }
                if state.app_update_release.is_some() || state.app_update_staged.is_some() {
                    if pill_button(ui, &theme, tr(lang, "setup.app_update_open_gh"), false).clicked()
                    {
                        action = PanelAction::OpenAppReleaseInBrowser;
                    }
                }
            });
        },
    );

    // 3. Spektrafilm Profile & Version Updater
    section_card(
        ui,
        &theme,
        tr(lang, "setup.updater_title"),
        Some(tr(lang, "setup.updater_sub")),
        |ui| {
            let n_films = state.film_catalog.len().to_string();
            let n_papers = state.print_catalog.len().to_string();
            let n_overrides = state
                .film_catalog
                .iter()
                .chain(state.print_catalog.iter())
                .filter(|p| p.is_user_override)
                .count()
                .to_string();
            ui.label(
                RichText::new(tr_fmt(
                    lang,
                    "setup.updater_counts",
                    &[
                        ("films", &n_films),
                        ("papers", &n_papers),
                        ("overrides", &n_overrides),
                    ],
                ))
                .small()
                .color(theme.c_text()),
            );
            if let Some(ref mf) = state.overlay_manifest {
                ui.label(
                    RichText::new(tr_fmt(
                        lang,
                        "setup.updater_last",
                        &[("source", &mf.source_label)],
                    ))
                    .small()
                    .color(theme.c_secondary()),
                );
            }
            if let Some(ref st) = state.updater_status {
                ui.label(RichText::new(st).small().color(theme.c_accent()));
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if pill_button(ui, &theme, tr(lang, "setup.updater_json"), false)
                    .on_hover_text(tr(lang, "setup.updater_json_tip"))
                    .clicked()
                {
                    action = PanelAction::ImportSpektrafilmJsonDialog;
                }
                if pill_button(ui, &theme, tr(lang, "setup.updater_zip"), false)
                    .on_hover_text(tr(lang, "setup.updater_zip_tip"))
                    .clicked()
                {
                    action = PanelAction::ImportSpektrafilmZipDialog;
                }
                if pill_button(ui, &theme, tr(lang, "setup.updater_dir"), false)
                    .on_hover_text(tr(lang, "setup.updater_dir_tip"))
                    .clicked()
                {
                    action = PanelAction::ImportSpektrafilmDirDialog;
                }
            });

            ui.add_space(6.0);
            ui.label(RichText::new(tr(lang, "setup.updater_source")).small().color(theme.c_muted()));
            ComboBox::from_id_salt("updater_github_repo_combo")
                .selected_text(&state.updater_repo)
                .truncate()
                .width((ui.available_width() - 4.0).max(120.0))
                .show_ui(ui, |ui| {
                    for &(repo, desc) in DEFAULT_UPSTREAM_REPOS {
                        ui.selectable_value(&mut state.updater_repo, repo.to_string(), format!("{repo} — {desc}"));
                    }
                });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if pill_button_enabled(
                    ui,
                    &theme,
                    tr(lang, "setup.updater_check_gh"),
                    false,
                    !state.updater_busy,
                )
                .clicked()
                {
                    action = PanelAction::CheckGithubRelease;
                }
                if let Some(ref rel) = state.updater_remote {
                    let install_lbl = tr_fmt(
                        lang,
                        "setup.updater_install_tag",
                        &[("tag", &rel.tag_name)],
                    );
                    if accent_button(ui, &theme, &install_lbl, !state.updater_busy).clicked() {
                        action = PanelAction::InstallGithubRelease;
                    }
                }
            });

            if state.overlay_manifest.is_some() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if pill_button(ui, &theme, tr(lang, "setup.updater_rollback"), false).clicked() {
                        action = PanelAction::RollbackSpektrafilmOverlay;
                    }
                    if pill_button(ui, &theme, tr(lang, "setup.updater_reset"), false).clicked() {
                        action = PanelAction::ResetSpektrafilmOverlay;
                    }
                });
            }
        },
    );

    // 4. Input Color Space Override & UI Theme Customizer (editable ui_theme.json)
    section_card(
        ui,
        &theme,
        tr(lang, "setup.design_title"),
        Some(tr(lang, "setup.design_sub")),
        |ui| {
            let input_label = match state.recipe.input_color_space_override {
                None => tr(lang, "setup.input_cs_auto"),
                Some(WorkingColorSpace::AdobeRgb) => tr(lang, "setup.input_cs_adobe"),
                Some(WorkingColorSpace::Srgb) => tr(lang, "setup.input_cs_srgb"),
            };
            let mut cs_changed = false;
            ui.label(RichText::new(tr(lang, "setup.input_cs_label")).small().color(theme.c_muted()));
            ComboBox::from_id_salt("input_color_space_combo")
                .selected_text(input_label)
                .truncate()
                .width((ui.available_width() - 4.0).max(120.0))
                .show_ui(ui, |ui| {
                    cs_changed |= ui
                        .selectable_value(&mut state.recipe.input_color_space_override, None, tr(lang, "setup.input_cs_auto"))
                        .changed();
                    cs_changed |= ui
                        .selectable_value(
                            &mut state.recipe.input_color_space_override,
                            Some(WorkingColorSpace::AdobeRgb),
                            tr(lang, "setup.input_cs_adobe"),
                        )
                        .changed();
                    cs_changed |= ui
                        .selectable_value(
                            &mut state.recipe.input_color_space_override,
                            Some(WorkingColorSpace::Srgb),
                            tr(lang, "setup.input_cs_srgb"),
                        )
                        .changed();
                });
            if cs_changed {
                state.mark_dirty();
            }

            ui.add_space(6.0);
            ui.label(RichText::new(tr(lang, "setup.theme_label")).small().color(theme.c_muted()));
            ui.horizontal_wrapped(|ui| {
                let apply_preset = |state: &mut StudioAppState, next: StudioThemeConfig| {
                    let (keep_sh, keep_cs, keep_gl, keep_go, keep_lang, keep_uc, keep_ud) = (
                        state.theme.tactile_shadows,
                        state.theme.canvas_card_shadow,
                        state.theme.glass_ui,
                        state.theme.glass_opacity,
                        state.theme.language,
                        state.theme.auto_check_app_updates,
                        state.theme.auto_download_app_updates,
                    );
                    state.theme = next;
                    state.theme.tactile_shadows = keep_sh;
                    state.theme.canvas_card_shadow = keep_cs;
                    state.theme.glass_ui = keep_gl;
                    state.theme.glass_opacity = keep_go;
                    state.theme.language = keep_lang;
                    state.theme.auto_check_app_updates = keep_uc;
                    state.theme.auto_download_app_updates = keep_ud;
                    state.theme_dirty = true;
                };
                if pill_button(ui, &theme, "Laterna Tactile", state.theme.preset_name == "Laterna Tactile").clicked() {
                    apply_preset(state, StudioThemeConfig::laterna_tactile());
                }
                if pill_button(ui, &theme, "Studio Mint", state.theme.preset_name == "Studio Mint").clicked() {
                    apply_preset(state, StudioThemeConfig::studio_mint());
                }
                if pill_button(ui, &theme, "Leica Graphit", state.theme.preset_name == "Leica Graphit").clicked() {
                    apply_preset(state, StudioThemeConfig::leica_graphite());
                }
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if pill_button(ui, &theme, tr(lang, "setup.glass_mode"), state.theme.glass_ui)
                    .on_hover_text(tr(lang, "setup.glass_mode_tip"))
                    .clicked()
                {
                    state.theme.glass_ui = !state.theme.glass_ui;
                    state.theme_dirty = true;
                }
                if pill_button(ui, &theme, tr(lang, "setup.tactile_shadows"), state.theme.tactile_shadows)
                    .on_hover_text(tr(lang, "setup.tactile_shadows_tip"))
                    .clicked()
                {
                    state.theme.tactile_shadows = !state.theme.tactile_shadows;
                    state.theme_dirty = true;
                }
                if pill_button(ui, &theme, tr(lang, "setup.card_shadow"), state.theme.canvas_card_shadow)
                    .on_hover_text(tr(lang, "setup.card_shadow_tip"))
                    .clicked()
                {
                    state.theme.canvas_card_shadow = !state.theme.canvas_card_shadow;
                    state.theme_dirty = true;
                }
            });

            if state.theme.glass_ui {
                let mut opacity_pct = state.theme.glass_opacity * 100.0;
                if studio_slider_f32(
                    ui,
                    &theme,
                    tr(lang, "setup.glass_opacity"),
                    &mut opacity_pct,
                    45.0..=100.0,
                    78.0,
                    0,
                    " %",
                    tr(lang, "setup.glass_opacity_tip"),
                ) {
                    state.theme.glass_opacity = (opacity_pct / 100.0).clamp(0.45, 1.0);
                    state.theme_dirty = true;
                }
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(tr(lang, "setup.accent_color"));
                if ui.color_edit_button_srgb(&mut state.theme.accent).changed() {
                    state.theme_dirty = true;
                }
                ui.checkbox(&mut state.show_histogram, tr(lang, "setup.live_hist"));
            });

            let mut radius = state.theme.corner_radius as f32;
            if studio_slider_f32(ui, &theme, tr(lang, "setup.corner_radius"), &mut radius, 2.0..=14.0, 9.0, 0, " px", "") {
                state.theme.corner_radius = radius.round() as u8;
                state.theme_dirty = true;
            }
            if studio_slider_f32(ui, &theme, tr(lang, "setup.font_scale"), &mut state.theme.font_scale, 0.85..=1.30, 1.0, 2, "×", "") {
                state.theme_dirty = true;
            }
            if studio_slider_f32(ui, &theme, tr(lang, "setup.panel_width"), &mut state.theme.sidebar_width, 300.0..=460.0, 376.0, 0, " px", "") {
                state.theme_dirty = true;
            }

            ui.horizontal_wrapped(|ui| {
                if pill_button(ui, &theme, tr(lang, "setup.theme_save"), false).clicked() {
                    match state.theme.save(&state.store.ui_theme_path()) {
                        Ok(()) => state.status_message = tr(lang, "status.theme_saved").to_string(),
                        Err(e) => state.error_message = Some(format!("{e:#}")),
                    }
                }
                if pill_button(ui, &theme, tr(lang, "setup.theme_reload"), false).clicked() {
                    state.theme = StudioThemeConfig::load_or_default(&state.store.ui_theme_path());
                    state.theme_dirty = true;
                    state.status_message = tr(lang, "status.theme_reloaded").to_string();
                }
            });
        },
    );

    action
}
