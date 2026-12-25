use spektrafilm_gui::state::{InspectorTab, StudioAppState};
use spektrafilm_studio::{UserStore, WorkflowMode};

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
