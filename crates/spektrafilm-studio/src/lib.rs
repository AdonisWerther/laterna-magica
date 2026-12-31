//! Shared Spektrafilm Studio engine: recipes, portable user store, ICC-aware I/O,
//! profile catalog/updater, scanner FX, tiled full-res export, and 3-mode rendering.

pub mod analog_defects;
pub mod analog_video;
pub mod app_updater;
pub mod auto_depth;
pub mod catalog;
pub mod chromatic_aberration;
pub mod crop;
pub mod double_exposure;
pub mod engine;
pub mod i18n;
pub mod inspect;
pub mod io;
pub mod lut_bake;
pub mod mode3;
pub mod paper_frame;
pub mod recipe;
pub mod reference_match;
pub mod scanner_fx;
pub mod store;
pub mod tiled;
pub mod updater;
pub mod vhs_phys;
pub mod vintage_bokeh;

pub use catalog::{
    BokehPreset, CaPreset, CropAspectInfo, DoubleExposurePreset, FilmFormatPreset, HalationPreset,
    LightLeakPreset, PaperFramePreset, ProfileSummary, ScannerPreset, ScratchPreset, StarterLook,
    TexturePreset, ToningPreset, apply_double_exposure_preset, apply_stock_physical_defaults,
    bokeh_presets, ca_presets, crop_aspect_presets, double_exposure_presets, film_format_presets,
    frame_presets, halation_presets, light_leak_presets, prettify_profile_id, scanner_presets,
    scratch_presets, starter_looks, stock_rms_granularity, texture_presets, toning_presets,
};
pub use app_updater::{
    AppReleaseAsset, AppReleaseInfo, CURRENT_APP_VERSION, LATERNA_GITHUB_REPO, SemVer,
    Sha256, StagedAppUpdate, app_update_root, build_windows_apply_script,
    check_latest_app_release, current_install_dir, download_and_stage_windows_update,
    extract_and_validate_portable_zip, fetch_latest_app_release, is_allowed_github_url,
    is_newer_version, is_portable_windows_install, launch_windows_update_and_exit,
    load_staged_update, parse_github_release_json, parse_semver, parse_sha256sums, sha256_file,
};
pub use crop::{
    CropRect, apply_crop, apply_crop_with_options, compute_crop_rect, crop_depth_map,
    crop_image_rect, cropped_dimensions, rotate_depth_map, rotate_image, transformed_dimensions,
};
pub use double_exposure::DoubleExposureContext;
pub use engine::{FullFrameCoord, PreparedStudioRender, RenderResult, RenderSummary, StudioEngine};
pub use spektrafilm_gpu::GpuBackendPreference;
pub use i18n::{AppLanguage, ResolvedLanguage, detect_os_language, tr, tr_catalog, tr_fmt};
pub use inspect::{ImageInspection, inspect_image};
pub use io::{
    LoadedImage, SourceMetadata, encode_linear_rec2020_to_space, encode_linear_rec2020_to_u8_rgb,
    encode_linear_rec2020_to_u8_rgba, encode_linear_rec2020_to_u16_le_bytes,
    encode_linear_rec2020_to_u16_ne_bytes, encode_linear_rec2020_to_u16_rgb, is_raw_extension,
    load_image, save_image,
};
pub use analog_video::{
    AnalogVideoModel, AnalogVideoParams, AnalogVideoProcessor, CrtParams, TapePreset,
    TapeSignalParams, TapeSpeed, apply_analog_video_frame,
};
pub use vhs_phys::{TubeKind, VhsPhysParams, VhsPhysPreset, VhsPhysStandard};
pub use recipe::{
    AnalogDefectsParams, AnalogTextureParams, BokehStyle, ChromaticAberrationParams,
    CreativeOpticsParams, CropAspectPreset, CropOrientation, CropParams, DarkroomToningParams,
    DefectPolarity, DepthSource, DoubleExposureFitMode, DoubleExposureMode, DoubleExposureParams,
    ExportBackend, ExportFormat, ExportParams, FrameAspectRatio, FrameColorMode, FrameFitMode,
    GrainStyleParams, LightLeakEdge, LightLeakMotionMode, LightLeakParams, LightLeakStyle,
    LutPlacement, LutStageParams, OpticalColorFilter, PaperFrameParams, PaperFrameStyle,
    PaperSurfaceFinish, PreConditioningParams, RECIPE_SCHEMA_VERSION, ReferenceGradeParams,
    Rotation90, ScannerFxParams, ScratchDustParams, SplitzerMode, StudioRecipe, VintageBokehParams,
    WorkingColorSpace, WorkflowMode, derive_batch_seed, fresh_random_seed,
};
pub use reference_match::{
    ColorSignature, GrainSignature, HalationSignature, ProfileColorBank, ProfileFingerprint,
    ReferenceMatchCandidate, ReferenceMatchOptions, ReferenceMatchReport, ReferenceSignature,
    ReferenceTransferControls, SharpnessSignature, analyze_color_signature,
    analyze_reference_image, apply_reference_grade, build_neutral_probe_chart,
    compose_matched_recipe, eval_reference_grade_pixel, match_reference_look,
    measure_sharpness_score,
};
pub use store::{LutEntry, PresetSummary, UserStore};
pub use tiled::{
    render_image_tiled, render_image_tiled_with_context, render_image_tiled_with_depth,
    required_spatial_overlap,
};
pub use vintage_bokeh::{DepthEstimator, DepthMapBuf};
pub use updater::{
    DEFAULT_UPSTREAM_REPOS, OverlayManifest, RemoteReleaseInfo, UpdateReport,
    check_github_latest_release, download_and_install_release, import_profile_json,
    import_spektrafilm_archive, import_spektrafilm_directory, read_overlay_manifest,
    reset_overlay, rollback_overlay,
};
