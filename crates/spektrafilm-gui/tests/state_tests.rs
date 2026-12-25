use std::path::Path;

use spektrafilm_gui::state::{DroppedFileKind, StudioAppState, classify_dropped_file};
use spektrafilm_studio::{UserStore, WorkingColorSpace, WorkflowMode};

#[test]
fn test_drop_classifier_handles_images_luts_and_recipes() {
    assert_eq!(classify_dropped_file(Path::new("P1010420.RW2")), DroppedFileKind::Image);
    assert_eq!(classify_dropped_file(Path::new("s24_photo.JPG")), DroppedFileKind::Image);
    assert_eq!(classify_dropped_file(Path::new("surreal_ai.png")), DroppedFileKind::Image);
    assert_eq!(classify_dropped_file(Path::new("my_s9.cube")), DroppedFileKind::Lut);
    assert_eq!(classify_dropped_file(Path::new("legacy.vlt")), DroppedFileKind::Lut);
    assert_eq!(
        classify_dropped_file(Path::new("look.sfrecipe.json")),
        DroppedFileKind::Recipe
    );
    assert_eq!(
        classify_dropped_file(Path::new("transfer.sfpreset.zip")),
        DroppedFileKind::PresetBundle
    );
    assert_eq!(
        classify_dropped_file(Path::new("readme.txt")),
        DroppedFileKind::Unsupported
    );
}

#[test]
fn test_state_defaults_color_space_switch_and_preset_roundtrip() {
    let base = std::env::temp_dir().join(format!("sf_gui_state_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let store = UserStore::new(&base);

    let mut state = StudioAppState::new(store.clone(), vec!["kodak_portra_400".into()], vec!["kodak_portra_endura".into()]);
    assert_eq!(state.recipe.export.output_color_space, WorkingColorSpace::AdobeRgb);
    assert_eq!(state.recipe.mode, WorkflowMode::Spektrafilm);

    state.set_color_space(WorkingColorSpace::Srgb);
    assert_eq!(state.recipe.export.output_color_space, WorkingColorSpace::Srgb);
    assert!(state.preview_dirty);

    state.recipe.name = "Surreal AI Portra".into();
    state.recipe.preconditioning.softening_sigma = 0.7;
    state.save_current_preset().expect("save preset");
    assert_eq!(state.presets.len(), 1);

    state.recipe.preconditioning.softening_sigma = 0.0;
    let id = state.presets[0].id.clone();
    state.load_preset_by_id(&id).expect("load preset");
    assert!((state.recipe.preconditioning.softening_sigma - 0.7).abs() < 1e-6);

    // Regression (I6): 100% actual-pixel zoom must differ from Fit when fit_scale < 1.0
    state.last_fit_scale = 0.5;
    state.zoom_to_actual_pixels();
    assert!((state.zoom - 2.0).abs() < 1e-5, "expected 2.0x zoom for 0.5 fit_scale, got {}", state.zoom);

    let _ = std::fs::remove_dir_all(&base);
}
