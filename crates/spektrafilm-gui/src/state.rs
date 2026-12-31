use std::path::{Path, PathBuf};

use anyhow::Result;
use spektrafilm_lut::LutColorSpace;
use spektrafilm_studio::{
    AnalogVideoModel, AppLanguage, AppReleaseInfo, LutEntry, OverlayManifest, PresetSummary,
    ProfileSummary, ReferenceMatchReport, ReferenceTransferControls, RemoteReleaseInfo,
    ResolvedLanguage, Rotation90, StagedAppUpdate, StudioRecipe, UserStore, WorkingColorSpace,
    WorkflowMode, apply_stock_physical_defaults, compose_matched_recipe, is_raw_extension,
    prettify_profile_id, read_overlay_manifest, tr, tr_catalog, tr_fmt,
};
use spektrafilm_video::{
    AudioMode, ClipRange, EncodeConfig, TemporalParams, VideoInfo, VideoRenderConfig,
};

use crate::theme::StudioThemeConfig;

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

/// Encoder choices exposed in the Video tab / export dialog.
pub const VIDEO_CODEC_CHOICES: &[(&str, &str)] = &[
    ("libx264", "H.264 · libx264"),
    ("libx265", "H.265/HEVC · libx265"),
    ("h264_nvenc", "H.264 · NVENC"),
    ("hevc_nvenc", "HEVC · NVENC"),
    ("prores_ks", "Apple ProRes · prores_ks"),
];

/// UI-side video editing state: clip metadata, trim/preview frame, temporal
/// film parameters and export settings. The actual rendering happens in the
/// video worker threads in `main.rs`.
#[derive(Debug, Clone)]
pub struct VideoUiState {
    pub path: Option<PathBuf>,
    pub info: Option<VideoInfo>,
    pub loading: bool,
    pub error: Option<String>,
    /// Preview/scrub frame in source frames.
    pub frame: u64,
    /// Inclusive trim start in source frames.
    pub trim_in: u64,
    /// Exclusive trim end in source frames (`None` = clip end / open).
    pub trim_out: Option<u64>,
    pub auto_preview: bool,
    pub preview_dirty: bool,
    /// One-shot manual preview request even when `auto_preview` is off.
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

    /// Reset trim/preview for a freshly opened clip; temporal and encoder
    /// choices are kept across clips.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Film,
    Match,
    Double,
    Optics,
    Grain,
    Darkroom,
    Frame,
    Scanner,
    Defects,
    Video,
    Lut,
    Setup,
}

impl InspectorTab {
    pub const ALL: &'static [InspectorTab] = &[
        InspectorTab::Film,
        InspectorTab::Match,
        InspectorTab::Double,
        InspectorTab::Optics,
        InspectorTab::Grain,
        InspectorTab::Darkroom,
        InspectorTab::Frame,
        InspectorTab::Scanner,
        InspectorTab::Defects,
        InspectorTab::Video,
        InspectorTab::Lut,
        InspectorTab::Setup,
    ];

    pub fn label(self) -> &'static str {
        self.label_for(ResolvedLanguage::De)
    }

    pub fn label_for(self, lang: ResolvedLanguage) -> &'static str {
        let key = match self {
            Self::Film => "tab.film",
            Self::Match => "tab.match",
            Self::Double => "tab.double",
            Self::Optics => "tab.optics",
            Self::Grain => "tab.grain",
            Self::Darkroom => "tab.darkroom",
            Self::Frame => "tab.frame",
            Self::Scanner => "tab.scanner",
            Self::Defects => "tab.defects",
            Self::Video => "tab.video",
            Self::Lut => "tab.lut",
            Self::Setup => "tab.setup",
        };
        tr(lang, key)
    }
}

/// Core UI state testable without creating a native window.
pub struct StudioAppState {
    pub store: UserStore,
    pub theme: StudioThemeConfig,
    pub theme_dirty: bool,
    pub recipe: StudioRecipe,
    pub active_tab: InspectorTab,
    pub media_mode: MediaMode,
    pub video: VideoUiState,
    pub film_category_filter: String,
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
    pub show_histogram: bool,
    pub inspector_collapsed: bool,
    pub focus_pick_mode: bool,
    pub show_focus_overlay: bool,
    pub depth_map_name: Option<String>,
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
    // Analog Reference Look Match state (persisted across target photo swaps for quick reuse)
    pub reference_image_path: Option<PathBuf>,
    pub reference_match_busy: bool,
    pub reference_match_report: Option<ReferenceMatchReport>,
    pub selected_match_index: Option<usize>,
    pub match_applied_softening: bool,
    pub reference_controls: ReferenceTransferControls,
    pub reference_thumb_tex: Option<egui::TextureHandle>,
    // Double exposure state (persisted across target photo swaps for creative series)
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
        // Default the GUI analog-video backend to physical VHS-Phys (still disabled by default).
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
        Self {
            store,
            theme,
            theme_dirty: false,
            recipe: initial_recipe.clone(),
            active_tab: InspectorTab::Film,
            media_mode: MediaMode::Photo,
            video: initial_video,
            film_category_filter: "all".to_string(),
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
            show_histogram: true,
            inspector_collapsed: false,
            focus_pick_mode: false,
            show_focus_overlay: true,
            depth_map_name: None,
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

    fn snapshot_parts(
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
        self.saved_project_snapshot = self.current_project_snapshot();
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.current_project_snapshot() != self.saved_project_snapshot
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
        // Switching manually to "Original" or another film stock always clears a previous
        // stock-specific / B&W residual reference grade and active match selection so dragging
        // Match sliders later can never silently revert the manually chosen film.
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

    /// Apply candidate `index` (0..3) from the active `reference_match_report` using current transfer controls.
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

    /// Re-compose the currently selected match candidate after adjusting any transfer slider/toggle.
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

    /// Turn off the residual OKLab reference color grade while keeping all matched physical film sliders.
    pub fn clear_reference_grade(&mut self) {
        self.recipe.reference_grade.active = false;
        self.reference_controls.color_fidelity = 0.0;
        self.status_message = self.tr("status.match_grade_off").to_string();
        self.mark_dirty();
    }

    /// Clear loaded reference image & match results.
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

    /// Reset to a clean neutral Original image state whenever a new photo is imported,
    /// preserving only the user's export preferences (Adobe RGB / sRGB, format, backend).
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

    /// Commit an undo snapshot once the pointer is released (coalesces continuous slider drags into 1 step).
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

    /// Reset all look parameters back to neutral Original while preserving export settings (undoable via Ctrl+Z).
    pub fn reset_recipe_keep_export(&mut self) {
        self.commit_undo_if_pending(false);
        let keep_export = self.recipe.export.clone();
        self.recipe = StudioRecipe::neutral_original();
        self.recipe.analog_video.model = AnalogVideoModel::VhsPhys;
        self.recipe.export = keep_export;
        self.selected_preset_id = None;
        self.focus_pick_mode = false;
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
            if mode == WorkflowMode::LutPlusAnalogOptics
                && matches!(self.active_tab, InspectorTab::Film | InspectorTab::Darkroom)
            {
                self.active_tab = InspectorTab::Lut;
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

    /// Set zoom factor to true 1:1 actual pixels based on the canvas's most recent `fit_scale`.
    pub fn zoom_to_actual_pixels(&mut self) {
        self.zoom = (1.0 / self.last_fit_scale.max(0.05)).clamp(0.2, 8.0);
        self.pan = [0.0, 0.0];
    }
}
