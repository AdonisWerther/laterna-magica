use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use anyhow::Result;
use spektrafilm_lut::LutColorSpace;
use spektrafilm_studio::{
    AnalogVideoModel, AppLanguage, AppReleaseInfo, CropAspectPreset, CropOrientation, CropParams,
    LutEntry, OverlayManifest, PresetSummary, ProfileSummary, ReferenceMatchReport,
    ReferenceTransferControls, RemoteReleaseInfo, ResolvedLanguage, Rotation90, StagedAppUpdate,
    StudioRecipe, UserStore, WorkingColorSpace, WorkflowMode, apply_stock_physical_defaults,
    compose_matched_recipe, is_raw_extension, prettify_profile_id, read_overlay_manifest, tr,
    tr_catalog, tr_fmt,
};
use spektrafilm_video::{
    AudioMode, ClipRange, EncodeConfig, TemporalParams, VideoInfo, VideoRenderConfig,
};

use crate::theme::{ModuleAccent, StudioThemeConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DroppedFileKind {
    Image,
    Video,
    Lut,
    Recipe,
    PresetBundle,
    SpektrafilmArchive,
    Unsupported,
}

pub fn classify_dropped_file(path: &Path) -> DroppedFileKind {
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if fname.ends_with(".sfrecipe.json") {
        return DroppedFileKind::Recipe;
    }
    if fname.ends_with(".sfpreset.zip") {
        return DroppedFileKind::PresetBundle;
    }
    if is_raw_extension(path) {
        return DroppedFileKind::Image;
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg" | "png" | "tif" | "tiff") => DroppedFileKind::Image,
        Some("mp4" | "mov" | "mkv" | "webm" | "m4v" | "avi") => DroppedFileKind::Video,
        Some("cube" | "vlt") => DroppedFileKind::Lut,
        Some("json") => DroppedFileKind::Recipe,
        Some("zip") => DroppedFileKind::SpektrafilmArchive,
        _ => DroppedFileKind::Unsupported,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareMode {
    Off,
    Split,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppUpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading(f32),
    ReadyToInstall,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaMode {
    #[default]
    Photo,
    Video,
}

/// Primary v1.1.0 top-bar workspace views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceView {
    Catalog,
    #[default]
    Develop,
    Match,
    Double,
    Export,
}

impl WorkspaceView {
    pub const ALL: &'static [WorkspaceView] = &[
        Self::Catalog,
        Self::Develop,
        Self::Match,
        Self::Double,
        Self::Export,
    ];

    pub fn label_for(self, lang: ResolvedLanguage) -> &'static str {
        let key = match self {
            Self::Catalog => "view.catalog",
            Self::Develop => "view.develop",
            Self::Match => "view.match",
            Self::Double => "view.double",
            Self::Export => "view.export",
        };
        tr(lang, key)
    }
}

/// 9 color-coded accordion modules grouped under the 7 `ModuleAccent` colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccordionModule {
    Film,
    Optics,
    GrainHalation,
    ReferenceMatch,
    DoubleExposure,
    Frame,
    VideoVhs,
    ScannerDefects,
    Lut,
}

impl AccordionModule {
    pub const ALL: &'static [AccordionModule] = &[
        Self::Film,
        Self::Optics,
        Self::GrainHalation,
        Self::ReferenceMatch,
        Self::DoubleExposure,
        Self::Frame,
        Self::VideoVhs,
        Self::ScannerDefects,
        Self::Lut,
    ];

    pub fn accent(self) -> ModuleAccent {
        match self {
            Self::Film => ModuleAccent::Film,
            Self::Optics => ModuleAccent::Optics,
            Self::GrainHalation => ModuleAccent::GrainHalation,
            Self::ReferenceMatch | Self::DoubleExposure => ModuleAccent::MatchDouble,
            Self::Frame => ModuleAccent::LabFrame,
            Self::VideoVhs => ModuleAccent::VideoVhs,
            Self::ScannerDefects | Self::Lut => ModuleAccent::ScanLut,
        }
    }

    pub fn id_salt(self) -> &'static str {
        match self {
            Self::Film => "acc_film",
            Self::Optics => "acc_optics",
            Self::GrainHalation => "acc_grain_halation",
            Self::ReferenceMatch => "acc_match",
            Self::DoubleExposure => "acc_double",
            Self::Frame => "acc_frame",
            Self::VideoVhs => "acc_video",
            Self::ScannerDefects => "acc_scan_defects",
            Self::Lut => "acc_lut",
        }
    }

    pub fn label_for(self, lang: ResolvedLanguage) -> &'static str {
        let key = match self {
            Self::Film => "mod.film",
            Self::Optics => "mod.optics",
            Self::GrainHalation => "mod.grain_halation",
            Self::ReferenceMatch => "mod.match",
            Self::DoubleExposure => "mod.double",
            Self::Frame => "mod.frame",
            Self::VideoVhs => "mod.video",
            Self::ScannerDefects => "mod.scanner_defects",
            Self::Lut => "mod.lut",
        };
        tr(lang, key)
    }
}

/// Drag interaction kind for the interactive on-canvas Drag-Box Crop overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CropDragKind {
    #[default]
    None,
    NewBox,
    Move,
    ResizeNW,
    ResizeN,
    ResizeNE,
    ResizeE,
    ResizeSE,
    ResizeS,
    ResizeSW,
    ResizeW,
}

/// Per-document session stored in the bottom Lightroom-style batch filmstrip.
pub struct DocumentSession {
    pub id: u64,
    pub path: PathBuf,
    pub display_name: String,
    pub media_kind: MediaMode,
    pub recipe: StudioRecipe,
    pub video: VideoUiState,
    pub undo_stack: Vec<StudioRecipe>,
    pub redo_stack: Vec<StudioRecipe>,
    pub undo_baseline: StudioRecipe,
    pub saved_project_snapshot: String,
    pub image_dims: Option<(u32, u32)>,
    pub detected_icc: Option<WorkingColorSpace>,
    pub zoom: f32,
    pub pan: [f32; 2],
    pub depth_map_name: Option<String>,
    pub selected_preset_id: Option<String>,
    pub rating: u8,
    pub flagged: bool,
    pub batch_selected: bool,
    pub strip_thumb_tex: Option<egui::TextureHandle>,
}

impl DocumentSession {
    pub fn snapshot(&self) -> String {
        StudioAppState::snapshot_parts(
            &self.recipe,
            &self.video.temporal,
            self.video.trim_in,
            self.video.trim_out,
        )
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.snapshot() != self.saved_project_snapshot
    }
}

/// Encoder choices exposed in the Video accordion / export workspace.
pub const VIDEO_CODEC_CHOICES: &[(&str, &str)] = &[
    ("libx264", "H.264 · libx264"),
    ("libx265", "H.265/HEVC · libx265"),
    ("h264_nvenc", "H.264 · NVENC"),
    ("hevc_nvenc", "HEVC · NVENC"),
    ("prores_ks", "Apple ProRes · prores_ks"),
];

/// UI-side video editing state: clip metadata, trim/preview frame, temporal
/// film parameters and export settings.
#[derive(Debug, Clone)]
pub struct VideoUiState {
    pub path: Option<PathBuf>,
    pub info: Option<VideoInfo>,
    pub loading: bool,
    pub error: Option<String>,
    pub frame: u64,
    pub trim_in: u64,
    pub trim_out: Option<u64>,
    pub auto_preview: bool,
    pub preview_dirty: bool,
    pub force_preview: bool,
    pub preview_busy: bool,
    pub preview_error: Option<String>,
    pub last_preview_frame: Option<u64>,
    pub last_preview_ms: Option<u64>,
    pub last_preview_backend: Option<String>,
    pub show_export_dialog: bool,
    pub exporting: bool,
    pub export_progress: Option<f32>,
    pub temporal: TemporalParams,
    pub preview_max_dim: u32,
    pub output_max_dim: Option<u32>,
    pub codec: String,
    pub crf: u32,
    pub encoder_preset: String,
    pub audio_copy: bool,
    pub parallel_encode: bool,
    pub overwrite: bool,
}

impl Default for VideoUiState {
    fn default() -> Self {
        Self {
            path: None,
            info: None,
            loading: false,
            error: None,
            frame: 0,
            trim_in: 0,
            trim_out: None,
            auto_preview: true,
            preview_dirty: false,
            force_preview: false,
            preview_busy: false,
            preview_error: None,
            last_preview_frame: None,
            last_preview_ms: None,
            last_preview_backend: None,
            show_export_dialog: false,
            exporting: false,
            export_progress: None,
            temporal: TemporalParams::default(),
            preview_max_dim: 960,
            output_max_dim: None,
            codec: "libx264".to_string(),
            crf: 18,
            encoder_preset: "medium".to_string(),
            audio_copy: true,
            parallel_encode: true,
            overwrite: false,
        }
    }
}

impl VideoUiState {
    pub fn total_frames(&self) -> Option<u64> {
        self.info
            .as_ref()
            .and_then(|i| i.frame_count)
            .or_else(|| {
                self.info.as_ref().and_then(|i| {
                    i.duration_secs
                        .map(|d| (d * i.fps.as_f64()).round().max(1.0) as u64)
                })
            })
    }

    pub fn last_source_frame(&self) -> Option<u64> {
        self.total_frames().map(|n| n.saturating_sub(1))
    }

    pub fn trim_range(&self) -> ClipRange {
        let start = self.trim_in;
        let frame_count = self.trim_out.map(|end| end.saturating_sub(start).max(1));
        ClipRange {
            start_frame: start,
            frame_count,
        }
    }

    pub fn clamped_trim(&self) -> (u64, Option<u64>) {
        let total = self.total_frames();
        let start = total
            .map(|n| self.trim_in.min(n.saturating_sub(1)))
            .unwrap_or(self.trim_in);
        let end = self.trim_out.map(|e| match total {
            Some(n) => e.clamp(start.saturating_add(1), n),
            None => e.max(start.saturating_add(1)),
        });
        (start, end)
    }

    pub fn preview_config(&self) -> VideoRenderConfig {
        let (start, end) = self.clamped_trim();
        VideoRenderConfig {
            temporal: self.temporal.clone(),
            range: ClipRange {
                start_frame: start,
                frame_count: end.map(|e| e.saturating_sub(start).max(1)),
            },
            max_dim: Some(self.preview_max_dim.clamp(160, 4096)),
            backend: None,
            encode: EncodeConfig::default(),
            audio: AudioMode::None,
            overwrite: false,
            stabilize_auto_exposure: true,
            parallel_encode: false,
            ffmpeg_dir: None,
            second_exposure: None,
            fast_decode_scale: true,
        }
    }

    pub fn export_config(&self) -> VideoRenderConfig {
        let (start, end) = self.clamped_trim();
        VideoRenderConfig {
            temporal: self.temporal.clone(),
            range: ClipRange {
                start_frame: start,
                frame_count: end.map(|e| e.saturating_sub(start).max(1)),
            },
            max_dim: self.output_max_dim.filter(|m| *m > 0),
            backend: None,
            encode: EncodeConfig {
                video_codec: self.codec.clone(),
                crf: Some(self.crf),
                preset: Some(self.encoder_preset.clone()),
                pixel_format: "yuv420p".to_string(),
                use_hardware_encoder: false,
                extra_args: Vec::new(),
            },
            audio: if self.audio_copy {
                AudioMode::Copy
            } else {
                AudioMode::None
            },
            overwrite: self.overwrite,
            stabilize_auto_exposure: true,
            parallel_encode: self.parallel_encode,
            ffmpeg_dir: None,
            second_exposure: None,
            fast_decode_scale: false,
        }
    }

    pub fn set_loaded_clip(&mut self, path: PathBuf, info: VideoInfo) {
        self.path = Some(path);
        self.trim_in = 0;
        self.trim_out = info.frame_count;
        self.frame = 0;
        self.error = None;
        self.loading = false;
        self.preview_error = None;
        self.last_preview_frame = None;
        self.last_preview_ms = None;
        self.last_preview_backend = None;
        self.preview_dirty = true;
        self.force_preview = true;
        self.info = Some(info);
    }

    pub fn request_preview(&mut self) {
        self.preview_dirty = true;
    }
}

/// Core UI state for the v1.1.0 Milchglas workspace, testable without creating a native window.
pub struct StudioAppState {
    pub store: UserStore,
    pub theme: StudioThemeConfig,
    pub theme_dirty: bool,
    pub recipe: StudioRecipe,
    pub workspace_view: WorkspaceView,
    pub expanded_modules: BTreeSet<AccordionModule>,
    pub media_mode: MediaMode,
    pub video: VideoUiState,
    pub film_category_filter: String,
    pub film_search: String,
    pub show_approximate_films: bool,
    pub film_profiles: Vec<String>,
    pub print_profiles: Vec<String>,
    pub film_catalog: Vec<ProfileSummary>,
    pub print_catalog: Vec<ProfileSummary>,
    pub presets: Vec<PresetSummary>,
    pub luts: Vec<LutEntry>,
    pub selected_preset_id: Option<String>,
    pub current_image_path: Option<PathBuf>,
    pub image_dims: Option<(u32, u32)>,
    pub detected_icc: Option<WorkingColorSpace>,
    pub preview_dirty: bool,
    pub preview_rendering: bool,
    pub last_render_ms: Option<u64>,
    pub last_backend: String,
    pub compare_mode: CompareMode,
    pub split_ratio: f32,
    pub dragging_split: bool,
    pub show_filmstrip: bool,
    pub show_setup_dialog: bool,
    pub catalog_filter: String,
    pub focus_pick_mode: bool,
    pub show_focus_overlay: bool,
    pub depth_map_name: Option<String>,
    // Interactive on-canvas Drag-Box Crop state
    pub crop_mode: bool,
    pub crop_draft: CropParams,
    pub crop_drag: CropDragKind,
    pub crop_drag_anchor: [f32; 2],
    pub crop_drag_start_box: [f32; 4],
    // Multi-document session filmstrip state
    pub sessions: Vec<DocumentSession>,
    pub active_session_id: Option<u64>,
    next_session_id: u64,
    last_batch_anchor_id: Option<u64>,
    // Live film-preview thumbnail textures (keyed by profile id)
    pub film_thumb_textures: HashMap<String, egui::TextureHandle>,
    pub film_thumb_base_tex: Option<egui::TextureHandle>,
    // Export & modal dialog flags
    pub export_progress: Option<f32>,
    pub zoom: f32,
    pub last_fit_scale: f32,
    pub pan: [f32; 2],
    pub show_export_dialog: bool,
    pub show_batch_dialog: bool,
    pub show_s9_lut_dialog: bool,
    pub show_about_dialog: bool,
    pub show_close_confirm_dialog: bool,
    pub allow_close_now: bool,
    pub s9_export_space: LutColorSpace,
    pub s9_export_size: usize,
    pub batch_input_dir: Option<PathBuf>,
    pub batch_output_dir: Option<PathBuf>,
    // Analog Reference Look Match state (persisted across target photo swaps)
    pub reference_image_path: Option<PathBuf>,
    pub reference_match_busy: bool,
    pub reference_match_report: Option<ReferenceMatchReport>,
    pub selected_match_index: Option<usize>,
    pub match_applied_softening: bool,
    pub reference_controls: ReferenceTransferControls,
    pub reference_thumb_tex: Option<egui::TextureHandle>,
    // Double exposure state (persisted across target photo swaps)
    pub second_exposure_path: Option<PathBuf>,
    pub second_exposure_dims: Option<(u32, u32)>,
    pub second_exposure_thumb_tex: Option<egui::TextureHandle>,
    // Spektrafilm data/profile updater state
    pub overlay_manifest: Option<OverlayManifest>,
    pub updater_repo: String,
    pub updater_remote: Option<RemoteReleaseInfo>,
    pub updater_busy: bool,
    pub updater_status: Option<String>,
    // Laterna Magica application self-updater state
    pub app_update_phase: AppUpdatePhase,
    pub app_update_release: Option<AppReleaseInfo>,
    pub app_update_staged: Option<StagedAppUpdate>,
    pub app_update_portable_install: bool,
    pub show_app_update_dialog: bool,
    pub status_message: String,
    pub error_message: Option<String>,
    undo_stack: Vec<StudioRecipe>,
    redo_stack: Vec<StudioRecipe>,
    undo_baseline: StudioRecipe,
    pending_undo_commit: bool,
    saved_project_snapshot: String,
}

impl StudioAppState {
    pub fn new(
        store: UserStore,
        film_profiles: Vec<String>,
        print_profiles: Vec<String>,
    ) -> Self {
        let presets = store.list_presets().unwrap_or_default();
        let luts = store.list_luts().unwrap_or_default();
        let theme = StudioThemeConfig::load_or_default(&store.ui_theme_path());
        let overlay_manifest = read_overlay_manifest(&store.spektrafilm_overlay_dir());
        let mut initial_recipe = StudioRecipe::neutral_original();
        initial_recipe.analog_video.model = AnalogVideoModel::VhsPhys;
        initial_recipe.randomize_defect_seeds();
        let initial_lang = theme.language.resolve();
        let initial_video = VideoUiState::default();
        let saved_project_snapshot = Self::snapshot_parts(
            &initial_recipe,
            &initial_video.temporal,
            initial_video.trim_in,
            initial_video.trim_out,
        );
        let mut expanded_modules = BTreeSet::new();
        expanded_modules.insert(AccordionModule::Film);

        Self {
            store,
            theme,
            theme_dirty: false,
            recipe: initial_recipe.clone(),
            workspace_view: WorkspaceView::Develop,
            expanded_modules,
            media_mode: MediaMode::Photo,
            video: initial_video,
            film_category_filter: "all".to_string(),
            film_search: String::new(),
            show_approximate_films: true,
            film_profiles,
            print_profiles,
            film_catalog: Vec::new(),
            print_catalog: Vec::new(),
            presets,
            luts,
            selected_preset_id: None,
            current_image_path: None,
            image_dims: None,
            detected_icc: None,
            preview_dirty: false,
            preview_rendering: false,
            last_render_ms: None,
            last_backend: "GPU".to_string(),
            compare_mode: CompareMode::Off,
            split_ratio: 0.5,
            dragging_split: false,
            show_filmstrip: true,
            show_setup_dialog: false,
            catalog_filter: "all".to_string(),
            focus_pick_mode: false,
            show_focus_overlay: true,
            depth_map_name: None,
            crop_mode: false,
            crop_draft: CropParams::default(),
            crop_drag: CropDragKind::None,
            crop_drag_anchor: [0.0, 0.0],
            crop_drag_start_box: [0.0, 0.0, 1.0, 1.0],
            sessions: Vec::new(),
            active_session_id: None,
            next_session_id: 1,
            last_batch_anchor_id: None,
            film_thumb_textures: HashMap::new(),
            film_thumb_base_tex: None,
            export_progress: None,
            zoom: 1.0,
            last_fit_scale: 1.0,
            pan: [0.0, 0.0],
            show_export_dialog: false,
            show_batch_dialog: false,
            show_s9_lut_dialog: false,
            show_about_dialog: false,
            show_close_confirm_dialog: false,
            allow_close_now: false,
            s9_export_space: LutColorSpace::VLog,
            s9_export_size: 33,
            batch_input_dir: None,
            batch_output_dir: None,
            reference_image_path: None,
            reference_match_busy: false,
            reference_match_report: None,
            selected_match_index: None,
            match_applied_softening: false,
            reference_controls: ReferenceTransferControls::default(),
            reference_thumb_tex: None,
            second_exposure_path: None,
            second_exposure_dims: None,
            second_exposure_thumb_tex: None,
            overlay_manifest,
            updater_repo: "andreavolpato/spektrafilm".to_string(),
            updater_remote: None,
            updater_busy: false,
            updater_status: None,
            app_update_phase: AppUpdatePhase::Idle,
            app_update_release: None,
            app_update_staged: None,
            app_update_portable_install: false,
            show_app_update_dialog: false,
            status_message: tr(initial_lang, "status.ready").to_string(),
            error_message: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            undo_baseline: initial_recipe,
            pending_undo_commit: false,
            saved_project_snapshot,
        }
    }

    pub fn snapshot_parts(
        recipe: &StudioRecipe,
        temporal: &TemporalParams,
        trim_in: u64,
        trim_out: Option<u64>,
    ) -> String {
        serde_json::to_string(&(recipe, temporal, trim_in, trim_out)).unwrap_or_default()
    }

    pub fn current_project_snapshot(&self) -> String {
        Self::snapshot_parts(
            &self.recipe,
            &self.video.temporal,
            self.video.trim_in,
            self.video.trim_out,
        )
    }

    pub fn mark_project_saved(&mut self) {
        let snap = self.current_project_snapshot();
        self.saved_project_snapshot = snap.clone();
        if let Some(id) = self.active_session_id {
            if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
                s.saved_project_snapshot = snap;
            }
        }
    }

    pub fn active_has_unsaved_changes(&self) -> bool {
        self.current_project_snapshot() != self.saved_project_snapshot
    }

    pub fn has_unsaved_changes(&self) -> bool {
        if self.active_has_unsaved_changes() {
            return true;
        }
        self.sessions
            .iter()
            .any(|s| Some(s.id) != self.active_session_id && s.has_unsaved_changes())
    }

    pub fn lang(&self) -> ResolvedLanguage {
        self.theme.language.resolve()
    }

    pub fn tr<'a>(&self, key: &'a str) -> &'a str {
        tr(self.lang(), key)
    }

    pub fn tr_fmt(&self, key: &str, args: &[(&str, &str)]) -> String {
        tr_fmt(self.lang(), key, args)
    }

    pub fn tr_catalog(&self, key: &str, fallback: &str) -> String {
        tr_catalog(self.lang(), key, fallback)
    }

    pub fn set_language(&mut self, language: AppLanguage) {
        if self.theme.language != language {
            self.theme.language = language;
            self.theme_dirty = true;
        }
    }

    pub fn set_workspace_view(&mut self, view: WorkspaceView) {
        self.workspace_view = view;
        match view {
            WorkspaceView::Match => {
                self.expanded_modules.insert(AccordionModule::ReferenceMatch);
            }
            WorkspaceView::Double => {
                self.expanded_modules.insert(AccordionModule::DoubleExposure);
            }
            WorkspaceView::Develop => {
                if self.expanded_modules.is_empty() {
                    self.expanded_modules.insert(AccordionModule::Film);
                }
            }
            WorkspaceView::Catalog | WorkspaceView::Export => {}
        }
    }

    pub fn toggle_module(&mut self, module: AccordionModule) {
        if !self.expanded_modules.remove(&module) {
            self.expanded_modules.insert(module);
        }
    }

    /// Reset a single color-coded accordion module back to neutral defaults (undoable).
    pub fn reset_module(&mut self, module: AccordionModule) {
        self.commit_undo_if_pending(false);
        let def = StudioRecipe::neutral_original();
        match module {
            AccordionModule::Film => {
                self.recipe.film_active = false;
                self.recipe.film_profile = def.film_profile;
                self.recipe.print_profile = None;
                self.recipe.scan_film = def.scan_film;
                self.recipe.direct_negative_scan = false;
                self.recipe.force_print_positive = false;
                self.recipe.runtime.camera.film_format_mm = def.runtime.camera.film_format_mm;
                self.recipe.runtime.camera.exposure_compensation_ev = 0.0;
                self.recipe.runtime.camera.auto_exposure = def.runtime.camera.auto_exposure;
                self.recipe.runtime.film_render.density_curve_gamma = 1.0;
                self.recipe.runtime.film_render.development_time = None;
                self.recipe.runtime.film_render.dir_couplers = def.runtime.film_render.dir_couplers;
                self.recipe.runtime.enlarger = def.runtime.enlarger;
                self.recipe.runtime.print_render = def.runtime.print_render;
                self.recipe.reference_grade.active = false;
                self.selected_match_index = None;
            }
            AccordionModule::Optics => {
                self.recipe.vintage_bokeh = def.vintage_bokeh;
                self.recipe.chromatic_aberration = def.chromatic_aberration;
                self.recipe.preconditioning = def.preconditioning;
                self.recipe.runtime.camera.lens_blur_um = 0.0;
                self.recipe.runtime.camera.filter_uv = def.runtime.camera.filter_uv;
                self.recipe.runtime.camera.filter_ir = def.runtime.camera.filter_ir;
                self.focus_pick_mode = false;
            }
            AccordionModule::GrainHalation => {
                self.recipe.runtime.film_render.grain = def.runtime.film_render.grain;
                self.recipe.grain_style = def.grain_style;
                self.recipe.runtime.film_render.halation = def.runtime.film_render.halation;
                self.recipe.runtime.camera.diffusion_filter = def.runtime.camera.diffusion_filter;
            }
            AccordionModule::ReferenceMatch => {
                self.clear_reference_grade();
                return;
            }
            AccordionModule::DoubleExposure => {
                self.recipe.double_exposure = def.double_exposure;
            }
            AccordionModule::Frame => {
                self.recipe.paper_frame = def.paper_frame;
                self.recipe.crop = CropParams::default();
                self.recipe.rotation = Rotation90::Deg0;
                self.crop_mode = false;
                self.crop_draft = CropParams::default();
            }
            AccordionModule::VideoVhs => {
                let mut av = def.analog_video;
                av.model = AnalogVideoModel::VhsPhys;
                self.recipe.analog_video = av;
                self.video.temporal = TemporalParams::default();
            }
            AccordionModule::ScannerDefects => {
                self.recipe.runtime.scanner = def.runtime.scanner;
                self.recipe.scanner_fx = def.scanner_fx;
                self.recipe.analog_defects = def.analog_defects;
            }
            AccordionModule::Lut => {
                self.recipe.lut = def.lut;
                self.recipe.mode = WorkflowMode::Spektrafilm;
            }
        }
        self.mark_dirty();
        self.commit_undo_if_pending(false);
    }

    // --- Interactive Drag-Box Crop Helpers ---

    pub fn effective_rotated_dims(&self) -> Option<(u32, u32)> {
        let base = if self.media_mode == MediaMode::Video {
            self.video.info.as_ref().map(|i| (i.width, i.height))
        } else {
            self.image_dims
        };
        base.map(|(w, h)| self.recipe.rotation.rotated_dimensions(w, h))
    }

    pub fn enter_crop_mode(&mut self) {
        self.crop_mode = true;
        self.focus_pick_mode = false;
        self.crop_drag = CropDragKind::None;
        self.crop_draft = if self.recipe.crop.is_active() {
            self.recipe.crop.sanitized()
        } else {
            CropParams {
                active: true,
                x0: 0.0,
                y0: 0.0,
                x1: 1.0,
                y1: 1.0,
                aspect: self.recipe.crop.aspect,
                orientation: self.recipe.crop.orientation,
            }
        };
        self.preview_dirty = true;
        if self.media_mode == MediaMode::Video {
            self.video.preview_dirty = true;
            self.video.force_preview = true;
        }
    }

    pub fn apply_crop_draft(&mut self) {
        let mut s = self.crop_draft.sanitized();
        let trims_frame = s.x0 > 1e-4 || s.y0 > 1e-4 || s.x1 < 1.0 - 1e-4 || s.y1 < 1.0 - 1e-4;
        s.active = trims_frame;
        if !trims_frame {
            s.x0 = 0.0;
            s.y0 = 0.0;
            s.x1 = 1.0;
            s.y1 = 1.0;
        }
        self.commit_undo_if_pending(false);
        self.recipe.crop = s;
        self.crop_mode = false;
        self.crop_drag = CropDragKind::None;
        self.mark_dirty();
        if self.media_mode == MediaMode::Video {
            self.video.force_preview = true;
        }
        self.commit_undo_if_pending(false);
    }

    pub fn cancel_crop_mode(&mut self) {
        self.crop_mode = false;
        self.crop_drag = CropDragKind::None;
        self.crop_draft = self.recipe.crop;
        self.preview_dirty = true;
        if self.media_mode == MediaMode::Video {
            self.video.preview_dirty = true;
            self.video.force_preview = true;
        }
    }

    pub fn reset_crop(&mut self) {
        self.commit_undo_if_pending(false);
        self.recipe.crop = CropParams::default();
        self.crop_draft = CropParams {
            active: true,
            ..CropParams::default()
        };
        self.crop_drag = CropDragKind::None;
        self.mark_dirty();
        if self.media_mode == MediaMode::Video {
            self.video.force_preview = true;
        }
        self.commit_undo_if_pending(false);
    }

    pub fn set_crop_aspect(&mut self, aspect: CropAspectPreset, orientation: CropOrientation) {
        let (sw, sh) = self.effective_rotated_dims().unwrap_or((3, 2));
        let box_p = if aspect == CropAspectPreset::Free {
            let mut cur = if self.crop_mode { self.crop_draft } else { self.recipe.crop };
            cur.aspect = aspect;
            cur.orientation = orientation;
            cur.active = true;
            cur.sanitized()
        } else {
            CropParams::centered_for_aspect(sw, sh, aspect, orientation)
        };
        self.crop_draft = box_p;
        if !self.crop_mode {
            self.recipe.crop = box_p;
            self.mark_dirty();
            if self.media_mode == MediaMode::Video {
                self.video.force_preview = true;
            }
        }
    }

    // --- Multi-Document Session Filmstrip Helpers ---

    pub fn sync_active_into_session(&mut self) {
        let Some(active_id) = self.active_session_id else {
            return;
        };
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == active_id) {
            s.media_kind = self.media_mode;
            s.recipe = self.recipe.clone();
            s.video = self.video.clone();
            s.undo_stack = self.undo_stack.clone();
            s.redo_stack = self.redo_stack.clone();
            s.undo_baseline = self.undo_baseline.clone();
            s.saved_project_snapshot = self.saved_project_snapshot.clone();
            s.image_dims = self.image_dims;
            s.detected_icc = self.detected_icc;
            s.zoom = self.zoom;
            s.pan = self.pan;
            s.depth_map_name = self.depth_map_name.clone();
            s.selected_preset_id = self.selected_preset_id.clone();
        }
    }

    pub fn find_session_by_path(&self, path: &Path) -> Option<u64> {
        self.sessions
            .iter()
            .find(|s| s.path == path)
            .map(|s| s.id)
    }

    /// Register a newly opened file (or focus it if already open) and return its `session_id`.
    pub fn register_or_activate_session(
        &mut self,
        path: PathBuf,
        media_kind: MediaMode,
        make_active: bool,
    ) -> u64 {
        if let Some(existing_id) = self.find_session_by_path(&path) {
            if make_active {
                self.activate_session(existing_id);
            }
            return existing_id;
        }
        if make_active {
            self.sync_active_into_session();
        }
        let id = self.next_session_id;
        self.next_session_id += 1;
        let display_name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());

        let mut neutral = StudioRecipe::neutral_original();
        neutral.analog_video.model = AnalogVideoModel::VhsPhys;
        neutral.export = self.recipe.export.clone();
        neutral.input_color_space_override = self.recipe.input_color_space_override;
        neutral.randomize_defect_seeds();
        let vid = VideoUiState::default();
        let snap = Self::snapshot_parts(&neutral, &vid.temporal, vid.trim_in, vid.trim_out);

        let session = DocumentSession {
            id,
            path: path.clone(),
            display_name,
            media_kind,
            recipe: neutral.clone(),
            video: vid,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            undo_baseline: neutral,
            saved_project_snapshot: snap,
            image_dims: None,
            detected_icc: None,
            zoom: 1.0,
            pan: [0.0, 0.0],
            depth_map_name: None,
            selected_preset_id: None,
            rating: 0,
            flagged: false,
            batch_selected: false,
            strip_thumb_tex: None,
        };
        self.sessions.push(session);
        if make_active {
            self.active_session_id = Some(id);
            self.current_image_path = if media_kind == MediaMode::Photo {
                Some(path)
            } else {
                None
            };
            self.media_mode = media_kind;
            self.load_active_from_session_id(id);
        }
        id
    }

    fn load_active_from_session_id(&mut self, id: u64) -> bool {
        let Some(s) = self.sessions.iter().find(|s| s.id == id) else {
            return false;
        };
        self.active_session_id = Some(s.id);
        self.media_mode = s.media_kind;
        self.current_image_path = if s.media_kind == MediaMode::Photo {
            Some(s.path.clone())
        } else {
            None
        };
        self.recipe = s.recipe.clone();
        self.video = s.video.clone();
        self.undo_stack = s.undo_stack.clone();
        self.redo_stack = s.redo_stack.clone();
        self.undo_baseline = s.undo_baseline.clone();
        self.saved_project_snapshot = s.saved_project_snapshot.clone();
        self.image_dims = s.image_dims;
        self.detected_icc = s.detected_icc;
        self.zoom = s.zoom;
        self.pan = s.pan;
        self.depth_map_name = s.depth_map_name.clone();
        self.selected_preset_id = s.selected_preset_id.clone();
        self.pending_undo_commit = false;
        self.crop_mode = false;
        self.crop_drag = CropDragKind::None;
        self.crop_draft = self.recipe.crop;
        self.focus_pick_mode = false;
        self.preview_dirty = true;
        if self.media_mode == MediaMode::Video {
            self.video.preview_dirty = true;
            self.video.force_preview = true;
        }
        true
    }

    pub fn activate_session(&mut self, id: u64) -> bool {
        if self.active_session_id == Some(id) {
            return false;
        }
        if !self.sessions.iter().any(|s| s.id == id) {
            return false;
        }
        self.sync_active_into_session();
        self.load_active_from_session_id(id)
    }

    /// Remove a session from the filmstrip. Returns `(removed_was_active, next_active_id)`.
    pub fn remove_session(&mut self, id: u64) -> (bool, Option<u64>) {
        let Some(pos) = self.sessions.iter().position(|s| s.id == id) else {
            return (false, self.active_session_id);
        };
        let was_active = self.active_session_id == Some(id);
        self.sessions.remove(pos);
        if !was_active {
            return (false, self.active_session_id);
        }
        if self.sessions.is_empty() {
            self.active_session_id = None;
            self.current_image_path = None;
            self.image_dims = None;
            self.detected_icc = None;
            self.video = VideoUiState::default();
            self.reset_to_original_for_import();
            self.media_mode = MediaMode::Photo;
            return (true, None);
        }
        let next_pos = pos.min(self.sessions.len() - 1);
        let next_id = self.sessions[next_pos].id;
        self.load_active_from_session_id(next_id);
        (true, Some(next_id))
    }

    pub fn batch_selected_count(&self) -> usize {
        self.sessions.iter().filter(|s| s.batch_selected).count()
    }

    pub fn toggle_batch_select(&mut self, id: u64, shift_range: bool) {
        if shift_range {
            if let (Some(anchor_id), Some(target_idx)) = (
                self.last_batch_anchor_id,
                self.sessions.iter().position(|s| s.id == id),
            ) {
                if let Some(anchor_idx) = self.sessions.iter().position(|s| s.id == anchor_id) {
                    let lo = anchor_idx.min(target_idx);
                    let hi = anchor_idx.max(target_idx);
                    for s in &mut self.sessions[lo..=hi] {
                        s.batch_selected = true;
                    }
                    self.last_batch_anchor_id = Some(id);
                    return;
                }
            }
        }
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
            s.batch_selected = !s.batch_selected;
            self.last_batch_anchor_id = Some(id);
        }
    }

    pub fn select_all_sessions(&mut self) {
        for s in &mut self.sessions {
            s.batch_selected = true;
        }
    }

    pub fn clear_batch_selection(&mut self) {
        for s in &mut self.sessions {
            s.batch_selected = false;
        }
    }

    /// Copy the active look recipe onto every batch-selected session while preserving
    /// each target's own `rotation` and `crop` and salting defect seeds per file.
    pub fn sync_active_look_to_batch_selected(&mut self) -> usize {
        self.sync_active_into_session();
        let active_id = self.active_session_id;
        let source_recipe = self.recipe.clone();
        let mut updated = 0usize;
        for s in &mut self.sessions {
            if !s.batch_selected || Some(s.id) == active_id {
                continue;
            }
            let keep_rot = s.recipe.rotation;
            let keep_crop = s.recipe.crop;
            let key = s.path.to_string_lossy().to_string();
            let mut next = source_recipe.with_batch_file_seed(&key);
            next.rotation = keep_rot;
            next.crop = keep_crop;
            s.undo_stack.push(s.recipe.clone());
            if s.undo_stack.len() > 60 {
                s.undo_stack.remove(0);
            }
            s.redo_stack.clear();
            s.recipe = next.clone();
            s.undo_baseline = next;
            updated += 1;
        }
        if updated > 0 {
            let cnt = updated.to_string();
            self.status_message = self.tr_fmt("status.batch_look_synced", &[("count", &cnt)]);
        }
        updated
    }

    pub fn active_session(&self) -> Option<&DocumentSession> {
        let id = self.active_session_id?;
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn active_session_mut(&mut self) -> Option<&mut DocumentSession> {
        let id = self.active_session_id?;
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    // --- Catalog & Recipe Helpers ---

    pub fn set_catalogs(&mut self, films: Vec<ProfileSummary>, prints: Vec<ProfileSummary>) {
        self.film_profiles = films.iter().map(|f| f.id.clone()).collect();
        self.print_profiles = prints.iter().map(|p| p.id.clone()).collect();
        self.film_catalog = films;
        self.print_catalog = prints;
        self.overlay_manifest = read_overlay_manifest(&self.store.spektrafilm_overlay_dir());
    }

    pub fn active_film_summary(&self) -> Option<&ProfileSummary> {
        self.film_catalog
            .iter()
            .find(|f| f.id == self.recipe.film_profile)
    }

    pub fn active_film_display_name(&self) -> String {
        if self.recipe.mode == WorkflowMode::LutPlusAnalogOptics {
            return self
                .recipe
                .lut
                .lut_name
                .clone()
                .unwrap_or_else(|| self.tr("app.mode_lut_optics_full").to_string());
        }
        if !self.recipe.film_active {
            return self.tr("app.no_film_original").to_string();
        }
        self.active_film_summary()
            .map(|s| s.display_name.clone())
            .unwrap_or_else(|| prettify_profile_id(&self.recipe.film_profile))
    }

    pub fn select_film_profile(&mut self, id: &str) {
        let had_match_grade = self.recipe.reference_grade.active;
        self.recipe.reference_grade.active = false;
        self.selected_match_index = None;
        if id.is_empty() || id == "none" {
            self.recipe.film_active = false;
            if had_match_grade || self.match_applied_softening {
                self.recipe.preconditioning.softening_sigma = 0.0;
                self.match_applied_softening = false;
            }
            self.mark_dirty();
            return;
        }
        if let Some(info) = self.film_catalog.iter().find(|f| f.id == id).cloned() {
            apply_stock_physical_defaults(&mut self.recipe, &info);
        } else {
            self.recipe.film_profile = id.to_string();
            self.recipe.film_active = true;
            self.recipe.print_profile = None;
            self.recipe.runtime.film_render.development_time = None;
        }
        self.mark_dirty();
    }

    pub fn apply_matched_candidate(&mut self, index: usize) -> bool {
        let Some(cand) = self
            .reference_match_report
            .as_ref()
            .and_then(|r| r.candidates.get(index))
            .cloned()
        else {
            return false;
        };
        let composed = compose_matched_recipe(&cand, &self.reference_controls, &self.recipe);
        self.recipe = composed;
        self.selected_match_index = Some(index);
        self.match_applied_softening = self.recipe.preconditioning.softening_sigma > 1e-4;
        self.mark_dirty();
        true
    }

    pub fn recompose_active_match(&mut self) {
        if let Some(idx) = self.selected_match_index {
            let _ = self.apply_matched_candidate(idx);
        } else if self.recipe.reference_grade.active {
            let f = self.reference_controls.color_fidelity.clamp(0.0, 1.0);
            self.recipe.reference_grade.strength = f;
            self.recipe.reference_grade.active = f > 1e-4;
            self.mark_dirty();
        }
    }

    pub fn clear_reference_grade(&mut self) {
        self.recipe.reference_grade.active = false;
        self.reference_controls.color_fidelity = 0.0;
        self.status_message = self.tr("status.match_grade_off").to_string();
        self.mark_dirty();
    }

    pub fn clear_reference_match(&mut self) {
        self.reference_image_path = None;
        self.reference_match_report = None;
        self.selected_match_index = None;
        self.reference_thumb_tex = None;
        self.reference_match_busy = false;
        if self.recipe.reference_grade.active {
            self.recipe.reference_grade.active = false;
            self.mark_dirty();
        }
    }

    pub fn reset_to_original_for_import(&mut self) {
        let keep_export = self.recipe.export.clone();
        let keep_input_override = self.recipe.input_color_space_override;
        let mut neutral = StudioRecipe::neutral_original();
        neutral.analog_video.model = AnalogVideoModel::VhsPhys;
        neutral.export = keep_export;
        neutral.input_color_space_override = keep_input_override;
        neutral.randomize_defect_seeds();
        self.recipe = neutral.clone();
        self.undo_baseline = neutral;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_undo_commit = false;
        self.selected_preset_id = None;
        self.selected_match_index = None;
        self.match_applied_softening = false;
        self.focus_pick_mode = false;
        self.crop_mode = false;
        self.crop_drag = CropDragKind::None;
        self.crop_draft = CropParams::default();
        self.depth_map_name = None;
        self.mark_project_saved();
    }

    pub fn refresh_user_library(&mut self) {
        self.presets = self.store.list_presets().unwrap_or_default();
        self.luts = self.store.list_luts().unwrap_or_default();
        self.overlay_manifest = read_overlay_manifest(&self.store.spektrafilm_overlay_dir());
    }

    pub fn mark_dirty(&mut self) {
        self.preview_dirty = true;
        if self.media_mode == MediaMode::Video {
            self.video.preview_dirty = true;
        }
        self.pending_undo_commit = true;
    }

    pub fn rotate_90_cw(&mut self) {
        self.recipe.rotation = self.recipe.rotation.rotate_cw();
        if self.recipe.crop.is_active() {
            self.recipe.crop = self.recipe.crop.rotate_cw();
        }
        if self.crop_mode {
            self.crop_draft = self.crop_draft.rotate_cw();
        }
        let deg = self.recipe.rotation.degrees_cw().to_string();
        self.status_message = self.tr_fmt("status.rotated", &[("deg", &deg)]);
        self.mark_dirty();
        if self.media_mode == MediaMode::Video {
            self.video.force_preview = true;
        }
    }

    pub fn rotate_90_ccw(&mut self) {
        self.recipe.rotation = self.recipe.rotation.rotate_ccw();
        if self.recipe.crop.is_active() {
            self.recipe.crop = self.recipe.crop.rotate_ccw();
        }
        if self.crop_mode {
            self.crop_draft = self.crop_draft.rotate_ccw();
        }
        let deg = self.recipe.rotation.degrees_cw().to_string();
        self.status_message = self.tr_fmt("status.rotated", &[("deg", &deg)]);
        self.mark_dirty();
        if self.media_mode == MediaMode::Video {
            self.video.force_preview = true;
        }
    }

    pub fn set_rotation(&mut self, rot: Rotation90) {
        if self.recipe.rotation != rot {
            self.recipe.rotation = rot;
            let deg = rot.degrees_cw().to_string();
            self.status_message = self.tr_fmt("status.rotated", &[("deg", &deg)]);
            self.mark_dirty();
            if self.media_mode == MediaMode::Video {
                self.video.force_preview = true;
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_count(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_count(&self) -> usize {
        self.redo_stack.len()
    }

    pub fn commit_undo_if_pending(&mut self, pointer_down: bool) {
        if !self.pending_undo_commit || pointer_down {
            return;
        }
        let prev_json = serde_json::to_string(&self.undo_baseline).ok();
        let curr_json = serde_json::to_string(&self.recipe).ok();
        if prev_json != curr_json {
            let old = std::mem::replace(&mut self.undo_baseline, self.recipe.clone());
            self.undo_stack.push(old);
            if self.undo_stack.len() > 60 {
                self.undo_stack.remove(0);
            }
            self.redo_stack.clear();
        }
        self.pending_undo_commit = false;
    }

    pub fn undo(&mut self) -> bool {
        self.commit_undo_if_pending(false);
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        let cur = std::mem::replace(&mut self.recipe, prev);
        self.redo_stack.push(cur);
        if self.redo_stack.len() > 60 {
            self.redo_stack.remove(0);
        }
        self.undo_baseline = self.recipe.clone();
        self.pending_undo_commit = false;
        self.focus_pick_mode = false;
        self.preview_dirty = true;
        if self.media_mode == MediaMode::Video {
            self.video.preview_dirty = true;
            self.video.force_preview = true;
        }
        self.status_message = self.tr("status.undo").to_string();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let cur = std::mem::replace(&mut self.recipe, next);
        self.undo_stack.push(cur);
        if self.undo_stack.len() > 60 {
            self.undo_stack.remove(0);
        }
        self.undo_baseline = self.recipe.clone();
        self.pending_undo_commit = false;
        self.focus_pick_mode = false;
        self.preview_dirty = true;
        if self.media_mode == MediaMode::Video {
            self.video.preview_dirty = true;
            self.video.force_preview = true;
        }
        self.status_message = self.tr("status.redo").to_string();
        true
    }

    pub fn reset_recipe_keep_export(&mut self) {
        self.commit_undo_if_pending(false);
        let keep_export = self.recipe.export.clone();
        self.recipe = StudioRecipe::neutral_original();
        self.recipe.analog_video.model = AnalogVideoModel::VhsPhys;
        self.recipe.export = keep_export;
        self.selected_preset_id = None;
        self.focus_pick_mode = false;
        self.crop_mode = false;
        self.crop_drag = CropDragKind::None;
        self.crop_draft = CropParams::default();
        self.mark_dirty();
        if self.media_mode == MediaMode::Video {
            self.video.force_preview = true;
        }
        self.commit_undo_if_pending(false);
        self.status_message = self.tr("status.reset_orig").to_string();
    }

    pub fn set_color_space(&mut self, space: WorkingColorSpace) {
        if self.recipe.export.output_color_space != space {
            self.recipe.export.output_color_space = space;
            self.mark_dirty();
        }
    }

    pub fn set_mode(&mut self, mode: WorkflowMode) {
        if self.recipe.mode != mode {
            self.recipe.mode = mode;
            if mode == WorkflowMode::LutPlusAnalogOptics {
                self.expanded_modules.insert(AccordionModule::Lut);
            }
            self.mark_dirty();
        }
    }

    pub fn import_lut_file(&mut self, path: &Path) -> Result<LutEntry> {
        let entry = self.store.import_lut(path)?;
        self.recipe.lut.lut_id = Some(entry.id.clone());
        self.recipe.lut.lut_name = Some(entry.display_name.clone());
        self.recipe.lut.input_space = entry.detected_space;
        if self.recipe.mode == WorkflowMode::Spektrafilm {
            self.recipe.mode = WorkflowMode::SpektrafilmPlusLut;
        }
        self.refresh_user_library();
        self.mark_dirty();
        self.status_message = self.tr_fmt("status.lut_imported", &[("name", &entry.display_name)]);
        Ok(entry)
    }

    pub fn save_current_preset(&mut self) -> Result<()> {
        if self.recipe.name.trim().is_empty() {
            self.recipe.name = self.tr("setup.look_name_default").to_string();
        }
        let path = self.store.save_preset(&self.recipe)?;
        self.refresh_user_library();
        if let Some(stem) = path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.trim_end_matches(".sfrecipe.json").to_string())
        {
            self.selected_preset_id = Some(stem);
        }
        let name = self.recipe.name.clone();
        self.mark_project_saved();
        self.status_message = self.tr_fmt("status.preset_saved", &[("name", &name)]);
        Ok(())
    }

    pub fn load_preset_by_id(&mut self, id: &str) -> Result<()> {
        let mut rec = self.store.load_preset(id)?;
        rec.randomize_defect_seeds();
        self.recipe = rec;
        self.selected_preset_id = Some(id.to_string());
        self.mark_dirty();
        let name = self.recipe.name.clone();
        self.status_message = self.tr_fmt("status.preset_loaded", &[("name", &name)]);
        Ok(())
    }

    pub fn reset_view(&mut self) {
        self.zoom = 1.0;
        self.pan = [0.0, 0.0];
    }

    pub fn zoom_to_actual_pixels(&mut self) {
        self.zoom = (1.0 / self.last_fit_scale.max(0.05)).clamp(0.2, 8.0);
        self.pan = [0.0, 0.0];
    }
}
