use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};
use spektrafilm_lut::LutColorSpace;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    AnalogVideoModel, AppLanguage, AppReleaseInfo, CropAspectPreset, CropOrientation, CropParams,
    DepthMapBuf, ExportBackend, ExportFormat, LoadedImage, LutEntry, OverlayManifest,
    PresetSummary, ProfileSummary, ReferenceMatchReport, ReferenceTransferControls,
    RemoteReleaseInfo, ResolvedLanguage, Rotation90, StagedAppUpdate, StudioEngine, StudioRecipe,
    UserStore, WorkingColorSpace, WorkflowMode, apply_stock_physical_defaults,
    compose_matched_recipe, is_raw_extension, prettify_profile_id, read_overlay_manifest, tr,
};
use spektrafilm_video::{
    AudioMode, ClipRange, EncodeConfig, FfmpegTools, TemporalParams, VideoInfo, VideoRenderConfig,
    probe_hw_encoders,
};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HwEncodersDto {
    pub h264: Option<String>,
    pub h265: Option<String>,
    pub av1: Option<String>,
}

pub const PREVIEW_MAX_DIM: u32 = 1600;
pub const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/icon/laterna_magica_256.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    #[default]
    Photo,
    Video,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DroppedFileKind {
    Image,
    Video,
    Lut,
    Recipe,
    PresetBundle,
    SpektrafilmArchive,
    Unsupported,
}

pub fn classify_file(path: &Path) -> DroppedFileKind {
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
        Some(ext) if spektrafilm_studio::io::is_known_image_extension(ext) => DroppedFileKind::Image,
        Some(
            "mp4" | "mov" | "mkv" | "webm" | "m4v" | "avi" | "mts" | "m2ts" | "ts" | "mpg"
            | "mpeg" | "wmv" | "flv" | "ogv" | "3gp" | "mxf" | "vob" | "y4m" | "apng",
        ) => DroppedFileKind::Video,
        Some("cube" | "vlt" | "3dl" | "csp" | "look" | "clf") => DroppedFileKind::Lut,
        Some("json") => DroppedFileKind::Recipe,
        Some("zip") => DroppedFileKind::SpektrafilmArchive,
        _ => {
            if path.is_file() {
                if image::ImageReader::open(path)
                    .ok()
                    .and_then(|r| r.with_guessed_format().ok())
                    .and_then(|r| r.format())
                    .is_some()
                {
                    return DroppedFileKind::Image;
                }
                if spektrafilm_video::probe_video_file(path, None).is_ok() {
                    return DroppedFileKind::Video;
                }
            }
            DroppedFileKind::Unsupported
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiPrefs {
    pub preset_name: String,
    pub language: AppLanguage,
    pub glass_opacity: f32,
    pub ambient_bg_opacity: f32,
    pub show_filmstrip: bool,
    pub auto_check_app_updates: bool,
    pub auto_download_app_updates: bool,
    // Keep extra legacy egui fields untouched via serde default if reloaded later
    #[serde(default = "default_true")]
    pub glass_ui: bool,
    #[serde(default)]
    pub tactile_shadows: bool,
    #[serde(default)]
    pub canvas_card_shadow: bool,
    #[serde(default = "default_gpu_backend_pref")]
    pub gpu_backend_pref: String,
}

fn default_true() -> bool {
    true
}

fn default_gpu_backend_pref() -> String {
    "auto".into()
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            preset_name: "Laterna Tactile".into(),
            language: AppLanguage::Auto,
            glass_opacity: 0.66,
            ambient_bg_opacity: 0.08,
            show_filmstrip: true,
            auto_check_app_updates: true,
            auto_download_app_updates: true,
            glass_ui: true,
            tactile_shadows: false,
            canvas_card_shadow: false,
            gpu_backend_pref: default_gpu_backend_pref(),
        }
    }
}

impl UiPrefs {
    pub fn load_or_default(path: &Path) -> Self {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(mut p) = serde_json::from_str::<Self>(&raw) {
                p.glass_opacity = p.glass_opacity.clamp(0.35, 0.96);
                p.ambient_bg_opacity = p.ambient_bg_opacity.clamp(0.0, 0.25);
                return p;
            }
        }
        Self::default()
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoSessionState {
    pub info: Option<VideoInfo>,
    pub loading: bool,
    pub error: Option<String>,
    pub frame: u64,
    pub trim_in: u64,
    pub trim_out: Option<u64>,
    pub temporal: TemporalParams,
    pub preview_max_dim: u32,
    pub output_max_dim: Option<u32>,
    pub codec: String,
    pub crf: u32,
    pub encoder_preset: String,
    pub audio_copy: bool,
    pub parallel_encode: bool,
    #[serde(default)]
    pub use_hardware_encoder: bool,
    pub overwrite: bool,
    pub loop_enabled: bool,
    pub playing: bool,
    pub last_preview_frame: Option<u64>,
    pub last_preview_ms: Option<u64>,
    pub last_preview_backend: Option<String>,
}

impl Default for VideoSessionState {
    fn default() -> Self {
        Self {
            info: None,
            loading: false,
            error: None,
            frame: 0,
            trim_in: 0,
            trim_out: None,
            temporal: TemporalParams::default(),
            preview_max_dim: 960,
            output_max_dim: None,
            codec: "libx264".into(),
            crf: 18,
            encoder_preset: "medium".into(),
            audio_copy: true,
            parallel_encode: true,
            use_hardware_encoder: false,
            overwrite: false,
            loop_enabled: false,
            playing: false,
            last_preview_frame: None,
            last_preview_ms: None,
            last_preview_backend: None,
        }
    }
}

impl VideoSessionState {
    pub fn total_frames(&self) -> Option<u64> {
        self.info.as_ref().and_then(|i| i.frame_count).or_else(|| {
            self.info.as_ref().and_then(|i| {
                i.duration_secs
                    .map(|d| (d * i.fps.as_f64()).round().max(1.0) as u64)
            })
        })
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
                pixel_format: "yuv420p".into(),
                use_hardware_encoder: self.use_hardware_encoder,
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
}

pub struct SessionRecord {
    pub id: u64,
    pub path: PathBuf,
    pub display_name: String,
    pub media_kind: MediaKind,
    pub recipe: StudioRecipe,
    pub video: VideoSessionState,
    pub undo_stack: Vec<StudioRecipe>,
    pub redo_stack: Vec<StudioRecipe>,
    pub saved_snapshot: String,
    pub image_dims: Option<(u32, u32)>,
    pub detected_icc: Option<WorkingColorSpace>,
    pub rating: u8,
    pub flagged: bool,
    pub batch_selected: bool,
    pub strip_thumb_gen: u64,
    pub selected_preset_id: Option<String>,
    pub depth_map_path: Option<PathBuf>,
    pub depth_map_name: Option<String>,
    pub depth_map: Option<Arc<DepthMapBuf>>,
}

impl SessionRecord {
    pub fn snapshot(&self) -> String {
        serde_json::to_string(&(
            &self.recipe,
            &self.video.temporal,
            self.video.trim_in,
            self.video.trim_out,
        ))
        .unwrap_or_default()
    }

    pub fn is_dirty(&self) -> bool {
        self.snapshot() != self.saved_snapshot
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummaryDto {
    pub id: u64,
    pub path: String,
    pub display_name: String,
    pub media_kind: MediaKind,
    pub rating: u8,
    pub flagged: bool,
    pub batch_selected: bool,
    pub is_dirty: bool,
    pub has_thumb: bool,
    pub thumb_gen: u64,
    pub image_dims: Option<(u32, u32)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateStateDto {
    pub phase: String,
    pub progress: f32,
    pub error: Option<String>,
    pub release: Option<AppReleaseInfo>,
    pub staged: Option<StagedAppUpdate>,
    pub portable_install: bool,
}

impl Default for AppUpdateStateDto {
    fn default() -> Self {
        Self {
            phase: "idle".into(),
            progress: 0.0,
            error: None,
            release: None,
            staged: None,
            portable_install: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistogramData {
    pub r: Vec<f32>,
    pub g: Vec<f32>,
    pub b: Vec<f32>,
    pub luma: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiSnapshot {
    pub active_session_id: Option<u64>,
    pub media_mode: MediaKind,
    pub sessions: Vec<SessionSummaryDto>,
    pub batch_selected_count: usize,
    pub recipe: StudioRecipe,
    pub active_film_name: String,
    pub image_dims: Option<(u32, u32)>,
    pub rotated_dims: Option<(u32, u32)>,
    pub detected_icc: Option<WorkingColorSpace>,
    pub video: VideoSessionState,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_count: usize,
    pub redo_count: usize,
    pub has_unsaved_changes: bool,
    pub crop_mode: bool,
    pub crop_draft: CropParams,
    pub depth_map_name: Option<String>,
    pub depth_preview_gen: u64,
    pub depth_estimating: bool,
    pub depth_provider: Option<String>,
    pub selected_preset_id: Option<String>,
    pub presets: Vec<PresetSummary>,
    pub luts: Vec<LutEntry>,
    pub film_catalog: Vec<ProfileSummary>,
    pub print_catalog: Vec<ProfileSummary>,
    pub film_thumb_gens: HashMap<String, u64>,
    pub film_thumb_orig_gen: u64,
    pub preset_thumb_gens: HashMap<String, HashMap<String, u64>>,
    pub hw_encoders: HwEncodersDto,
    pub reference_path: Option<String>,
    pub reference_busy: bool,
    pub reference_report: Option<ReferenceMatchReport>,
    pub selected_match_index: Option<usize>,
    pub reference_controls: ReferenceTransferControls,
    pub ref_thumb_gen: u64,
    pub second_exposure_path: Option<String>,
    pub second_exposure_dims: Option<(u32, u32)>,
    pub exp2_thumb_gen: u64,
    pub ambient_gen: u64,
    pub original_gen: u64,
    pub processed_gen: u64,
    pub last_histogram: Option<HistogramData>,
    pub last_render_ms: Option<u64>,
    pub last_backend: String,
    pub active_gpu_adapter: String,
    pub exporting: bool,
    pub export_progress: f32,
    pub status_message: String,
    pub error_message: Option<String>,
    pub prefs: UiPrefs,
    pub resolved_lang: String,
    pub overlay_manifest: Option<OverlayManifest>,
    pub updater_repo: String,
    pub updater_remote: Option<RemoteReleaseInfo>,
    pub updater_busy: bool,
    pub updater_status: Option<String>,
    pub app_update: AppUpdateStateDto,
    pub s9_export_space: LutColorSpace,
    pub s9_export_size: usize,
}

#[derive(Default)]
pub struct MediaBlobCache {
    pub processed_rgba: Option<(u64, u32, u32, Vec<u8>)>,
    pub original_rgba: Option<(u64, u32, u32, Vec<u8>)>,
    pub ambient_bmp: Option<(u64, Vec<u8>)>,
    pub film_thumbs_bmp: HashMap<String, (u64, Vec<u8>)>,
    pub film_thumb_orig_bmp: Option<(u64, Vec<u8>)>,
    pub strip_thumbs_bmp: HashMap<u64, (u64, Vec<u8>)>,
    pub ref_thumb_bmp: Option<(u64, Vec<u8>)>,
    pub exp2_thumb_bmp: Option<(u64, Vec<u8>)>,
    pub depth_preview_bmp: Option<(u64, Vec<u8>)>,
    pub preset_thumbs_bmp: HashMap<(String, String), (u64, Vec<u8>)>,
}

pub struct CoreState {
    pub engine: Arc<StudioEngine>,
    pub store: UserStore,
    pub data_dir: PathBuf,
    pub prefs: UiPrefs,
    pub film_catalog: Vec<ProfileSummary>,
    pub print_catalog: Vec<ProfileSummary>,
    pub presets: Vec<PresetSummary>,
    pub luts: Vec<LutEntry>,
    pub sessions: Vec<SessionRecord>,
    pub active_session_id: Option<u64>,
    pub next_session_id: u64,
    pub last_batch_anchor_id: Option<u64>,
    pub photo_lru: Vec<(u64, Arc<LoadedImage>, Arc<ImageBuf>)>,
    pub loaded_image: Option<Arc<LoadedImage>>,
    pub preview_input: Option<Arc<ImageBuf>>,
    pub crop_mode: bool,
    pub crop_draft: CropParams,
    pub preview_gen: u64,
    pub video_preview_gen: u64,
    pub playback_gen: u64,
    pub film_thumb_gen: u64,
    pub film_thumb_orig_gen: u64,
    pub film_thumb_gens: HashMap<String, u64>,
    pub film_thumb_session_id: Option<u64>,
    pub preset_thumb_gen: u64,
    pub preset_thumb_gens: HashMap<String, HashMap<String, u64>>,
    pub preset_thumb_session_id: Option<u64>,
    pub thumb_base: Option<Arc<ImageBuf>>,
    pub depth_preview_gen: u64,
    pub depth_estimating: bool,
    pub depth_provider: Option<String>,
    pub hw_encoders: HwEncodersDto,
    pub ambient_gen: u64,
    pub original_gen: u64,
    pub processed_gen: u64,
    pub original_rotation: Rotation90,
    pub last_histogram: Option<HistogramData>,
    pub last_render_ms: Option<u64>,
    pub last_backend: String,
    pub preview_cache_epoch: u64,
    pub reference_path: Option<PathBuf>,
    pub reference_busy: bool,
    pub reference_report: Option<ReferenceMatchReport>,
    pub selected_match_index: Option<usize>,
    pub match_applied_softening: bool,
    pub reference_controls: ReferenceTransferControls,
    pub ref_thumb_gen: u64,
    pub second_exposure_path: Option<PathBuf>,
    pub second_exposure_dims: Option<(u32, u32)>,
    pub second_exposure_loaded: Option<Arc<LoadedImage>>,
    pub second_exposure_preview: Option<Arc<ImageBuf>>,
    pub exp2_thumb_gen: u64,
    pub overlay_manifest: Option<OverlayManifest>,
    pub updater_repo: String,
    pub updater_remote: Option<RemoteReleaseInfo>,
    pub updater_busy: bool,
    pub updater_status: Option<String>,
    pub app_update: AppUpdateStateDto,
    pub exporting: bool,
    pub export_progress: f32,
    pub allow_close_now: bool,
    pub status_message: String,
    pub error_message: Option<String>,
    pub s9_export_space: LutColorSpace,
    pub s9_export_size: usize,
    pub neutral_fallback_recipe: StudioRecipe,
    pub cancel_preview: Arc<AtomicBool>,
    pub cancel_video_preview: Arc<AtomicBool>,
    pub cancel_playback: Arc<AtomicBool>,
    pub cancel_film_thumbs: Arc<AtomicBool>,
    pub cancel_preset_thumbs: Arc<AtomicBool>,
    pub cancel_export: Arc<AtomicBool>,
    pub cancel_app_update: Arc<AtomicBool>,
    pub film_category_priority: String,
}

impl CoreState {
    pub fn new(engine: Arc<StudioEngine>, store: UserStore, data_dir: PathBuf) -> Self {
        let prefs = UiPrefs::load_or_default(&store.ui_theme_path());
        let overlay = store.spektrafilm_overlay_dir();
        let film_catalog = engine
            .list_film_profile_summaries(Some(&overlay))
            .unwrap_or_default();
        let print_catalog = engine
            .list_print_profile_summaries(Some(&overlay))
            .unwrap_or_default();
        let presets = store.list_presets().unwrap_or_default();
        let luts = store.list_luts().unwrap_or_default();
        let overlay_manifest = read_overlay_manifest(&overlay);
        let lang = prefs.language.resolve();
        let mut neutral = StudioRecipe::neutral_original();
        neutral.analog_video.model = AnalogVideoModel::VhsPhys;
        neutral.randomize_defect_seeds();
        let portable_install = spektrafilm_studio::current_install_dir()
            .is_some_and(|d| spektrafilm_studio::is_portable_windows_install(&d));
        let mut app_update = AppUpdateStateDto {
            portable_install,
            ..Default::default()
        };
        if let Some(staged) =
            spektrafilm_studio::load_staged_update(store.root(), spektrafilm_studio::CURRENT_APP_VERSION)
        {
            app_update.phase = "ready".into();
            app_update.staged = Some(staged);
        }

        Self {
            engine,
            store,
            data_dir,
            prefs,
            film_catalog,
            print_catalog,
            presets,
            luts,
            sessions: Vec::new(),
            active_session_id: None,
            next_session_id: 1,
            last_batch_anchor_id: None,
            photo_lru: Vec::new(),
            loaded_image: None,
            preview_input: None,
            crop_mode: false,
            crop_draft: CropParams::default(),
            preview_gen: 0,
            video_preview_gen: 0,
            playback_gen: 0,
            film_thumb_gen: 0,
            film_thumb_orig_gen: 0,
            film_thumb_gens: HashMap::new(),
            film_thumb_session_id: None,
            preset_thumb_gen: 0,
            preset_thumb_gens: HashMap::new(),
            preset_thumb_session_id: None,
            thumb_base: None,
            depth_preview_gen: 0,
            depth_estimating: false,
            depth_provider: None,
            hw_encoders: FfmpegTools::discover(None)
                .map(|t| {
                    let av = probe_hw_encoders(&t);
                    HwEncodersDto {
                        h264: av.h264.map(String::from),
                        h265: av.h265.map(String::from),
                        av1: av.av1.map(String::from),
                    }
                })
                .unwrap_or_default(),
            ambient_gen: 0,
            original_gen: 0,
            processed_gen: 0,
            original_rotation: Rotation90::Deg0,
            last_histogram: None,
            last_render_ms: None,
            last_backend: "GPU".into(),
            preview_cache_epoch: 0,
            reference_path: None,
            reference_busy: false,
            reference_report: None,
            selected_match_index: None,
            match_applied_softening: false,
            reference_controls: ReferenceTransferControls::default(),
            ref_thumb_gen: 0,
            second_exposure_path: None,
            second_exposure_dims: None,
            second_exposure_loaded: None,
            second_exposure_preview: None,
            exp2_thumb_gen: 0,
            overlay_manifest,
            updater_repo: "andreavolpato/spektrafilm".into(),
            updater_remote: None,
            updater_busy: false,
            updater_status: None,
            app_update,
            exporting: false,
            export_progress: 0.0,
            allow_close_now: false,
            status_message: tr(lang, "status.ready").into(),
            error_message: None,
            s9_export_space: LutColorSpace::VLog,
            s9_export_size: 33,
            neutral_fallback_recipe: neutral,
            cancel_preview: Arc::new(AtomicBool::new(false)),
            cancel_video_preview: Arc::new(AtomicBool::new(false)),
            cancel_playback: Arc::new(AtomicBool::new(false)),
            cancel_film_thumbs: Arc::new(AtomicBool::new(false)),
            cancel_preset_thumbs: Arc::new(AtomicBool::new(false)),
            cancel_export: Arc::new(AtomicBool::new(false)),
            cancel_app_update: Arc::new(AtomicBool::new(false)),
            film_category_priority: "all".into(),
        }
    }

    pub fn lang(&self) -> ResolvedLanguage {
        self.prefs.language.resolve()
    }

    pub fn active_session(&self) -> Option<&SessionRecord> {
        let id = self.active_session_id?;
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn active_session_mut(&mut self) -> Option<&mut SessionRecord> {
        let id = self.active_session_id?;
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    pub fn current_recipe(&self) -> &StudioRecipe {
        self.active_session()
            .map(|s| &s.recipe)
            .unwrap_or(&self.neutral_fallback_recipe)
    }

    pub fn push_undo_snapshot(&mut self, prev: StudioRecipe) {
        if let Some(s) = self.active_session_mut() {
            if serde_json::to_string(&prev).ok() != serde_json::to_string(&s.recipe).ok() {
                s.undo_stack.push(prev);
                if s.undo_stack.len() > 60 {
                    s.undo_stack.remove(0);
                }
                s.redo_stack.clear();
            }
        }
    }

    pub fn active_film_name(&self) -> String {
        let lang = self.lang();
        let rec = self.current_recipe();
        if rec.mode == WorkflowMode::LutPlusAnalogOptics {
            return rec
                .lut
                .lut_name
                .clone()
                .unwrap_or_else(|| tr(lang, "app.mode_lut_optics_full").into());
        }
        if !rec.film_active {
            return tr(lang, "app.no_film_original").into();
        }
        self.film_catalog
            .iter()
            .find(|f| f.id == rec.film_profile)
            .map(|f| f.display_name.clone())
            .unwrap_or_else(|| prettify_profile_id(&rec.film_profile))
    }

    pub fn select_film_on_active(&mut self, id: &str) {
        let prev = self.current_recipe().clone();
        let summary = self.film_catalog.iter().find(|f| f.id == id).cloned();
        let match_soft = self.match_applied_softening;
        let mut clear_soft = false;
        let target = if let Some(s) = self.active_session_mut() {
            &mut s.recipe
        } else {
            &mut self.neutral_fallback_recipe
        };
        let had_grade = target.reference_grade.active;
        target.reference_grade.active = false;
        if id.is_empty() || id == "none" {
            target.film_active = false;
            if had_grade || match_soft {
                target.preconditioning.softening_sigma = 0.0;
                clear_soft = true;
            }
        } else if let Some(info) = summary {
            apply_stock_physical_defaults(target, &info);
        } else {
            target.film_profile = id.to_string();
            target.film_active = true;
            target.print_profile = None;
            target.runtime.film_render.development_time = None;
        }
        if clear_soft {
            self.match_applied_softening = false;
        }
        self.selected_match_index = None;
        self.push_undo_snapshot(prev);
    }

    pub fn register_or_activate_session(
        &mut self,
        path: PathBuf,
        media_kind: MediaKind,
        make_active: bool,
    ) -> (u64, bool) {
        if let Some(existing) = self.sessions.iter().find(|s| s.path == path).map(|s| s.id) {
            if make_active {
                self.active_session_id = Some(existing);
                self.crop_mode = false;
            }
            return (existing, false);
        }
        let id = self.next_session_id;
        self.next_session_id += 1;
        let display_name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let mut neutral = StudioRecipe::neutral_original();
        neutral.analog_video.model = AnalogVideoModel::VhsPhys;
        neutral.export = self.current_recipe().export.clone();
        neutral.input_color_space_override = self.current_recipe().input_color_space_override;
        neutral.randomize_defect_seeds();
        let video = VideoSessionState::default();
        let saved_snapshot = serde_json::to_string(&(
            &neutral,
            &video.temporal,
            video.trim_in,
            video.trim_out,
        ))
        .unwrap_or_default();
        self.sessions.push(SessionRecord {
            id,
            path,
            display_name,
            media_kind,
            recipe: neutral,
            video,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            saved_snapshot,
            image_dims: None,
            detected_icc: None,
            rating: 0,
            flagged: false,
            batch_selected: false,
            strip_thumb_gen: 0,
            selected_preset_id: None,
            depth_map_path: None,
            depth_map_name: None,
            depth_map: None,
        });
        if make_active {
            self.active_session_id = Some(id);
            self.crop_mode = false;
            self.crop_draft = CropParams::default();
        }
        (id, true)
    }

    pub fn push_photo_lru(&mut self, id: u64, loaded: Arc<LoadedImage>, preview: Arc<ImageBuf>) {
        const PHOTO_LRU_MAX_BYTES: usize = 2 * 1024 * 1024 * 1024; // 2 GiB budget for 96–100 MP workflows
        self.photo_lru.retain(|(sid, _, _)| *sid != id);
        self.photo_lru.push((id, loaded, preview));
        let entry_bytes = |l: &LoadedImage, p: &ImageBuf| {
            let scalar_bytes = std::mem::size_of::<spektrafilm_math::precision::Scalar>();
            (l.linear_rec2020.data.len() + p.data.len()) * scalar_bytes
        };
        while self.photo_lru.len() > 1 {
            let total: usize = self
                .photo_lru
                .iter()
                .map(|(_, l, p)| entry_bytes(l, p))
                .sum();
            if total <= PHOTO_LRU_MAX_BYTES && self.photo_lru.len() <= 5 {
                break;
            }
            self.photo_lru.remove(0);
        }
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.sessions.iter().any(|s| s.is_dirty())
    }

    pub fn sync_active_look_to_batch(&mut self) -> usize {
        let Some(active_id) = self.active_session_id else {
            return 0;
        };
        let src = self.current_recipe().clone();
        let mut updated = 0usize;
        for s in &mut self.sessions {
            if !s.batch_selected || s.id == active_id {
                continue;
            }
            let keep_rot = s.recipe.rotation;
            let keep_crop = s.recipe.crop;
            let key = s.path.to_string_lossy().to_string();
            let mut next = src.with_batch_file_seed(&key);
            next.rotation = keep_rot;
            next.crop = keep_crop;
            s.undo_stack.push(s.recipe.clone());
            if s.undo_stack.len() > 60 {
                s.undo_stack.remove(0);
            }
            s.redo_stack.clear();
            s.recipe = next;
            updated += 1;
        }
        updated
    }

    pub fn apply_match_candidate(&mut self, index: usize) -> bool {
        let Some(cand) = self
            .reference_report
            .as_ref()
            .and_then(|r| r.candidates.get(index))
            .cloned()
        else {
            return false;
        };
        let prev = self.current_recipe().clone();
        let composed = compose_matched_recipe(&cand, &self.reference_controls, &prev);
        let applied_soft = composed.preconditioning.softening_sigma > 1e-4;
        if let Some(s) = self.active_session_mut() {
            s.recipe = composed;
        } else {
            self.neutral_fallback_recipe = composed;
        }
        self.selected_match_index = Some(index);
        self.match_applied_softening = applied_soft;
        self.push_undo_snapshot(prev);
        true
    }

    pub fn reset_module_on_active(&mut self, module: &str) {
        let prev = self.current_recipe().clone();
        let def = StudioRecipe::neutral_original();
        let mut clear_grade = false;
        if let Some(s) = self.active_session_mut() {
            let r = &mut s.recipe;
            match module {
                "film" => {
                    r.film_active = false;
                    r.film_profile = def.film_profile;
                    r.print_profile = None;
                    r.scan_film = def.scan_film;
                    r.direct_negative_scan = false;
                    r.force_print_positive = false;
                    r.runtime.camera.film_format_mm = def.runtime.camera.film_format_mm;
                    r.runtime.camera.exposure_compensation_ev = 0.0;
                    r.runtime.camera.auto_exposure = def.runtime.camera.auto_exposure;
                    r.runtime.film_render.density_curve_gamma = 1.0;
                    r.runtime.film_render.development_time = None;
                    r.runtime.film_render.dir_couplers = def.runtime.film_render.dir_couplers;
                    r.runtime.enlarger = def.runtime.enlarger;
                    r.runtime.print_render = def.runtime.print_render;
                    r.darkroom_toning = def.darkroom_toning;
                    r.reference_grade.active = false;
                    clear_grade = true;
                }
                "optics" => {
                    r.vintage_bokeh = def.vintage_bokeh;
                    r.creative_optics = def.creative_optics;
                    r.chromatic_aberration = def.chromatic_aberration;
                    r.preconditioning = def.preconditioning;
                    r.runtime.camera.lens_blur_um = 0.0;
                    r.runtime.camera.filter_uv = def.runtime.camera.filter_uv;
                    r.runtime.camera.filter_ir = def.runtime.camera.filter_ir;
                }
                "grain" => {
                    r.runtime.film_render.grain = def.runtime.film_render.grain;
                    r.grain_style = def.grain_style;
                    r.runtime.film_render.halation = def.runtime.film_render.halation;
                    r.runtime.camera.diffusion_filter = def.runtime.camera.diffusion_filter;
                }
                "match" => {
                    r.reference_grade.active = false;
                    clear_grade = true;
                }
                "double" => {
                    r.double_exposure = def.double_exposure;
                }
                "frame" => {
                    r.paper_frame = def.paper_frame;
                    r.crop = CropParams::default();
                    r.rotation = Rotation90::Deg0;
                    self.crop_mode = false;
                    self.crop_draft = CropParams::default();
                }
                "video" => {
                    let mut av = def.analog_video;
                    av.model = AnalogVideoModel::VhsPhys;
                    r.analog_video = av;
                    s.video.temporal = TemporalParams::default();
                }
                "scan_defects" => {
                    r.runtime.scanner = def.runtime.scanner;
                    r.scanner_fx = def.scanner_fx;
                    r.analog_defects = def.analog_defects;
                }
                "lut" => {
                    r.lut = def.lut;
                    r.mode = WorkflowMode::Spektrafilm;
                }
                _ => {}
            }
        }
        if clear_grade {
            self.selected_match_index = None;
            self.reference_controls.color_fidelity = 0.0;
        }
        self.push_undo_snapshot(prev);
    }

    pub fn reload_catalogs(&mut self) {
        let overlay = self.store.spektrafilm_overlay_dir();
        self.film_catalog = self
            .engine
            .list_film_profile_summaries(Some(&overlay))
            .unwrap_or_default();
        self.print_catalog = self
            .engine
            .list_print_profile_summaries(Some(&overlay))
            .unwrap_or_default();
        self.presets = self.store.list_presets().unwrap_or_default();
        self.luts = self.store.list_luts().unwrap_or_default();
        self.overlay_manifest = read_overlay_manifest(&overlay);
        self.preview_cache_epoch = self.preview_cache_epoch.wrapping_add(1);
    }

    pub fn to_snapshot(&self, blobs: &MediaBlobCache) -> UiSnapshot {
        let active = self.active_session();
        let rec = active
            .map(|s| s.recipe.clone())
            .unwrap_or_else(|| self.neutral_fallback_recipe.clone());
        let media_mode = active.map(|s| s.media_kind).unwrap_or(MediaKind::Photo);
        let image_dims = active.and_then(|s| s.image_dims);
        let video = active.map(|s| s.video.clone()).unwrap_or_default();
        let base_dims = if media_mode == MediaKind::Video {
            video.info.as_ref().map(|i| (i.width, i.height))
        } else {
            image_dims
        };
        let rotated_dims = base_dims.map(|(w, h)| rec.rotation.rotated_dimensions(w, h));
        let sessions: Vec<SessionSummaryDto> = self
            .sessions
            .iter()
            .map(|s| SessionSummaryDto {
                id: s.id,
                path: s.path.display().to_string(),
                display_name: s.display_name.clone(),
                media_kind: s.media_kind,
                rating: s.rating,
                flagged: s.flagged,
                batch_selected: s.batch_selected,
                is_dirty: s.is_dirty(),
                has_thumb: blobs.strip_thumbs_bmp.contains_key(&s.id),
                thumb_gen: s.strip_thumb_gen,
                image_dims: s.image_dims,
            })
            .collect();
        let batch_selected_count = self.sessions.iter().filter(|s| s.batch_selected).count();

        UiSnapshot {
            active_session_id: self.active_session_id,
            media_mode,
            sessions,
            batch_selected_count,
            recipe: rec,
            active_film_name: self.active_film_name(),
            image_dims,
            rotated_dims,
            detected_icc: active.and_then(|s| s.detected_icc),
            video,
            can_undo: active.is_some_and(|s| !s.undo_stack.is_empty()),
            can_redo: active.is_some_and(|s| !s.redo_stack.is_empty()),
            undo_count: active.map(|s| s.undo_stack.len()).unwrap_or(0),
            redo_count: active.map(|s| s.redo_stack.len()).unwrap_or(0),
            has_unsaved_changes: self.has_unsaved_changes(),
            crop_mode: self.crop_mode,
            crop_draft: self.crop_draft,
            depth_map_name: active.and_then(|s| s.depth_map_name.clone()),
            depth_preview_gen: self.depth_preview_gen,
            depth_estimating: self.depth_estimating,
            depth_provider: self.depth_provider.clone(),
            selected_preset_id: active.and_then(|s| s.selected_preset_id.clone()),
            presets: self.presets.clone(),
            luts: self.luts.clone(),
            film_catalog: self.film_catalog.clone(),
            print_catalog: self.print_catalog.clone(),
            film_thumb_gens: self.film_thumb_gens.clone(),
            film_thumb_orig_gen: self.film_thumb_orig_gen,
            preset_thumb_gens: self.preset_thumb_gens.clone(),
            hw_encoders: self.hw_encoders.clone(),
            reference_path: self.reference_path.as_ref().map(|p| p.display().to_string()),
            reference_busy: self.reference_busy,
            reference_report: self.reference_report.clone(),
            selected_match_index: self.selected_match_index,
            reference_controls: self.reference_controls.clone(),
            ref_thumb_gen: self.ref_thumb_gen,
            second_exposure_path: self
                .second_exposure_path
                .as_ref()
                .map(|p| p.display().to_string()),
            second_exposure_dims: self.second_exposure_dims,
            exp2_thumb_gen: self.exp2_thumb_gen,
            ambient_gen: self.ambient_gen,
            original_gen: self.original_gen,
            processed_gen: self.processed_gen,
            last_histogram: self.last_histogram.clone(),
            last_render_ms: self.last_render_ms,
            last_backend: self.last_backend.clone(),
            active_gpu_adapter: self.engine.active_adapter_summary(),
            exporting: self.exporting,
            export_progress: self.export_progress,
            status_message: self.status_message.clone(),
            error_message: self.error_message.clone(),
            prefs: self.prefs.clone(),
            resolved_lang: self.lang().code().to_string(),
            overlay_manifest: self.overlay_manifest.clone(),
            updater_repo: self.updater_repo.clone(),
            updater_remote: self.updater_remote.clone(),
            updater_busy: self.updater_busy,
            updater_status: self.updater_status.clone(),
            app_update: self.app_update.clone(),
            s9_export_space: self.s9_export_space,
            s9_export_size: self.s9_export_size,
        }
    }
}

#[derive(Clone)]
pub struct AppBackend {
    pub core: Arc<Mutex<CoreState>>,
    pub blobs: Arc<RwLock<MediaBlobCache>>,
}

/// Fast uncompressed top-down 32-bit BGRA BMP encoder (< 0.5 ms, zero compression overhead).
pub fn rgba_to_bmp(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let pixel_bytes = (w as usize) * (h as usize) * 4;
    let file_size = 54 + pixel_bytes;
    let mut out = Vec::with_capacity(file_size);
    // BITMAPFILEHEADER (14 bytes)
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER (40 bytes), negative height = top-down scanlines
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for px in rgba.chunks_exact(4) {
        out.push(px[2]); // B
        out.push(px[1]); // G
        out.push(px[0]); // R
        out.push(255); // A
    }
    out
}

pub fn pack_frame_rgba(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(8 + rgba.len());
    buf.extend_from_slice(&w.to_le_bytes());
    buf.extend_from_slice(&h.to_le_bytes());
    buf.extend_from_slice(rgba);
    buf
}

pub fn compute_histogram(rgba: &[u8]) -> HistogramData {
    const BINS: usize = 64;
    let mut r = [0u32; BINS];
    let mut g = [0u32; BINS];
    let mut b = [0u32; BINS];
    let mut luma = [0u32; BINS];
    let px_count = rgba.len() / 4;
    let step = (px_count / 65_536).max(1);
    let mut i = 0;
    while i < px_count {
        let off = i * 4;
        let rv = rgba[off] as usize;
        let gv = rgba[off + 1] as usize;
        let bv = rgba[off + 2] as usize;
        let l = (0.2126 * rv as f32 + 0.7152 * gv as f32 + 0.0722 * bv as f32) as usize;
        r[(rv * (BINS - 1)) / 255] += 1;
        g[(gv * (BINS - 1)) / 255] += 1;
        b[(bv * (BINS - 1)) / 255] += 1;
        luma[(l.min(255) * (BINS - 1)) / 255] += 1;
        i += step;
    }
    let max_val = (1..BINS - 1)
        .map(|k| r[k].max(g[k]).max(b[k]).max(luma[k]))
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    let smooth = |arr: &[u32; BINS]| -> Vec<f32> {
        let raw: Vec<f32> = arr.iter().map(|&v| (v as f32 / max_val).min(1.0)).collect();
        let mut out = raw.clone();
        for k in 1..BINS - 1 {
            out[k] = 0.20 * raw[k - 1] + 0.60 * raw[k] + 0.20 * raw[k + 1];
        }
        out
    };
    HistogramData {
        r: smooth(&r),
        g: smooth(&g),
        b: smooth(&b),
        luma: smooth(&luma),
    }
}

pub fn load_i18n_dictionary(data_dir: &Path, lang: ResolvedLanguage) -> HashMap<String, String> {
    let fname = format!("{}.json", lang.code());
    let path = data_dir.join("i18n").join(&fname);
    let fallback = data_dir.join("i18n").join("en.json");
    let mut map: HashMap<String, String> = std::fs::read_to_string(&fallback)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(specific) = serde_json::from_str::<HashMap<String, String>>(&raw) {
            map.extend(specific);
        }
    }
    map
}

pub fn locate_data_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let near = dir.join("data");
            if near.join("profiles").is_dir() {
                return near;
            }
            let mac_res = dir.join("..").join("Resources").join("data");
            if mac_res.join("profiles").is_dir() {
                return mac_res;
            }
        }
    }
    for candidate in [
        PathBuf::from("data"),
        PathBuf::from("../data"),
        PathBuf::from("../../data"),
    ] {
        if candidate.join("profiles").is_dir() {
            return candidate;
        }
    }
    PathBuf::from("data")
}

pub fn locate_f64_cli() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) {
        "spektrafilm-f64.exe"
    } else {
        "spektrafilm-f64"
    };
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(exe_name)))
        .filter(|p| p.is_file())
}

pub fn default_video_export_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(home).join("Videos").join("LaternaMagica");
        if std::fs::create_dir_all(&p).is_ok() {
            return p;
        }
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        let subdir = if cfg!(target_os = "macos") {
            "Movies"
        } else {
            "Videos"
        };
        let p = PathBuf::from(home).join(subdir).join("LaternaMagica");
        if std::fs::create_dir_all(&p).is_ok() {
            return p;
        }
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("exports")))
    {
        if std::fs::create_dir_all(&dir).is_ok() {
            return dir;
        }
    }
    std::env::temp_dir().join("LaternaMagica-exports")
}

pub fn parse_rotation_action(action: &str, current: Rotation90) -> Rotation90 {
    match action {
        "cw" => current.rotate_cw(),
        "ccw" => current.rotate_ccw(),
        "180" => Rotation90::Deg180,
        _ => Rotation90::Deg0,
    }
}

pub fn crop_for_preset(
    src_w: u32,
    src_h: u32,
    aspect: CropAspectPreset,
    orientation: CropOrientation,
    current: CropParams,
) -> CropParams {
    if aspect == CropAspectPreset::Free {
        let mut c = current.sanitized();
        c.aspect = aspect;
        c.orientation = orientation;
        c.active = true;
        c
    } else {
        CropParams::centered_for_aspect(src_w, src_h, aspect, orientation)
    }
}

pub fn infer_format(path: &Path, fallback: ExportFormat) -> ExportFormat {
    spektrafilm_studio::engine::infer_export_format(path, fallback)
}

#[allow(dead_code)]
pub fn backend_label(b: ExportBackend) -> &'static str {
    match b {
        ExportBackend::GpuF32 => "GPU",
        ExportBackend::CpuF64 => "CPU-f64",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_to_bmp_writes_top_down_bgra() {
        let rgba = [255u8, 10, 20, 128, 0, 200, 50, 255];
        let bmp = rgba_to_bmp(2, 1, &rgba);
        assert_eq!(bmp.len(), 54 + 8);
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(u32::from_le_bytes(bmp[18..22].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(bmp[22..26].try_into().unwrap()), -1);
        assert_eq!(&bmp[54..58], &[20, 10, 255, 255]);
        assert_eq!(&bmp[58..62], &[50, 200, 0, 255]);
    }

    #[test]
    fn pack_frame_rgba_prefixes_dimensions() {
        let payload = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let packed = pack_frame_rgba(2, 1, &payload);
        assert_eq!(packed.len(), 16);
        assert_eq!(u32::from_le_bytes(packed[0..4].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(packed[4..8].try_into().unwrap()), 1);
        assert_eq!(&packed[8..], &payload);
    }

    #[test]
    fn compute_histogram_separates_red_and_blue_peaks() {
        let mut red = Vec::new();
        let mut blue = Vec::new();
        for _ in 0..100 {
            red.extend_from_slice(&[230, 12, 12, 255]);
            blue.extend_from_slice(&[12, 12, 230, 255]);
        }
        let hr = compute_histogram(&red);
        let hb = compute_histogram(&blue);
        assert_eq!(hr.r.len(), 64);
        assert_eq!(hb.b.len(), 64);
        assert!(hr.r[50..63].iter().copied().fold(0.0f32, f32::max) > 0.5);
        assert!(hr.b[50..63].iter().copied().fold(0.0f32, f32::max) < 0.01);
        assert!(hb.b[50..63].iter().copied().fold(0.0f32, f32::max) > 0.5);
        assert!(hb.r[50..63].iter().copied().fold(0.0f32, f32::max) < 0.01);
        for v in hr.r.iter().chain(&hr.g).chain(&hr.b).chain(&hr.luma) {
            assert!((0.0..=1.0).contains(v));
        }
    }

    #[test]
    fn parse_rotation_action_cycles_and_resets() {
        assert_eq!(parse_rotation_action("cw", Rotation90::Deg0), Rotation90::Deg90);
        assert_eq!(parse_rotation_action("cw", Rotation90::Deg270), Rotation90::Deg0);
        assert_eq!(parse_rotation_action("ccw", Rotation90::Deg0), Rotation90::Deg270);
        assert_eq!(parse_rotation_action("180", Rotation90::Deg90), Rotation90::Deg180);
        assert_eq!(parse_rotation_action("reset", Rotation90::Deg270), Rotation90::Deg0);
    }

    #[test]
    fn ui_prefs_accepts_legacy_egui_json_and_clamps() {
        let legacy = r#"{
            "preset_name": "Studio Mint",
            "language": "de",
            "glass_opacity": 0.99,
            "ambient_bg_opacity": 0.9,
            "glass_ui": true,
            "tactile_shadows": false,
            "canvas_card_shadow": false,
            "legacy_only_field": 42,
            "sidebar_width": 320
        }"#;
        let prefs: UiPrefs = serde_json::from_str(legacy).expect("parse legacy prefs");
        assert_eq!(prefs.preset_name, "Studio Mint");
        assert_eq!(prefs.language, AppLanguage::De);
        assert!(prefs.glass_ui);
        assert!(!prefs.tactile_shadows);
        assert!(!prefs.canvas_card_shadow);
        // Clamping happens on load_or_default; test round-trip file load
        let tmp = std::env::temp_dir().join(format!("lm_ui_prefs_test_{}.json", std::process::id()));
        std::fs::write(&tmp, legacy).unwrap();
        let loaded = UiPrefs::load_or_default(&tmp);
        let _ = std::fs::remove_file(&tmp);
        assert!((loaded.glass_opacity - 0.96).abs() < 1e-6);
        assert!((loaded.ambient_bg_opacity - 0.25).abs() < 1e-6);
    }
}
