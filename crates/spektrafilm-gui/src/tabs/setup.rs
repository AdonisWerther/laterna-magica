use egui::{ComboBox, RichText, Ui};
use spektrafilm_studio::{DEFAULT_UPSTREAM_REPOS, WorkingColorSpace, starter_looks};

use crate::components::{accent_button, pill_button, section_card, studio_slider_f32};
use crate::panels::PanelAction;
use crate::state::StudioAppState;
use crate::theme::StudioThemeConfig;

pub fn show(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    let theme = state.theme.clone();
    let mut action = PanelAction::None;

    // 1. Curated Starter Looks
    section_card(
        ui,
        &theme,
        "Starter-Looks (1-Klick Vorlagen)",
        Some("Kuratierte Kombinationen aus Film, Format (Super 8, 16mm, 35mm, 6×7) & Scanner."),
        |ui| {
            let looks = starter_looks();
            for look in &looks {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 3.0);
                    if pill_button(ui, &theme, &look.label, false)
                        .on_hover_text(&look.subtitle)
                        .clicked()
                    {
                        let keep_cs = state.recipe.export.output_color_space;
                        let keep_fmt = state.recipe.export.format;
                        state.recipe = look.recipe.clone();
                        state.recipe.export.output_color_space = keep_cs;
                        state.recipe.export.format = keep_fmt;
                        state.recipe.randomize_defect_seeds();
                        state.mark_dirty();
                        state.status_message = format!("Starter-Look geladen: {}", look.label);
                    }
                    ui.label(RichText::new(&look.subtitle).small().color(theme.c_muted()));
                });
                ui.add_space(2.0);
            }
        },
    );

    // 2. User Presets & Cross-Platform Bundle Transfer (Windows <-> Android)
    section_card(
        ui,
        &theme,
        "Eigene Presets & Android-Transfer",
        Some("Speichere deine Looks oder tausche .sfpreset.zip Bundles inkl. LUT mit der Android-App."),
        |ui| {
            ui.horizontal(|ui| {
                ui.label("Look-Name:");
                let edit_w = (ui.available_width() - 4.0).max(100.0);
                ui.add(egui::TextEdit::singleline(&mut state.recipe.name).desired_width(edit_w));
            });
            ui.add_space(4.0);
            let selected_label = state
                .selected_preset_id
                .as_deref()
                .and_then(|id| state.presets.iter().find(|p| p.id == id))
                .map(|p| p.name.as_str())
                .unwrap_or("— Gespeichertes Preset wählen —");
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
                if accent_button(ui, &theme, "Preset speichern", true).clicked() {
                    if let Err(e) = state.save_current_preset() {
                        state.error_message = Some(format!("{e:#}"));
                    }
                }
                if pill_button(ui, &theme, "Bundle Export (.zip)", false).clicked() {
                    action = PanelAction::ExportPresetBundleDialog;
                }
                if pill_button(ui, &theme, "Import…", false).clicked() {
                    action = PanelAction::ImportPresetBundleDialog;
                }
            });
        },
    );

    // 3. Spektrafilm Profile & Version Updater
    section_card(
        ui,
        &theme,
        "Spektrafilm-Updates & Neue Profile einpflegen",
        Some("Importiere neue Film-/Papierprofile oder Datenpakete aus neueren Spektrafilm-Versionen (mit Rollback-Schutz)."),
        |ui| {
            let n_films = state.film_catalog.len();
            let n_papers = state.print_catalog.len();
            let n_overrides = state
                .film_catalog
                .iter()
                .chain(state.print_catalog.iter())
                .filter(|p| p.is_user_override)
                .count();
            ui.label(
                RichText::new(format!(
                    "Aktiv: {n_films} Filme · {n_papers} Papiere ({n_overrides} per Overlay aktualisiert)"
                ))
                .small()
                .color(theme.c_text()),
            );
            if let Some(ref mf) = state.overlay_manifest {
                ui.label(
                    RichText::new(format!("Letztes Update: {}", mf.source_label))
                        .small()
                        .color(theme.c_secondary()),
                );
            }
            if let Some(ref st) = state.updater_status {
                ui.label(RichText::new(st).small().color(theme.c_accent()));
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if pill_button(ui, &theme, ".json Profil…", false)
                    .on_hover_text("Einzelnes Spektrafilm Film- oder Papierprofil (.json) importieren")
                    .clicked()
                {
                    action = PanelAction::ImportSpektrafilmJsonDialog;
                }
                if pill_button(ui, &theme, "Spektrafilm .zip…", false)
                    .on_hover_text("Release-Archiv (.zip) von andreavolpato/spektrafilm oder darktable-spektrafilm einpflegen")
                    .clicked()
                {
                    action = PanelAction::ImportSpektrafilmZipDialog;
                }
                if pill_button(ui, &theme, "Ordner…", false)
                    .on_hover_text("Entpackten Spektrafilm-Ordner nach Profilen durchsuchen & importieren")
                    .clicked()
                {
                    action = PanelAction::ImportSpektrafilmDirDialog;
                }
            });

            ui.add_space(6.0);
            ui.label(RichText::new("GitHub-Quelle").small().color(theme.c_muted()));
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
                if ui
                    .add_enabled(!state.updater_busy, egui::Button::new("Auf GitHub prüfen"))
                    .clicked()
                {
                    action = PanelAction::CheckGithubRelease;
                }
                if let Some(ref rel) = state.updater_remote {
                    if accent_button(
                        ui,
                        &theme,
                        &format!("{} installieren", rel.tag_name),
                        !state.updater_busy,
                    )
                    .clicked()
                    {
                        action = PanelAction::InstallGithubRelease;
                    }
                }
            });

            if state.overlay_manifest.is_some() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if pill_button(ui, &theme, "Rollback", false).clicked() {
                        action = PanelAction::RollbackSpektrafilmOverlay;
                    }
                    if pill_button(ui, &theme, "Standard wiederherstellen", false).clicked() {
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
        "UI-Design & Farbraum anpassen",
        Some("Passe Aussehen, Akzentfarbe & Schrift live an — gespeichert in user/ui_theme.json."),
        |ui| {
            let input_label = match state.recipe.input_color_space_override {
                None => "Auto (ICC-Profil / Adobe RGB Fallback)",
                Some(WorkingColorSpace::AdobeRgb) => "Adobe RGB (1998) erzwingen",
                Some(WorkingColorSpace::Srgb) => "sRGB erzwingen",
            };
            let mut cs_changed = false;
            ui.label(RichText::new("Eingangs-Farbraum").small().color(theme.c_muted()));
            ComboBox::from_id_salt("input_color_space_combo")
                .selected_text(input_label)
                .truncate()
                .width((ui.available_width() - 4.0).max(120.0))
                .show_ui(ui, |ui| {
                    cs_changed |= ui.selectable_value(&mut state.recipe.input_color_space_override, None, "Auto (ICC-Profil / Adobe RGB Fallback)").changed();
                    cs_changed |= ui.selectable_value(&mut state.recipe.input_color_space_override, Some(WorkingColorSpace::AdobeRgb), "Adobe RGB (1998) erzwingen").changed();
                    cs_changed |= ui.selectable_value(&mut state.recipe.input_color_space_override, Some(WorkingColorSpace::Srgb), "sRGB erzwingen").changed();
                });
            if cs_changed {
                state.mark_dirty();
            }

            ui.add_space(6.0);
            ui.label(RichText::new("Laterna Magica Design-Theme:").small().color(theme.c_muted()));
            ui.horizontal_wrapped(|ui| {
                if pill_button(ui, &theme, "Laterna Tactile", state.theme.preset_name == "Laterna Tactile").clicked() {
                    let (keep_sh, keep_cs, keep_gl, keep_go) = (
                        state.theme.tactile_shadows,
                        state.theme.canvas_card_shadow,
                        state.theme.glass_ui,
                        state.theme.glass_opacity,
                    );
                    state.theme = StudioThemeConfig::laterna_tactile();
                    state.theme.tactile_shadows = keep_sh;
                    state.theme.canvas_card_shadow = keep_cs;
                    state.theme.glass_ui = keep_gl;
                    state.theme.glass_opacity = keep_go;
                    state.theme_dirty = true;
                }
                if pill_button(ui, &theme, "Studio Mint", state.theme.preset_name == "Studio Mint").clicked() {
                    let (keep_sh, keep_cs, keep_gl, keep_go) = (
                        state.theme.tactile_shadows,
                        state.theme.canvas_card_shadow,
                        state.theme.glass_ui,
                        state.theme.glass_opacity,
                    );
                    state.theme = StudioThemeConfig::studio_mint();
                    state.theme.tactile_shadows = keep_sh;
                    state.theme.canvas_card_shadow = keep_cs;
                    state.theme.glass_ui = keep_gl;
                    state.theme.glass_opacity = keep_go;
                    state.theme_dirty = true;
                }
                if pill_button(ui, &theme, "Leica Graphit", state.theme.preset_name == "Leica Graphit").clicked() {
                    let (keep_sh, keep_cs, keep_gl, keep_go) = (
                        state.theme.tactile_shadows,
                        state.theme.canvas_card_shadow,
                        state.theme.glass_ui,
                        state.theme.glass_opacity,
                    );
                    state.theme = StudioThemeConfig::leica_graphite();
                    state.theme.tactile_shadows = keep_sh;
                    state.theme.canvas_card_shadow = keep_cs;
                    state.theme.glass_ui = keep_gl;
                    state.theme.glass_opacity = keep_go;
                    state.theme_dirty = true;
                }
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if pill_button(ui, &theme, "Glas-Modus (Transparent)", state.theme.glass_ui)
                    .on_hover_text("Variante A: Schwebende semi-transparente Menüs & Inspector direkt über dem Vollbild-Canvas (0 % GPU-Mehrkosten)")
                    .clicked()
                {
                    state.theme.glass_ui = !state.theme.glass_ui;
                    state.theme_dirty = true;
                }
                if pill_button(ui, &theme, "Plastische Schatten", state.theme.tactile_shadows)
                    .on_hover_text("Taktile 3D-Schatten und Lichtkanten auf Karten, Tasten und Reglern ein-/ausschalten")
                    .clicked()
                {
                    state.theme.tactile_shadows = !state.theme.tactile_shadows;
                    state.theme_dirty = true;
                }
                if pill_button(ui, &theme, "Bild-Kartenschatten", state.theme.canvas_card_shadow)
                    .on_hover_text("Weichen Karten-Schatten um das Foto / Polaroid in der Vorschau ein-/ausschalten")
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
                    "Glas-Deckkraft",
                    &mut opacity_pct,
                    45.0..=100.0,
                    78.0,
                    0,
                    " %",
                    "Steuert die Transparenz der schwebenden Menüs und des Inspectors über dem Foto.",
                ) {
                    state.theme.glass_opacity = (opacity_pct / 100.0).clamp(0.45, 1.0);
                    state.theme_dirty = true;
                }
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Akzentfarbe:");
                if ui.color_edit_button_srgb(&mut state.theme.accent).changed() {
                    state.theme_dirty = true;
                }
                ui.checkbox(&mut state.show_histogram, "Live-Histogramm");
            });

            let mut radius = state.theme.corner_radius as f32;
            if studio_slider_f32(ui, &theme, "Ecken-Radius", &mut radius, 2.0..=14.0, 9.0, 0, " px", "") {
                state.theme.corner_radius = radius.round() as u8;
                state.theme_dirty = true;
            }
            if studio_slider_f32(ui, &theme, "Schriftgröße", &mut state.theme.font_scale, 0.85..=1.30, 1.0, 2, "×", "") {
                state.theme_dirty = true;
            }
            if studio_slider_f32(ui, &theme, "Panel-Breite", &mut state.theme.sidebar_width, 300.0..=460.0, 376.0, 0, " px", "") {
                state.theme_dirty = true;
            }

            ui.horizontal_wrapped(|ui| {
                if pill_button(ui, &theme, "Theme speichern", false).clicked() {
                    match state.theme.save(&state.store.ui_theme_path()) {
                        Ok(()) => state.status_message = "UI-Design gespeichert (user/ui_theme.json)".into(),
                        Err(e) => state.error_message = Some(format!("Theme-Speichern fehlgeschlagen: {e:#}")),
                    }
                }
                if pill_button(ui, &theme, "ui_theme.json neu laden", false).clicked() {
                    state.theme = StudioThemeConfig::load_or_default(&state.store.ui_theme_path());
                    state.theme_dirty = true;
                    state.status_message = "UI-Design aus user/ui_theme.json geladen".into();
                }
            });
        },
    );

    action
}
