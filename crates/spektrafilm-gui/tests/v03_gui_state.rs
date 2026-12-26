use spektrafilm_gui::state::{InspectorTab, StudioAppState};
use spektrafilm_studio::{BokehStyle, UserStore, WorkflowMode, bokeh_presets};

#[test]
fn test_defects_tab_exists_and_stays_enabled_in_mode3() {
    assert_eq!(InspectorTab::ALL.len(), 9);
    assert_eq!(InspectorTab::Defects.label(), "Defekte");
    assert_eq!(InspectorTab::Frame.label(), "Rahmen");

    let tmp = std::env::temp_dir().join(format!("sf_gui_v03_{}", std::process::id()));
    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, vec![], vec![]);

    state.active_tab = InspectorTab::Defects;
    state.set_mode(WorkflowMode::LutPlusAnalogOptics);
    assert_eq!(
        state.active_tab,
        InspectorTab::Defects,
        "Defekte tab must remain active in Mode 3 (LUT + Analog-Optik)"
    );

    assert!(!state.focus_pick_mode);
    assert!(state.show_focus_overlay);
    assert!(state.depth_map_name.is_none());
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_undo_redo_and_bokeh_preset_switching() {
    let tmp = std::env::temp_dir().join(format!("sf_gui_undo_{}", std::process::id()));
    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, vec![], vec![]);

    assert!(!state.can_undo());
    assert!(!state.can_redo());

    let presets = bokeh_presets();
    let helios = presets.iter().find(|p| p.id == "helios_44_2").unwrap();
    let trio = presets.iter().find(|p| p.id == "trioplan_100").unwrap();
    let off = presets.iter().find(|p| p.id == "off").unwrap();

    // 1. Apply Helios bokeh and commit history step
    helios.apply_to_recipe(&mut state.recipe);
    state.mark_dirty();
    state.commit_undo_if_pending(false);
    assert!(state.can_undo());
    assert!(!state.can_redo());
    assert!(state.recipe.vintage_bokeh.active);
    assert_eq!(state.recipe.vintage_bokeh.style, BokehStyle::HeliosSwirl);

    // 2. Switch to Trioplan bokeh and commit
    trio.apply_to_recipe(&mut state.recipe);
    state.mark_dirty();
    state.commit_undo_if_pending(false);
    assert_eq!(state.recipe.vintage_bokeh.style, BokehStyle::SoapBubble);

    // 3. Switch to Off ("Aus") and commit
    off.apply_to_recipe(&mut state.recipe);
    state.mark_dirty();
    state.commit_undo_if_pending(false);
    assert!(!state.recipe.vintage_bokeh.active);

    // 4. Undo -> back to Trioplan
    assert!(state.undo());
    assert!(state.recipe.vintage_bokeh.active);
    assert_eq!(state.recipe.vintage_bokeh.style, BokehStyle::SoapBubble);
    assert!(state.can_redo());

    // 5. Undo -> back to Helios
    assert!(state.undo());
    assert!(state.recipe.vintage_bokeh.active);
    assert_eq!(state.recipe.vintage_bokeh.style, BokehStyle::HeliosSwirl);

    // 6. Undo -> back to initial inactive default
    assert!(state.undo());
    assert!(!state.recipe.vintage_bokeh.active);
    assert!(!state.can_undo());

    // 7. Redo -> forward to Helios
    assert!(state.redo());
    assert!(state.recipe.vintage_bokeh.active);
    assert_eq!(state.recipe.vintage_bokeh.style, BokehStyle::HeliosSwirl);

    // 8. Continuous slider drag (pointer_down = true) must coalesce until release
    state.recipe.vintage_bokeh.swirl_amount = 0.40;
    state.mark_dirty();
    state.commit_undo_if_pending(true);
    state.recipe.vintage_bokeh.swirl_amount = 0.55;
    state.mark_dirty();
    state.commit_undo_if_pending(true);
    state.commit_undo_if_pending(false);
    assert!((state.recipe.vintage_bokeh.swirl_amount - 0.55).abs() < 1e-4);
    assert!(state.undo());
    assert!((state.recipe.vintage_bokeh.swirl_amount - 0.85).abs() < 1e-4);

    // 9. Reset recipe keeps export color space and is itself undoable
    state.recipe.film_profile = "fujifilm_velvia_100".into();
    state.mark_dirty();
    state.commit_undo_if_pending(false);
    state.reset_recipe_keep_export();
    assert!(!state.recipe.vintage_bokeh.active);
    assert_eq!(state.recipe.film_profile, "kodak_portra_400");
    assert!(state.undo());
    assert_eq!(state.recipe.film_profile, "fujifilm_velvia_100");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_neutral_original_import_and_stock_selection() {
    let tmp = std::env::temp_dir().join(format!("sf_gui_neutral_{}", std::process::id()));
    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, vec![], vec![]);

    // App starts in clean Original state (no film applied yet)
    assert!(!state.recipe.film_active);
    assert!(state.recipe.is_pure_passthrough());
    assert_eq!(state.active_film_display_name(), state.tr("app.no_film_original"));

    // Selecting a film activates film simulation
    state.select_film_profile("kodak_portra_400");
    assert!(state.recipe.film_active);
    assert_eq!(state.recipe.film_profile, "kodak_portra_400");

    // Selecting "none" returns to Original cleanly
    state.select_film_profile("none");
    assert!(!state.recipe.film_active);
    assert_eq!(state.active_film_display_name(), state.tr("app.no_film_original"));

    // Importing a new image resets to neutral Original while keeping export color space
    state.select_film_profile("fujifilm_velvia_100");
    state.set_color_space(spektrafilm_studio::WorkingColorSpace::Srgb);
    state.reset_to_original_for_import();
    assert!(!state.recipe.film_active);
    assert!(state.recipe.is_pure_passthrough());
    assert_eq!(
        state.recipe.export.output_color_space,
        spektrafilm_studio::WorkingColorSpace::Srgb
    );
    assert!(!state.can_undo());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_laterna_magica_tactile_theme_shadows_and_per_image_seed_randomization() {
    use spektrafilm_gui::theme::StudioThemeConfig;

    let tmp = std::env::temp_dir().join(format!("lm_gui_v05_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, vec![], vec![]);

    // Default Laterna Magica theme uses semi-transparent Glass mode without shadows, and persists toggles
    assert!(state.theme.glass_ui);
    assert!(!state.theme.tactile_shadows);
    assert!(!state.theme.canvas_card_shadow);
    state.theme.tactile_shadows = true;
    state.theme.canvas_card_shadow = true;
    state.theme.glass_ui = false;
    let theme_path = tmp.join("ui_theme.json");
    state.theme.save(&theme_path).unwrap();
    let reloaded = StudioThemeConfig::load_or_default(&theme_path);
    assert!(reloaded.tactile_shadows);
    assert!(reloaded.canvas_card_shadow);
    assert!(!reloaded.glass_ui);

    // Every newly imported photo rolls fresh defect seeds
    let s1 = state.recipe.analog_defects.scratches.seed;
    state.reset_to_original_for_import();
    let s2 = state.recipe.analog_defects.scratches.seed;
    state.reset_to_original_for_import();
    let s3 = state.recipe.analog_defects.scratches.seed;
    assert_ne!(s1, s2);
    assert_ne!(s2, s3);

    // Saving a preset with auto_randomize_seed=true rolls fresh seeds on load; locked preserves seed
    state.recipe.name = "Scratched Auto".into();
    state.recipe.analog_defects.scratches.active = true;
    state.recipe.analog_defects.scratches.auto_randomize_seed = true;
    state.recipe.analog_defects.scratches.seed = 12345;
    state.save_current_preset().unwrap();
    let auto_id = state.selected_preset_id.clone().unwrap();
    state.load_preset_by_id(&auto_id).unwrap();
    let loaded_a = state.recipe.analog_defects.scratches.seed;
    state.load_preset_by_id(&auto_id).unwrap();
    let loaded_b = state.recipe.analog_defects.scratches.seed;
    assert_ne!(loaded_a, loaded_b);

    state.recipe.name = "Scratched Locked".into();
    state.recipe.analog_defects.scratches.auto_randomize_seed = false;
    state.recipe.analog_defects.scratches.seed = 54321;
    state.save_current_preset().unwrap();
    let lock_id = state.selected_preset_id.clone().unwrap();
    state.load_preset_by_id(&lock_id).unwrap();
    assert_eq!(state.recipe.analog_defects.scratches.seed, 54321);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_language_defaults_to_auto_and_persists_legacy_theme_json() {
    use spektrafilm_gui::theme::StudioThemeConfig;
    use spektrafilm_studio::{AppLanguage, ResolvedLanguage};

    let tmp = std::env::temp_dir().join(format!("lm_gui_i18n_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    // 1. Legacy ui_theme.json without a "language" field must cleanly default to Auto
    let legacy_path = tmp.join("ui_theme.json");
    std::fs::write(&legacy_path, r#"{"preset_name":"Laterna Tactile","glass_ui":true}"#).unwrap();
    let legacy = StudioThemeConfig::load_or_default(&legacy_path);
    assert_eq!(legacy.language, AppLanguage::Auto);
    assert!(legacy.glass_ui);

    // 2. Switching language to French persists & resolves live strings immediately
    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, vec![], vec![]);
    state.theme.language = AppLanguage::Fr;
    state.theme.save(&state.store.ui_theme_path()).unwrap();
    assert_eq!(state.lang(), ResolvedLanguage::Fr);
    assert_eq!(state.tr("tab.darkroom"), "Labo");
    assert_eq!(InspectorTab::Darkroom.label_for(state.lang()), "Labo");
    assert_eq!(state.active_film_display_name(), "Sans film (Original)");

    let reloaded = StudioThemeConfig::load_or_default(&state.store.ui_theme_path());
    assert_eq!(reloaded.language, AppLanguage::Fr);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_embedded_laterna_magica_app_icon_is_valid_rgba() {
    let icon = spektrafilm_gui::theme::load_app_icon();
    assert_eq!(icon.width, 256);
    assert_eq!(icon.height, 256);
    assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    // Verify icon is not blank/uniform (contains both dark obsidian background and bright amber/ivory symbol)
    let min_r = icon.rgba.chunks_exact(4).map(|p| p[0]).min().unwrap();
    let max_r = icon.rgba.chunks_exact(4).map(|p| p[0]).max().unwrap();
    assert!(max_r.saturating_sub(min_r) > 120, "icon lacks expected contrast: min_r={min_r}, max_r={max_r}");
}
