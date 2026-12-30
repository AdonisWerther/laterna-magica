use std::path::Path;

use spektrafilm_gui::state::{DroppedFileKind, StudioAppState, classify_dropped_file};
use spektrafilm_studio::{UserStore, WorkingColorSpace, WorkflowMode};

#[test]
fn test_drop_classifier_handles_images_luts_and_recipes() {
    assert_eq!(classify_dropped_file(Path::new("P1010420.RW2")), DroppedFileKind::Image);
    assert_eq!(classify_dropped_file(Path::new("s24_photo.JPG")), DroppedFileKind::Image);
    assert_eq!(classify_dropped_file(Path::new("surreal_ai.png")), DroppedFileKind::Image);
    assert_eq!(classify_dropped_file(Path::new("my_s9.cube")), DroppedFileKind::Lut);
    assert_eq!(classify_dropped_file(Path::new("clip.MP4")), DroppedFileKind::Video);
    assert_eq!(classify_dropped_file(Path::new("holiday.mov")), DroppedFileKind::Video);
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
fn test_video_state_trim_range_and_configs() {
    use spektrafilm_gui::state::VideoUiState;
    use spektrafilm_video::{AudioMode, Rational, VideoInfo};

    let mut video = VideoUiState::default();
    assert!(
        !video.temporal.analog_video.enabled,
        "VideoUiState leaves temporal.analog_video disabled so StudioRecipe.analog_video is single source of truth"
    );
    assert_eq!(video.trim_range().start_frame, 0);
    assert_eq!(video.trim_range().frame_count, None);

    video.set_loaded_clip(
        std::path::PathBuf::from("clip.mp4"),
        VideoInfo {
            width: 1280,
            height: 720,
            fps: Rational { num: 24, den: 1 },
            frame_count: Some(120),
            duration_secs: Some(5.0),
            rotation_deg: 0,
            video_codec: Some("h264".into()),
            pixel_format: Some("yuv420p".into()),
            bit_depth: Some(8),
            color_primaries: None,
            color_transfer: None,
            color_space: None,
            color_range: None,
            has_audio: false,
            audio_codec: None,
            container: Some("mp4".into()),
        },
    );
    assert_eq!(video.trim_range().start_frame, 0);
    assert_eq!(video.trim_range().frame_count, Some(120));
    assert!(video.preview_dirty && video.force_preview);
    video.trim_in = 10;
    video.trim_out = Some(40);
    video.frame = 20;
    let preview = video.preview_config();
    assert_eq!(preview.range.start_frame, 10);
    assert_eq!(preview.range.frame_count, Some(30));
    assert_eq!(preview.max_dim, Some(video.preview_max_dim));
    assert!(preview.parallel_encode == false);
    let export = video.export_config();
    assert!(export.parallel_encode);
    assert_eq!(export.audio, AudioMode::Copy);
    video.audio_copy = false;
    assert_eq!(video.export_config().audio, AudioMode::None);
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

#[test]
fn test_undo_redo_refreshes_video_preview() {
    use spektrafilm_gui::state::MediaMode;

    let base = std::env::temp_dir().join(format!("sf_gui_video_undo_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let store = UserStore::new(&base);
    let mut state = StudioAppState::new(store, vec!["kodak_portra_400".into()], vec![]);

    state.media_mode = MediaMode::Video;
    state.recipe.film_active = true;
    state.recipe.film_profile = "kodak_portra_400".into();
    state.mark_dirty();
    state.commit_undo_if_pending(false);
    state.video.preview_dirty = false;
    state.video.force_preview = false;

    assert!(state.undo());
    assert!(state.video.preview_dirty);
    assert!(state.video.force_preview);

    state.video.preview_dirty = false;
    state.video.force_preview = false;
    assert!(state.redo());
    assert!(state.video.preview_dirty);
    assert!(state.video.force_preview);

    let _ = std::fs::remove_dir_all(&base);
}
