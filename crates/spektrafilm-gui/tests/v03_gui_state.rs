use spektrafilm_gui::state::{InspectorTab, StudioAppState};
use spektrafilm_studio::{BokehStyle, UserStore, WorkflowMode, bokeh_presets};

#[test]
fn test_defects_tab_exists_and_stays_enabled_in_mode3() {
    assert_eq!(InspectorTab::ALL.len(), 8);
    assert_eq!(InspectorTab::Defects.label(), "Defekte");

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
