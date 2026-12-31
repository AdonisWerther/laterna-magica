use spektrafilm_gui::state::{AccordionModule, MediaMode, StudioAppState, WorkspaceView};
use spektrafilm_gui::theme::ModuleAccent;
use spektrafilm_studio::{BokehStyle, UserStore, WorkflowMode, bokeh_presets};

#[test]
fn test_accordions_workspace_views_and_7_module_colors() {
    assert_eq!(WorkspaceView::ALL.len(), 5);
    assert_eq!(AccordionModule::ALL.len(), 9);
    assert_eq!(ModuleAccent::ALL.len(), 7);
    assert_eq!(ModuleAccent::VideoVhs.rgb(), [108, 122, 245]);
    assert_eq!(AccordionModule::VideoVhs.accent(), ModuleAccent::VideoVhs);
    assert_eq!(AccordionModule::ScannerDefects.accent(), ModuleAccent::ScanLut);
    assert_eq!(AccordionModule::Lut.accent(), ModuleAccent::ScanLut);

    let tmp = std::env::temp_dir().join(format!("sf_gui_v110_{}", std::process::id()));
    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, vec![], vec![]);

    state.set_workspace_view(WorkspaceView::Match);
    assert!(state.expanded_modules.contains(&AccordionModule::ReferenceMatch));
    state.set_workspace_view(WorkspaceView::Double);
    assert!(state.expanded_modules.contains(&AccordionModule::DoubleExposure));

    state.set_mode(WorkflowMode::LutPlusAnalogOptics);
    assert!(state.expanded_modules.contains(&AccordionModule::Lut));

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
    assert_eq!(WorkspaceView::Develop.label_for(state.lang()), "Développer");
    assert_eq!(AccordionModule::VideoVhs.label_for(state.lang()), "Vidéo & VHS");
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

#[test]
fn test_manual_film_change_and_original_clear_reference_grade() {
    use spektrafilm_studio::{
        ColorSignature, GrainSignature, HalationSignature, ReferenceGradeParams,
        ReferenceMatchCandidate, ReferenceMatchReport, ReferenceSignature, SharpnessSignature,
        StudioRecipe,
    };

    let tmp = std::env::temp_dir().join(format!("lm_gui_match_life_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, vec![], vec![]);

    let mut dark = StudioRecipe::default();
    dark.film_profile = "ilford_hp5_plus".to_string();
    dark.print_profile = Some("ilford_mgrc_deluxe_grade2".to_string());
    dark.scan_film = false;

    let mut bw_grade = ReferenceGradeParams::default();
    bw_grade.active = true;
    bw_grade.strength = 0.65;
    bw_grade.reference_name = "bw_ref.jpg".to_string();
    bw_grade.chroma_matrix = [[0.0, 0.0], [0.0, 0.0]];
    bw_grade.sat_shadow = 0.0;
    bw_grade.sat_mid = 0.0;
    bw_grade.sat_highlight = 0.0;

    let cand = ReferenceMatchCandidate {
        rank: 1,
        film_id: "ilford_hp5_plus".to_string(),
        film_name: "Ilford HP5 Plus".to_string(),
        print_profile: Some("ilford_mgrc_deluxe_grade2".to_string()),
        print_name: Some("Ilford MGRC Deluxe Grade 2".to_string()),
        scan_film: false,
        score_pct: 93.0,
        is_bw: true,
        is_positive: false,
        darkroom_recipe: dark,
        softness_delta: 0.35,
        bloom_strength: 0.0,
        estimated_grain_rms: 0.03,
        estimated_grain_chroma: 0.0,
        estimated_grain_clump: 0.6,
        estimated_halation_strength: 0.0,
        reference_grade: bw_grade,
    };
    state.reference_match_report = Some(ReferenceMatchReport {
        signature: ReferenceSignature {
            reference_name: "bw_ref.jpg".to_string(),
            source_width: 800,
            source_height: 600,
            color: ColorSignature {
                is_monochrome: true,
                luma_quantiles: [0.05, 0.12, 0.25, 0.38, 0.50, 0.62, 0.76, 0.88, 0.96],
                shadow_tint: [0.0, 0.0],
                midtone_tint: [0.0, 0.0],
                highlight_tint: [0.0, 0.0],
                chroma_zones: [0.0, 0.0, 0.0],
                chroma_cov: [[0.0, 0.0], [0.0, 0.0]],
                hue_coverage: [0.0; 6],
                hue_mean_offset_rad: [0.0; 6],
                hue_median_chroma: [0.0; 6],
                ..Default::default()
            },
            sharpness: SharpnessSignature {
                median_edge_width_norm: 0.004,
                hf_mf_ratio: 0.08,
                sharpness_score: 0.50,
                bloom_strength: 0.0,
            },
            grain: GrainSignature {
                grain_rms_luma: 0.03,
                grain_chroma_ratio: 0.0,
                grain_clump_scale: 0.6,
                flat_block_count: 12,
            },
            halation: HalationSignature {
                red_orange_excess: 0.0,
                halation_detected: false,
                halation_strength: 0.0,
            },
        },
        target_sharpness_score: Some(0.85),
        candidates: vec![cand],
        elapsed_ms: 120,
    });

    // 1. Apply matched B&W candidate -> activates reference_grade
    assert!(state.apply_matched_candidate(0));
    state.commit_undo_if_pending(false);
    assert!(state.recipe.film_active);
    assert!(state.recipe.reference_grade.active);

    // 2. Selecting "none" (Original) MUST clear reference_grade.active and return to pure passthrough!
    state.select_film_profile("none");
    state.commit_undo_if_pending(false);
    assert!(!state.recipe.film_active);
    assert!(
        !state.recipe.reference_grade.active,
        "selecting Original must clear reference_grade.active"
    );
    assert!(state.recipe.is_pure_passthrough());

    // 3. Re-apply candidate, then manually switch to Kodak Portra 400 -> MUST clear reference_grade.active!
    assert!(state.apply_matched_candidate(0));
    state.commit_undo_if_pending(false);
    assert!(state.recipe.reference_grade.active);
    state.select_film_profile("kodak_portra_400");
    state.commit_undo_if_pending(false);
    assert!(state.recipe.film_active);
    assert_eq!(state.recipe.film_profile, "kodak_portra_400");
    assert!(
        !state.recipe.reference_grade.active,
        "manually changing film stock must clear previous reference_grade.active"
    );
    assert_eq!(
        state.selected_match_index, None,
        "manual film switch must clear selected_match_index"
    );

    // Dragging a Match slider after manually switching film must NOT revert back to Ilford HP5!
    state.reference_controls.softness_amount = 0.75;
    state.recompose_active_match();
    assert_eq!(state.recipe.film_profile, "kodak_portra_400");
    assert!(!state.recipe.reference_grade.active);

    // Undo restores the matched state cleanly
    assert!(state.undo());
    assert!(state.recipe.reference_grade.active);
    assert_eq!(state.recipe.film_profile, "ilford_hp5_plus");

    // 3b. Disable Color Grade -> tweaking softness must NOT silently re-enable reference_grade,
    //     and then selecting "Original" ("none") must still clear match-applied softening!
    assert!(state.apply_matched_candidate(0));
    assert!(state.recipe.preconditioning.softening_sigma > 0.0);
    state.clear_reference_grade();
    assert!(!state.recipe.reference_grade.active);
    assert_eq!(state.reference_controls.color_fidelity, 0.0);
    state.reference_controls.softness_amount = 0.6;
    state.recompose_active_match();
    assert!(
        !state.recipe.reference_grade.active,
        "adjusting softness after disabling color grade must not re-enable grade"
    );
    state.select_film_profile("none");
    assert_eq!(
        state.recipe.preconditioning.softening_sigma, 0.0,
        "selecting Original after disabling color grade must clear match-applied softening"
    );
    assert!(state.recipe.is_pure_passthrough());

    // 3c. Importing a new target photo resets selected_match_index while keeping cached report
    state.reference_controls.color_fidelity = 0.45;
    assert!(state.apply_matched_candidate(0));
    assert_eq!(state.selected_match_index, Some(0));
    state.reset_to_original_for_import();
    assert_eq!(state.selected_match_index, None);
    assert!(state.reference_match_report.is_some());
    assert!(state.recipe.is_pure_passthrough());

    // 4. Mode 3 (LutPlusAnalogOptics): applying matched candidate switches to Spektrafilm (or SpektrafilmPlusLut with LUT)
    state.set_mode(WorkflowMode::LutPlusAnalogOptics);
    assert!(state.apply_matched_candidate(0));
    assert_eq!(state.recipe.mode, WorkflowMode::Spektrafilm);

    state.recipe.lut.lut_id = Some("lumix_test".to_string());
    state.set_mode(WorkflowMode::LutPlusAnalogOptics);
    assert!(state.apply_matched_candidate(0));
    assert_eq!(state.recipe.mode, WorkflowMode::SpektrafilmPlusLut);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_recipe_analog_video_undo_redo_passthrough_and_presets() {
    use spektrafilm_studio::AnalogVideoModel;

    let tmp = std::env::temp_dir().join(format!("lm_gui_analog_video_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, vec![], vec![]);

    assert_eq!(state.recipe.analog_video.model, AnalogVideoModel::VhsPhys);
    assert!(!state.recipe.analog_video.enabled);
    assert!(state.recipe.is_pure_passthrough());

    state.recipe.analog_video.enabled = true;
    state.recipe.analog_video.vhs_phys.seed = 99;
    assert!(!state.recipe.is_pure_passthrough());
    state.mark_dirty();
    state.commit_undo_if_pending(false);
    assert!(state.can_undo());

    // Save & reload preset preserves analog_video settings
    state.recipe.name = "VHS Photo Look".to_string();
    state.save_current_preset().unwrap();
    let pid = state.selected_preset_id.clone().unwrap();

    assert!(state.undo());
    assert!(!state.recipe.analog_video.enabled);
    assert!(state.recipe.is_pure_passthrough());
    assert!(state.redo());
    assert!(state.recipe.analog_video.enabled);

    state.reset_recipe_keep_export();
    assert!(!state.recipe.analog_video.enabled);
    assert_eq!(state.recipe.analog_video.model, AnalogVideoModel::VhsPhys);

    state.load_preset_by_id(&pid).unwrap();
    assert!(state.recipe.analog_video.enabled);
    assert_eq!(state.recipe.analog_video.model, AnalogVideoModel::VhsPhys);
    assert_eq!(state.recipe.analog_video.vhs_phys.seed, 99);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_unsaved_changes_lifecycle_and_crop_passthrough() {
    use spektrafilm_studio::{CropAspectPreset, CropOrientation, CropParams};

    let tmp = std::env::temp_dir().join(format!("lm_gui_unsaved_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, vec![], vec![]);

    // 1. Fresh state is clean
    assert!(!state.has_unsaved_changes());

    // 2. Photo edit marks unsaved; undo back to baseline returns clean
    state.recipe.crop =
        CropParams::centered_for_aspect(6000, 4000, CropAspectPreset::XPan, CropOrientation::Landscape);
    assert!(state.recipe.crop.is_active());
    assert!(!state.recipe.is_pure_passthrough());
    state.mark_dirty();
    state.commit_undo_if_pending(false);
    assert!(state.has_unsaved_changes());
    assert!(state.undo());
    assert!(!state.has_unsaved_changes());

    // 3. Preset save marks project clean again
    state.recipe.name = "XPan Saved".to_string();
    state.recipe.crop =
        CropParams::centered_for_aspect(6000, 4000, CropAspectPreset::XPan, CropOrientation::Landscape);
    assert!(state.has_unsaved_changes());
    state.save_current_preset().unwrap();
    assert!(!state.has_unsaved_changes());

    // 4. Video temporal edit marks unsaved until mark_project_saved
    state.video.temporal.film_breath.enabled = true;
    assert!(state.has_unsaved_changes());
    state.mark_project_saved();
    assert!(!state.has_unsaved_changes());

    // 5. Importing a fresh photo resets crop & marks project clean
    state.video.trim_in = 5;
    assert!(state.has_unsaved_changes());
    state.reset_to_original_for_import();
    assert!(!state.recipe.crop.is_active());
    assert!(!state.has_unsaved_changes());

    // 6. Preview config enables fast_decode_scale; export config keeps linear-light false
    assert!(state.video.preview_config().fast_decode_scale);
    assert!(!state.video.export_config().fast_decode_scale);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_rotation_undo_redo_crop_transform_and_update_theme_defaults() {
    use spektrafilm_gui::theme::StudioThemeConfig;
    use spektrafilm_studio::{CropAspectPreset, CropOrientation, CropParams, Rotation90};

    let tmp = std::env::temp_dir().join(format!("lm_gui_rot_upd_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    // Legacy ui_theme.json without app-update flags defaults to true for both
    let legacy_path = tmp.join("ui_theme.json");
    std::fs::write(&legacy_path, r#"{"preset_name":"Laterna Tactile"}"#).unwrap();
    let legacy = StudioThemeConfig::load_or_default(&legacy_path);
    assert!(legacy.auto_check_app_updates);
    assert!(legacy.auto_download_app_updates);

    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, vec![], vec![]);
    assert_eq!(state.recipe.rotation, Rotation90::Deg0);
    assert!(state.recipe.is_pure_passthrough());

    // Set non-symmetric crop then rotate CW -> crop rotates & undo restores both
    state.recipe.crop = CropParams {
        active: true,
        x0: 0.1,
        y0: 0.2,
        x1: 0.6,
        y1: 0.8,
        aspect: CropAspectPreset::Free,
        orientation: CropOrientation::Landscape,
    };
    state.mark_dirty();
    state.commit_undo_if_pending(false);

    state.rotate_90_cw();
    state.commit_undo_if_pending(false);
    assert_eq!(state.recipe.rotation, Rotation90::Deg90);
    assert!(!state.recipe.is_pure_passthrough());
    assert!((state.recipe.crop.x0 - 0.2).abs() < 1e-5);
    assert!((state.recipe.crop.y0 - 0.1).abs() < 1e-5);
    assert!((state.recipe.crop.x1 - 0.8).abs() < 1e-5);
    assert!((state.recipe.crop.y1 - 0.6).abs() < 1e-5);
    assert_eq!(state.recipe.crop.orientation, CropOrientation::Portrait);

    state.rotate_90_ccw();
    state.commit_undo_if_pending(false);
    assert_eq!(state.recipe.rotation, Rotation90::Deg0);
    assert!((state.recipe.crop.x0 - 0.1).abs() < 1e-5);
    assert!((state.recipe.crop.y0 - 0.2).abs() < 1e-5);

    assert!(state.undo());
    assert_eq!(state.recipe.rotation, Rotation90::Deg90);
    assert!(state.undo());
    assert_eq!(state.recipe.rotation, Rotation90::Deg0);

    // Persisting update flags works
    state.theme.auto_check_app_updates = false;
    state.theme.auto_download_app_updates = false;
    state.theme.save(&state.store.ui_theme_path()).unwrap();
    let reloaded = StudioThemeConfig::load_or_default(&state.store.ui_theme_path());
    assert!(!reloaded.auto_check_app_updates);
    assert!(!reloaded.auto_download_app_updates);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_multi_document_sessions_batch_sync_cross_session_unsaved_and_crop_mode() {
    use std::path::PathBuf;
    use spektrafilm_studio::{CropAspectPreset, CropOrientation, Rotation90};

    let tmp = std::env::temp_dir().join(format!("lm_gui_sessions_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let store = UserStore::new(&tmp);
    let mut state = StudioAppState::new(store, vec![], vec![]);

    let s1 = state.register_or_activate_session(PathBuf::from("a.jpg"), MediaMode::Photo, true);
    let s2 = state.register_or_activate_session(PathBuf::from("b.jpg"), MediaMode::Photo, false);
    assert_eq!(state.sessions.len(), 2);
    assert_eq!(state.active_session_id, Some(s1));
    assert!(!state.has_unsaved_changes());

    // Edit session 2 rotation & crop while session 1 stays clean
    state.activate_session(s2);
    state.image_dims = Some((4000, 3000));
    state.enter_crop_mode();
    assert!(state.crop_mode);
    state.set_crop_aspect(CropAspectPreset::XPan, CropOrientation::Landscape);
    state.apply_crop_draft();
    assert!(!state.crop_mode);
    assert!(state.recipe.crop.is_active());
    state.set_rotation(Rotation90::Deg90);
    let s2_crop = state.recipe.crop;
    assert!(state.has_unsaved_changes());

    // Switch back to session 1 -> cross-session unsaved guard MUST stay true!
    state.activate_session(s1);
    assert!(!state.active_has_unsaved_changes());
    assert!(state.has_unsaved_changes(), "background session s2 still has unsaved changes");

    // Apply film look on s1 and batch-sync onto s2 -> preserves s2 rotation & crop!
    state.select_film_profile("fujifilm_velvia_50");
    state.toggle_batch_select(s2, false);
    assert_eq!(state.batch_selected_count(), 1);
    let synced = state.sync_active_look_to_batch_selected();
    assert_eq!(synced, 1);

    state.activate_session(s2);
    assert!(state.recipe.film_active);
    assert_eq!(state.recipe.film_profile, "fujifilm_velvia_50");
    assert_eq!(state.recipe.rotation, Rotation90::Deg90);
    assert_eq!(state.recipe.crop, s2_crop);

    // Module reset clears optics/frame cleanly
    state.reset_module(AccordionModule::Frame);
    assert_eq!(state.recipe.rotation, Rotation90::Deg0);
    assert!(!state.recipe.crop.is_active());

    let _ = std::fs::remove_dir_all(&tmp);
}
