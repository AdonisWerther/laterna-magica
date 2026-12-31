#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::OsString;
use std::io::Read;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{
    Align2, Color32, ColorImage, ComboBox, CornerRadius, Frame, Margin, Pos2, RichText, Stroke,
    TextureHandle, TextureOptions, Vec2,
};
use spektrafilm_gui::canvas;
use spektrafilm_gui::catalog_view::{self, CatalogAction};
use spektrafilm_gui::components::{
    ASCII_LOGO_COMPACT, accent_button, icon_button, pill_button, top_workspace_tab,
};
use spektrafilm_gui::export_dialog::{self, DialogAction};
use spektrafilm_gui::filmstrip::{self, FILMSTRIP_HEIGHT, FilmstripAction};
use spektrafilm_gui::glass::{self, GlassBackdrop};
use spektrafilm_gui::histogram::PreviewHistogram;
use spektrafilm_gui::panels::{self, PanelAction};
use spektrafilm_gui::state::{
    AppUpdatePhase, CompareMode, DroppedFileKind, MediaMode, StudioAppState, WorkspaceView,
    classify_dropped_file,
};
use spektrafilm_gui::theme::{self, StudioThemeConfig};
use spektrafilm_gui::video_transport::{self, VideoTransportAction};
use spektrafilm_lut::sanitize_lumix_filename;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    AppReleaseInfo, CURRENT_APP_VERSION, DepthMapBuf, DepthSource, DoubleExposureContext,
    ExportBackend, ExportFormat, LATERNA_GITHUB_REPO, LoadedImage, ReferenceMatchOptions,
    ReferenceMatchReport, RemoteReleaseInfo, ResolvedLanguage, Rotation90, StagedAppUpdate,
    StudioEngine, StudioRecipe, UserStore, WorkingColorSpace, analyze_reference_image,
    check_github_latest_release, check_latest_app_release, current_install_dir,
    download_and_install_release, download_and_stage_windows_update,
    encode_linear_rec2020_to_u8_rgba, import_profile_json, import_spektrafilm_archive,
    import_spektrafilm_directory, is_allowed_github_url, is_portable_windows_install,
    is_raw_extension, launch_windows_update_and_exit, load_image, load_staged_update,
    match_reference_look, render_image_tiled_with_context, reset_overlay, rollback_overlay,
    save_image, tr, tr_fmt,
};
use spektrafilm_video::{
    ClipRange, PreparedVideoFrame, PreparedVideoSession, VideoInfo, VideoProgress,
    VideoRenderConfig, VideoRenderSummary, probe_video_file, render_video_file,
};

const PREVIEW_MAX_DIM: u32 = 1600;

enum WorkerMsg {
    ImageLoaded {
        path: PathBuf,
        loaded: Box<LoadedImage>,
        preview_input: Arc<ImageBuf>,
        original_display: ColorImage,
    },
    PreviewDone {
        generation: u64,
        image: ColorImage,
        histogram: PreviewHistogram,
        elapsed_ms: u64,
        backend: String,
    },
    ExportProgress(f32),
    JobFinished {
        message: String,
        mark_saved: bool,
    },
    GithubReleaseFound(RemoteReleaseInfo),
    SpektrafilmUpdated(String),
    AppUpdateCheckDone {
        manual: bool,
        result: Result<Option<AppReleaseInfo>, String>,
    },
    AppUpdateDownloadProgress(f32),
    AppUpdateStaged(Box<StagedAppUpdate>),
    AppUpdateFailed {
        cancelled: bool,
        error: String,
    },
    ReferenceMatchDone {
        path: PathBuf,
        report: Box<ReferenceMatchReport>,
        thumb: ColorImage,
    },
    SecondExposureLoaded {
        path: PathBuf,
        loaded: Box<LoadedImage>,
        preview_buf: Arc<ImageBuf>,
        thumb: ColorImage,
    },
    Error(String),
    VideoLoaded {
        path: PathBuf,
        info: Box<VideoInfo>,
    },
    VideoLoadFailed {
        path: PathBuf,
        error: String,
    },
    VideoPreviewDone {
        generation: u64,
        frame: u64,
        image: ColorImage,
        elapsed_ms: u64,
        backend: String,
    },
    VideoPreviewFailed {
        generation: u64,
        error: String,
    },
    VideoExportProgress(f32),
    VideoExportDone {
        output: PathBuf,
        summary: Box<VideoRenderSummary>,
    },
    VideoExportFailed {
        error: String,
        cancelled: bool,
    },
    PlaybackFrame {
        generation: u64,
        frame: u64,
        image: ColorImage,
        elapsed_ms: u64,
        backend: String,
    },
    PlaybackFinished {
        generation: u64,
        cancelled: bool,
    },
    PlaybackFailed {
        generation: u64,
        error: String,
    },
    FilmThumbReady {
        generation: u64,
        profile_id: String,
        image: ColorImage,
    },
    StripThumbReady {
        session_id: u64,
        image: ColorImage,
    },
}

struct FilmThumbRequest {
    generation: u64,
    base_thumb: Arc<ImageBuf>,
    films: Vec<spektrafilm_studio::ProfileSummary>,
    store: UserStore,
    cancel: Arc<AtomicBool>,
    ctx: egui::Context,
}

type StripThumbJob = (u64, PathBuf, MediaMode, WorkingColorSpace, egui::Context);

struct PlaybackRequest {
    generation: u64,
    cache_epoch: u64,
    path: PathBuf,
    recipe: StudioRecipe,
    config: VideoRenderConfig,
    start_frame: u64,
    end_frame_exclusive: Option<u64>,
    loop_range_start: u64,
    loop_playback: bool,
    fps: f64,
    engine: Arc<StudioEngine>,
    store: UserStore,
    cancel: Arc<AtomicBool>,
    tx: Sender<WorkerMsg>,
    ctx: egui::Context,
}

struct PlaybackUi {
    playing: bool,
    generation: u64,
    cancel: Arc<AtomicBool>,
    loop_enabled: bool,
    last_frame_ms: Option<u64>,
}

struct VideoPreviewRequest {
    generation: u64,
    cache_epoch: u64,
    path: PathBuf,
    frame: u64,
    recipe: StudioRecipe,
    config: VideoRenderConfig,
    engine: Arc<StudioEngine>,
    store: UserStore,
    cancel: Arc<AtomicBool>,
    ctx: egui::Context,
}

struct PreviewRequest {
    generation: u64,
    cache_epoch: u64,
    input: Arc<ImageBuf>,
    recipe: StudioRecipe,
    store: UserStore,
    depth_map: Option<Arc<DepthMapBuf>>,
    second_exposure: Option<Arc<ImageBuf>>,
    cancel: Arc<AtomicBool>,
    lang: ResolvedLanguage,
    ctx: egui::Context,
}

struct SpektrafilmStudioApp {
    engine: Arc<StudioEngine>,
    state: StudioAppState,
    loaded_image: Option<Arc<LoadedImage>>,
    preview_input: Option<Arc<ImageBuf>>,
    depth_map: Option<(PathBuf, Arc<DepthMapBuf>)>,
    second_exposure_loaded: Option<Arc<LoadedImage>>,
    second_exposure_preview: Option<Arc<ImageBuf>>,
    original_tex: Option<TextureHandle>,
    original_tex_rotation: Rotation90,
    processed_tex: Option<TextureHandle>,
    histogram: Option<PreviewHistogram>,
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
    preview_slot: Arc<(Mutex<Option<PreviewRequest>>, Condvar)>,
    active_preview_cancel: Arc<AtomicBool>,
    render_gen: u64,
    preview_cache_epoch: u64,
    last_dirty_at: Option<Instant>,
    busy_export: bool,
    cancel_export: Arc<AtomicBool>,
    cancel_app_update: Arc<AtomicBool>,
    video_tex: Option<TextureHandle>,
    video_histogram: Option<PreviewHistogram>,
    video_preview_slot: Arc<(Mutex<Option<VideoPreviewRequest>>, Condvar)>,
    video_preview_gen: u64,
    video_preview_cancel: Arc<AtomicBool>,
    video_last_dirty_at: Option<Instant>,
    busy_video_export: bool,
    cancel_video_export: Arc<AtomicBool>,
    playback_slot: Arc<(Mutex<Option<PlaybackRequest>>, Condvar)>,
    playback: PlaybackUi,
    video_transport_height: f32,
    backdrop: GlassBackdrop,
    film_thumb_slot: Arc<(Mutex<Option<FilmThumbRequest>>, Condvar)>,
    film_thumb_cancel: Arc<AtomicBool>,
    film_thumb_gen: u64,
    strip_thumb_tx: Sender<StripThumbJob>,
    photo_lru: Vec<(u64, Arc<LoadedImage>, Arc<ImageBuf>, ColorImage)>,
}

impl SpektrafilmStudioApp {
    fn new(cc: &eframe::CreationContext<'_>, initial_file: Option<PathBuf>) -> Self {
        theme::install_studio_fonts(&cc.egui_ctx);

        let data_dir = locate_data_dir();
        let store = UserStore::default_portable_near_exe();
        let engine = Arc::new(StudioEngine::new(&data_dir).unwrap_or_else(|e| {
            panic!(
                "Laterna Magica data/ directory not found ({}): {e:#}",
                data_dir.display()
            )
        }));

        let overlay = store.spektrafilm_overlay_dir();
        let film_summaries = engine
            .list_film_profile_summaries(Some(&overlay))
            .unwrap_or_default();
        let print_summaries = engine
            .list_print_profile_summaries(Some(&overlay))
            .unwrap_or_default();

        let mut state = StudioAppState::new(store, Vec::new(), Vec::new());
        state.set_catalogs(film_summaries, print_summaries);
        theme::apply_studio_theme(&cc.egui_ctx, &state.theme);

        let (tx, rx) = mpsc::channel();
        let preview_slot: Arc<(Mutex<Option<PreviewRequest>>, Condvar)> =
            Arc::new((Mutex::new(None), Condvar::new()));

        // Dedicated serialized preview worker thread: immediately cancels stale bokeh/film jobs
        // when the user switches presets so old renders never pile up or starve fast updates.
        {
            let worker_slot = preview_slot.clone();
            let worker_engine = engine.clone();
            let worker_tx = tx.clone();
            std::thread::Builder::new()
                .name("spektrafilm-preview-worker".to_string())
                .spawn(move || {
                    let (lock, cvar) = &*worker_slot;
                    let mut prepared = worker_engine.prepare_render_with_stage_cache();
                    let mut last_cache_epoch = 0u64;
                    loop {
                        let req = {
                            let mut guard = match lock.lock() {
                                Ok(g) => g,
                                Err(p) => p.into_inner(),
                            };
                            while guard.is_none() {
                                guard = match cvar.wait(guard) {
                                    Ok(g) => g,
                                    Err(p) => p.into_inner(),
                                };
                            }
                            guard.take().unwrap()
                        };

                        if req.cancel.load(Ordering::Relaxed) {
                            continue;
                        }
                        if req.cache_epoch != last_cache_epoch {
                            prepared.clear_cache();
                            last_cache_epoch = req.cache_epoch;
                        }

                        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
                            let de_ctx = req.second_exposure.as_deref().map(DoubleExposureContext::new);
                            prepared.render_image_with_context(
                                &req.input,
                                &req.recipe,
                                &req.store,
                                None,
                                Some(ExportBackend::GpuF32),
                                req.depth_map.as_deref(),
                                de_ctx.as_ref(),
                                None,
                                Some(&req.cancel),
                            )
                        }));

                        match outcome {
                            Ok(Ok(Some(res))) => {
                                if !req.cancel.load(Ordering::Relaxed) {
                                    let display = imagebuf_to_egui_color_image(&res.linear_rec2020);
                                    let histogram = PreviewHistogram::from_color_image(&display);
                                    let _ = worker_tx.send(WorkerMsg::PreviewDone {
                                        generation: req.generation,
                                        image: display,
                                        histogram,
                                        elapsed_ms: res.elapsed_ms,
                                        backend: res.backend_used,
                                    });
                                    req.ctx.request_repaint();
                                }
                            }
                            Ok(Ok(None)) => {
                                // Cancelled by a newer request; loop immediately to pick it up.
                            }
                            Ok(Err(e)) => {
                                let es = format!("{e:#}");
                                let _ = worker_tx.send(WorkerMsg::Error(tr_fmt(
                                    req.lang,
                                    "status.err_preview",
                                    &[("error", &es)],
                                )));
                                req.ctx.request_repaint();
                            }
                            Err(_) => {
                                let _ = worker_tx.send(WorkerMsg::Error(
                                    tr(req.lang, "status.err_preview_panic").to_string(),
                                ));
                                req.ctx.request_repaint();
                            }
                        }
                    }
                })
                .expect("failed to spawn preview worker thread");
        }

        // Dedicated serialized video preview worker: keeps the prepared video
        // session (FFmpeg tools, probe, clip AE lock, calibrated look cache)
        // across scrubs and only rebuilds it when clip/look/trim/dimensions
        // change.
        let video_preview_slot: Arc<(Mutex<Option<VideoPreviewRequest>>, Condvar)> =
            Arc::new((Mutex::new(None), Condvar::new()));
        {
            let worker_slot = video_preview_slot.clone();
            let worker_tx = tx.clone();
            std::thread::Builder::new()
                .name("spektrafilm-video-preview-worker".to_string())
                .spawn(move || {
                    let (lock, cvar) = &*worker_slot;
                    let mut cached_clip_key: Option<String> = None;
                    let mut cached_look_key: Option<String> = None;
                    let mut last_cache_epoch: u64 = 0;
                    let mut cached_session: Option<PreparedVideoSession> = None;
                    loop {
                        let req = {
                            let mut guard = match lock.lock() {
                                Ok(g) => g,
                                Err(p) => p.into_inner(),
                            };
                            while guard.is_none() {
                                guard = match cvar.wait(guard) {
                                    Ok(g) => g,
                                    Err(p) => p.into_inner(),
                                };
                            }
                            guard.take().unwrap()
                        };
                        if req.cancel.load(Ordering::Relaxed) {
                            continue;
                        }
                        let outcome = std::panic::catch_unwind(AssertUnwindSafe(
                            || -> anyhow::Result<Option<(ColorImage, u64, String)>> {
                                let clip_key = serde_json::to_string(&(
                                    &req.path,
                                    &req.config.ffmpeg_dir,
                                    req.config.range.start_frame,
                                    req.config.range.frame_count,
                                ))
                                .unwrap_or_default();
                                let look_key = serde_json::to_string(&(
                                    &req.recipe,
                                    &req.config.temporal,
                                    req.config.max_dim,
                                    req.config.fast_decode_scale,
                                    format!("{:?}", req.config.backend),
                                    req.config
                                        .second_exposure
                                        .as_ref()
                                        .map(|b| (b.width, b.height, Arc::as_ptr(b) as usize)),
                                ))
                                .unwrap_or_default();
                                let epoch_changed = req.cache_epoch != last_cache_epoch;
                                if cached_clip_key.as_deref() != Some(clip_key.as_str())
                                    || cached_session.is_none()
                                {
                                    cached_session = None;
                                    cached_clip_key = None;
                                    cached_look_key = None;
                                    let mut session = PreparedVideoSession::prepare(
                                        &req.path,
                                        &req.recipe,
                                        &req.config,
                                        &req.engine,
                                        &req.store,
                                    )?;
                                    session.set_post_film_cache(true);
                                    cached_session = Some(session);
                                    cached_clip_key = Some(clip_key);
                                    cached_look_key = Some(look_key);
                                    last_cache_epoch = req.cache_epoch;
                                } else if epoch_changed
                                    || cached_look_key.as_deref() != Some(look_key.as_str())
                                {
                                    let session = cached_session
                                        .as_mut()
                                        .expect("prepared video preview session");
                                    if epoch_changed {
                                        session.clear_render_cache();
                                        last_cache_epoch = req.cache_epoch;
                                    }
                                    session.update_look(
                                        &req.recipe,
                                        &req.config,
                                        &req.engine,
                                        &req.store,
                                    )?;
                                    cached_look_key = Some(look_key);
                                }
                                let started = Instant::now();
                                let rendered = cached_session
                                    .as_mut()
                                    .expect("prepared video preview session")
                                    .render_source_frame(req.frame, Some(&req.cancel))?;
                                Ok(rendered.map(|frame| {
                                    (
                                        imagebuf_to_egui_color_image(&frame.image),
                                        started.elapsed().as_millis() as u64,
                                        frame.backend_used,
                                    )
                                }))
                            },
                        ));
                        match outcome {
                            Ok(Ok(Some((image, elapsed_ms, backend)))) => {
                                if !req.cancel.load(Ordering::Relaxed) {
                                    let _ = worker_tx.send(WorkerMsg::VideoPreviewDone {
                                        generation: req.generation,
                                        frame: req.frame,
                                        image,
                                        elapsed_ms,
                                        backend,
                                    });
                                    req.ctx.request_repaint();
                                }
                            }
                            Ok(Ok(None)) => {}
                            Ok(Err(e)) => {
                                if !req.cancel.load(Ordering::Relaxed) {
                                    let _ = worker_tx.send(WorkerMsg::VideoPreviewFailed {
                                        generation: req.generation,
                                        error: format!("{e:#}"),
                                    });
                                    req.ctx.request_repaint();
                                }
                            }
                            Err(_) => {
                                let _ = worker_tx.send(WorkerMsg::VideoPreviewFailed {
                                    generation: req.generation,
                                    error: "video preview worker panicked".to_string(),
                                });
                                req.ctx.request_repaint();
                            }
                        }
                    }
                })
                .expect("failed to spawn video preview worker thread");
        }

        // Dedicated sequential proxy playback worker. Keeps its own prepared session
        // while clip/look/trim stay unchanged and renders frames through the same
        // shutter / temporal / analog pipeline as export.
        let playback_slot: Arc<(Mutex<Option<PlaybackRequest>>, Condvar)> =
            Arc::new((Mutex::new(None), Condvar::new()));
        {
            let worker_slot = playback_slot.clone();
            std::thread::Builder::new()
                .name("laterna-video-playback".to_string())
                .spawn(move || {
                    let (lock, cvar) = &*worker_slot;
                    let mut cached_clip_key: Option<String> = None;
                    let mut cached_look_key: Option<String> = None;
                    let mut last_cache_epoch: u64 = 0;
                    let mut cached_session: Option<PreparedVideoSession> = None;
                    loop {
                        let req = {
                            let mut guard = match lock.lock() {
                                Ok(g) => g,
                                Err(p) => p.into_inner(),
                            };
                            while guard.is_none() {
                                guard = match cvar.wait(guard) {
                                    Ok(g) => g,
                                    Err(p) => p.into_inner(),
                                };
                            }
                            guard.take().expect("playback request")
                        };
                        if req.cancel.load(Ordering::Relaxed) {
                            continue;
                        }
                        let generation = req.generation;
                        let outcome = std::panic::catch_unwind(AssertUnwindSafe(
                            || -> anyhow::Result<u64> {
                                let clip_key = serde_json::to_string(&(
                                    &req.path,
                                    &req.config.ffmpeg_dir,
                                    req.config.range.start_frame,
                                    req.config.range.frame_count,
                                ))
                                .unwrap_or_default();
                                let look_key = serde_json::to_string(&(
                                    &req.recipe,
                                    &req.config.temporal,
                                    req.config.max_dim,
                                    req.config.fast_decode_scale,
                                    format!("{:?}", req.config.backend),
                                    req.config
                                        .second_exposure
                                        .as_ref()
                                        .map(|b| (b.width, b.height, Arc::as_ptr(b) as usize)),
                                ))
                                .unwrap_or_default();
                                let epoch_changed = req.cache_epoch != last_cache_epoch;
                                if cached_clip_key.as_deref() != Some(clip_key.as_str())
                                    || cached_session.is_none()
                                {
                                    cached_session = None;
                                    cached_clip_key = None;
                                    cached_look_key = None;
                                    let session = PreparedVideoSession::prepare(
                                        &req.path,
                                        &req.recipe,
                                        &req.config,
                                        &req.engine,
                                        &req.store,
                                    )?;
                                    cached_session = Some(session);
                                    cached_clip_key = Some(clip_key);
                                    cached_look_key = Some(look_key);
                                    last_cache_epoch = req.cache_epoch;
                                } else if epoch_changed
                                    || cached_look_key.as_deref() != Some(look_key.as_str())
                                {
                                    let session =
                                        cached_session.as_mut().expect("playback session");
                                    if epoch_changed {
                                        session.clear_render_cache();
                                        last_cache_epoch = req.cache_epoch;
                                    }
                                    session.update_look(
                                        &req.recipe,
                                        &req.config,
                                        &req.engine,
                                        &req.store,
                                    )?;
                                    cached_look_key = Some(look_key);
                                }
                                let session = cached_session.as_mut().expect("playback session");
                                let fps = req.fps.max(1.0);
                                let mut segment_start = req.start_frame;
                                let mut total_emitted = 0u64;
                                let mut last_emit = Instant::now();
                                loop {
                                    if req.cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let segment_begin = Instant::now();
                                    let seg_start_index = segment_start;
                                    let mut first_in_segment = true;
                                    let result = session.render_sequence(
                                        segment_start,
                                        req.end_frame_exclusive,
                                        Some(&req.cancel),
                                        |frame: PreparedVideoFrame| {
                                            if req.cancel.load(Ordering::Relaxed) {
                                                return false;
                                            }
                                            let now = Instant::now();
                                            let elapsed_ms = if first_in_segment {
                                                now.duration_since(segment_begin).as_millis() as u64
                                            } else {
                                                now.duration_since(last_emit).as_millis() as u64
                                            };
                                            first_in_segment = false;
                                            last_emit = now;
                                            let image =
                                                imagebuf_to_egui_color_image(&frame.image);
                                            let _ = req.tx.send(WorkerMsg::PlaybackFrame {
                                                generation,
                                                frame: frame.source_frame,
                                                image,
                                                elapsed_ms,
                                                backend: frame.backend_used,
                                            });
                                            req.ctx.request_repaint();
                                            // Pace at source fps when rendering is faster;
                                            // when rendering is slower, play in slow motion
                                            // instead of queueing frames unboundedly.
                                            let rel = frame
                                                .source_frame
                                                .saturating_sub(seg_start_index)
                                                as f64;
                                            let target = Duration::from_secs_f64(rel / fps);
                                            let elapsed = segment_begin.elapsed();
                                            if target > elapsed {
                                                std::thread::sleep(
                                                    (target - elapsed)
                                                        .min(Duration::from_millis(250)),
                                                );
                                            }
                                            !req.cancel.load(Ordering::Relaxed)
                                        },
                                    );
                                    let emitted = match result {
                                        Ok(n) => n,
                                        Err(_) if req.cancel.load(Ordering::Relaxed) => break,
                                        Err(e) => return Err(e),
                                    };
                                    total_emitted += emitted;
                                    if emitted == 0 || !req.loop_playback {
                                        break;
                                    }
                                    if req.cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    segment_start = req.loop_range_start;
                                }
                                Ok(total_emitted)
                            },
                        ));
                        match outcome {
                            Ok(Ok(_emitted)) => {
                                let cancelled = req.cancel.load(Ordering::Relaxed);
                                let _ = req.tx.send(WorkerMsg::PlaybackFinished {
                                    generation,
                                    cancelled,
                                });
                                req.ctx.request_repaint();
                            }
                            Ok(Err(e)) => {
                                if req.cancel.load(Ordering::Relaxed) {
                                    let _ = req.tx.send(WorkerMsg::PlaybackFinished {
                                        generation,
                                        cancelled: true,
                                    });
                                } else {
                                    let _ = req.tx.send(WorkerMsg::PlaybackFailed {
                                        generation,
                                        error: format!("{e:#}"),
                                    });
                                }
                                req.ctx.request_repaint();
                            }
                            Err(_) => {
                                let _ = req.tx.send(WorkerMsg::PlaybackFailed {
                                    generation,
                                    error: "playback worker panicked".to_string(),
                                });
                                req.ctx.request_repaint();
                            }
                        }
                    }
                })
                .expect("failed to spawn playback worker thread");
        }

        // Dedicated CPU-only film-preview thumbnail worker (zero GPU contention).
        let film_thumb_slot: Arc<(Mutex<Option<FilmThumbRequest>>, Condvar)> =
            Arc::new((Mutex::new(None), Condvar::new()));
        {
            let worker_slot = film_thumb_slot.clone();
            let worker_tx = tx.clone();
            let thumb_data_dir = data_dir.clone();
            std::thread::Builder::new()
                .name("spektrafilm-film-thumb-worker".to_string())
                .spawn(move || {
                    let cpu_engine = match StudioEngine::new_cpu_only(&thumb_data_dir) {
                        Ok(e) => e,
                        Err(_) => return,
                    };
                    let mut prepared = cpu_engine.prepare_render();
                    let (lock, cvar) = &*worker_slot;
                    loop {
                        let req = {
                            let mut guard = match lock.lock() {
                                Ok(g) => g,
                                Err(p) => p.into_inner(),
                            };
                            while guard.is_none() {
                                guard = match cvar.wait(guard) {
                                    Ok(g) => g,
                                    Err(p) => p.into_inner(),
                                };
                            }
                            guard.take().unwrap()
                        };
                        if req.cancel.load(Ordering::Relaxed) {
                            continue;
                        }
                        for film in &req.films {
                            if req.cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            if let Ok(rendered) =
                                prepared.render_film_thumbnail(&req.base_thumb, film, &req.store)
                            {
                                if req.cancel.load(Ordering::Relaxed) {
                                    break;
                                }
                                let img = imagebuf_to_egui_color_image(&rendered);
                                let _ = worker_tx.send(WorkerMsg::FilmThumbReady {
                                    generation: req.generation,
                                    profile_id: film.id.clone(),
                                    image: img,
                                });
                                req.ctx.request_repaint();
                            }
                        }
                    }
                })
                .expect("failed to spawn film thumbnail worker");
        }

        // Dedicated background strip thumbnail generator for photos & videos.
        let (strip_thumb_tx, strip_thumb_rx) = mpsc::channel::<StripThumbJob>();
        {
            let worker_tx = tx.clone();
            std::thread::Builder::new()
                .name("spektrafilm-strip-thumb-worker".to_string())
                .spawn(move || {
                    while let Ok((session_id, path, kind, cs, ctx)) = strip_thumb_rx.recv() {
                        let img_opt = match kind {
                            MediaMode::Photo => load_image(&path, cs).ok().map(|loaded| {
                                let small = spektrafilm_studio::engine::resize_max_dim(
                                    &loaded.linear_rec2020,
                                    160,
                                );
                                imagebuf_to_egui_color_image(&small)
                            }),
                            MediaMode::Video => {
                                probe_video_file(&path, None).ok().and_then(|_info| {
                                    let tmp = std::env::temp_dir().join(format!(
                                        "lm_strip_{}_{}.png",
                                        std::process::id(),
                                        session_id
                                    ));
                                    let tools = spektrafilm_video::FfmpegTools::discover(None).ok()?;
                                    let mut cmd = std::process::Command::new(&tools.ffmpeg);
                                    cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
                                        .arg(&path)
                                        .args(["-frames:v", "1", "-vf", "scale='min(160,iw)':-2"])
                                        .arg(&tmp);
                                    #[cfg(windows)]
                                    {
                                        use std::os::windows::process::CommandExt;
                                        cmd.creation_flags(0x0800_0000);
                                    }
                                    let ok = cmd.status().is_ok_and(|s| s.success());
                                    let res = if ok {
                                        image::open(&tmp).ok().map(|dyn_img| {
                                            let rgba = dyn_img.to_rgba8();
                                            let (w, h) = rgba.dimensions();
                                            ColorImage::from_rgba_unmultiplied(
                                                [w as usize, h as usize],
                                                rgba.as_raw(),
                                            )
                                        })
                                    } else {
                                        None
                                    };
                                    let _ = std::fs::remove_file(&tmp);
                                    res
                                })
                            }
                        };
                        if let Some(image) = img_opt {
                            let _ = worker_tx.send(WorkerMsg::StripThumbReady {
                                session_id,
                                image,
                            });
                            ctx.request_repaint();
                        }
                    }
                })
                .expect("failed to spawn strip thumbnail worker");
        }

        let mut app = Self {
            engine,
            state,
            loaded_image: None,
            preview_input: None,
            depth_map: None,
            second_exposure_loaded: None,
            second_exposure_preview: None,
            original_tex: None,
            original_tex_rotation: Rotation90::Deg0,
            processed_tex: None,
            histogram: None,
            tx,
            rx,
            preview_slot,
            active_preview_cancel: Arc::new(AtomicBool::new(false)),
            render_gen: 0,
            preview_cache_epoch: 0,
            last_dirty_at: None,
            busy_export: false,
            cancel_export: Arc::new(AtomicBool::new(false)),
            cancel_app_update: Arc::new(AtomicBool::new(false)),
            video_tex: None,
            video_histogram: None,
            video_preview_slot,
            video_preview_gen: 0,
            video_preview_cancel: Arc::new(AtomicBool::new(false)),
            video_last_dirty_at: None,
            busy_video_export: false,
            cancel_video_export: Arc::new(AtomicBool::new(false)),
            playback_slot,
            playback: PlaybackUi {
                playing: false,
                generation: 0,
                cancel: Arc::new(AtomicBool::new(false)),
                loop_enabled: false,
                last_frame_ms: None,
            },
            video_transport_height: 84.0,
            backdrop: GlassBackdrop::default(),
            film_thumb_slot,
            film_thumb_cancel: Arc::new(AtomicBool::new(false)),
            film_thumb_gen: 0,
            strip_thumb_tx,
            photo_lru: Vec::new(),
        };

        app.state.app_update_portable_install =
            current_install_dir().is_some_and(|d| is_portable_windows_install(&d));
        if let Some(staged) = load_staged_update(app.state.store.root(), CURRENT_APP_VERSION) {
            let v = staged.version.clone();
            app.state.status_message =
                tr_fmt(app.state.lang(), "status.app_update_ready", &[("ver", &v)]);
            app.state.app_update_staged = Some(staged);
            app.state.app_update_phase = AppUpdatePhase::ReadyToInstall;
        } else if app.state.theme.auto_check_app_updates {
            app.spawn_app_update_check(cc.egui_ctx.clone(), false);
        }

        if let Some(path) = initial_file {
            app.handle_file_path(&path, &cc.egui_ctx);
        }
        app
    }

    fn reload_profile_catalogs(&mut self) {
        let overlay = self.state.store.spektrafilm_overlay_dir();
        let films = self
            .engine
            .list_film_profile_summaries(Some(&overlay))
            .unwrap_or_default();
        let prints = self
            .engine
            .list_print_profile_summaries(Some(&overlay))
            .unwrap_or_default();
        self.state.set_catalogs(films, prints);
        self.preview_cache_epoch = self.preview_cache_epoch.wrapping_add(1);
    }

    fn handle_file_path(&mut self, path: &Path, ctx: &egui::Context) {
        self.state.error_message = None;
        match classify_dropped_file(path) {
            DroppedFileKind::Image => self.spawn_load_image(path.to_path_buf(), ctx.clone()),
            DroppedFileKind::Video => self.open_video(path.to_path_buf(), ctx),
            DroppedFileKind::Lut => {
                if let Err(e) = self.state.import_lut_file(path) {
                    let es = format!("{e:#}");
                    self.state.error_message = Some(self.state.tr_fmt("status.err_lut_import", &[("error", &es)]));
                } else {
                    self.preview_cache_epoch = self.preview_cache_epoch.wrapping_add(1);
                }
            }
            DroppedFileKind::Recipe => {
                // Support both StudioRecipe `.json` and raw Spektrafilm film/paper profile `.json`!
                if let Ok(raw) = std::fs::read_to_string(path) {
                    if let Ok(mut rec) = StudioRecipe::from_json_str(&raw) {
                        rec.randomize_defect_seeds();
                        self.state.recipe = rec;
                        self.state.mark_dirty();
                        let ps = path.display().to_string();
                        self.state.status_message = self.state.tr_fmt("status.recipe_loaded", &[("path", &ps)]);
                        return;
                    }
                }
                let overlay = self.state.store.spektrafilm_overlay_dir();
                match import_profile_json(path, &overlay) {
                    Ok(summary) => {
                        self.reload_profile_catalogs();
                        self.state.status_message = self.state.tr_fmt(
                            "status.profile_imported",
                            &[("name", &summary.display_name)],
                        );
                    }
                    Err(e) => {
                        self.state.error_message = Some(format!("{e:#}"));
                    }
                }
            }
            DroppedFileKind::PresetBundle => match self.state.store.import_preset_bundle(path) {
                Ok(mut rec) => {
                    rec.randomize_defect_seeds();
                    self.state.recipe = rec;
                    self.state.refresh_user_library();
                    self.state.mark_dirty();
                    self.state.status_message = self.state.tr("status.bundle_imported").to_string();
                }
                Err(e) => {
                    self.state.error_message = Some(format!("{e:#}"));
                }
            },
            DroppedFileKind::SpektrafilmArchive => {
                let overlay = self.state.store.spektrafilm_overlay_dir();
                match import_spektrafilm_archive(path, &overlay, None) {
                    Ok(rep) => {
                        self.reload_profile_catalogs();
                        let p_cnt = rep.profiles_imported.to_string();
                        let a_cnt = rep.assets_imported.to_string();
                        self.state.status_message = self.state.tr_fmt(
                            "status.archive_imported",
                            &[("profiles", &p_cnt), ("assets", &a_cnt), ("source", &rep.source_label)],
                        );
                        self.state.mark_dirty();
                    }
                    Err(e) => {
                        self.state.error_message = Some(format!("{e:#}"));
                    }
                }
            }
            DroppedFileKind::Unsupported => {
                let ps = path.display().to_string();
                self.state.error_message =
                    Some(self.state.tr_fmt("status.err_unsupported", &[("path", &ps)]));
            }
        }
    }

    fn push_photo_lru(
        &mut self,
        session_id: u64,
        loaded: Arc<LoadedImage>,
        preview_input: Arc<ImageBuf>,
        display: ColorImage,
    ) {
        self.photo_lru.retain(|(id, _, _, _)| *id != session_id);
        self.photo_lru
            .push((session_id, loaded, preview_input, display));
        while self.photo_lru.len() > 3 {
            self.photo_lru.remove(0);
        }
    }

    fn enqueue_strip_thumb(&self, session_id: u64, path: PathBuf, kind: MediaMode, ctx: &egui::Context) {
        let cs = self
            .state
            .recipe
            .input_color_space_override
            .unwrap_or(self.state.recipe.export.output_color_space);
        let _ = self
            .strip_thumb_tx
            .send((session_id, path, kind, cs, ctx.clone()));
    }

    fn update_ambient_backdrop(&mut self, ctx: &egui::Context, source_display: &ColorImage) {
        let blurred = glass::build_blurred_color_image(source_display, 160, 10, 3);
        if let Some(tex) = &mut self.backdrop.ambient_tex {
            tex.set(blurred, TextureOptions::LINEAR);
        } else {
            self.backdrop.ambient_tex =
                Some(ctx.load_texture("ambient_backdrop", blurred, TextureOptions::LINEAR));
        }
    }

    fn update_canvas_blur_backdrop(&mut self, ctx: &egui::Context, processed_display: &ColorImage) {
        let blurred = glass::build_blurred_color_image(processed_display, 140, 8, 3);
        if let Some(tex) = &mut self.backdrop.canvas_blur_tex {
            tex.set(blurred, TextureOptions::LINEAR);
        } else {
            self.backdrop.canvas_blur_tex =
                Some(ctx.load_texture("canvas_blur_backdrop", blurred, TextureOptions::LINEAR));
        }
    }

    fn schedule_film_thumbs(&mut self, ctx: &egui::Context, base_input: &ImageBuf) {
        let base_small = Arc::new(spektrafilm_studio::engine::resize_max_dim(base_input, 128));
        let base_display = imagebuf_to_egui_color_image(&base_small);
        if let Some(tex) = &mut self.state.film_thumb_base_tex {
            tex.set(base_display, TextureOptions::LINEAR);
        } else {
            self.state.film_thumb_base_tex =
                Some(ctx.load_texture("film_thumb_orig", base_display, TextureOptions::LINEAR));
        }
        self.state.film_thumb_textures.clear();

        self.film_thumb_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.film_thumb_cancel = cancel.clone();
        self.film_thumb_gen = self.film_thumb_gen.wrapping_add(1);

        // Prioritize currently visible category stocks first for instant perceived speed.
        let cat = self.state.film_category_filter.clone();
        let mut films = self.state.film_catalog.clone();
        films.sort_by_key(|f| {
            let visible = cat == "all" || f.category_key() == cat;
            (if visible { 0u8 } else { 1u8 }, f.display_name.to_lowercase())
        });

        let (lock, cvar) = &*self.film_thumb_slot;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        *guard = Some(FilmThumbRequest {
            generation: self.film_thumb_gen,
            base_thumb: base_small,
            films,
            store: self.state.store.clone(),
            cancel,
            ctx: ctx.clone(),
        });
        cvar.notify_one();
    }

    fn activate_session_with_reload(&mut self, session_id: u64, ctx: &egui::Context) {
        let Some((path, kind)) = self
            .state
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .map(|s| (s.path.clone(), s.media_kind))
        else {
            return;
        };
        if !self.state.activate_session(session_id) {
            return;
        }
        self.stop_playback(false);
        match kind {
            MediaMode::Photo => {
                if let Some((_, loaded, preview_in, disp)) = self
                    .photo_lru
                    .iter()
                    .find(|(id, _, _, _)| *id == session_id)
                    .cloned()
                {
                    let rot_disp = if self.state.recipe.rotation.is_identity() {
                        disp.clone()
                    } else {
                        let r = spektrafilm_studio::rotate_image(
                            &preview_in,
                            self.state.recipe.rotation,
                        );
                        imagebuf_to_egui_color_image(&r)
                    };
                    if let Some(tex) = &mut self.original_tex {
                        tex.set(rot_disp, TextureOptions::LINEAR);
                    } else {
                        self.original_tex = Some(ctx.load_texture(
                            "original_preview",
                            rot_disp,
                            TextureOptions::LINEAR,
                        ));
                    }
                    self.original_tex_rotation = self.state.recipe.rotation;
                    self.update_ambient_backdrop(ctx, &disp);
                    self.loaded_image = Some(loaded);
                    self.preview_input = Some(preview_in.clone());
                    self.schedule_film_thumbs(ctx, &preview_in);
                    self.spawn_preview_render(ctx.clone());
                } else {
                    self.spawn_load_image(path, ctx.clone());
                }
            }
            MediaMode::Video => {
                if self.state.video.info.is_none() || self.state.video.path.as_ref() != Some(&path)
                {
                    self.open_video(path, ctx);
                } else {
                    self.state.video.preview_dirty = true;
                    self.state.video.force_preview = true;
                }
            }
        }
    }

    fn pick_media_file(&mut self, ctx: &egui::Context) {
        let lang = self.state.lang();
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                tr(lang, "dialog.filter_all_media"),
                &[
                    "jpg", "jpeg", "png", "tif", "tiff", "rw2", "dng", "arw", "cr2", "cr3",
                    "nef", "orf", "mp4", "mov", "mkv", "webm", "m4v", "avi",
                ],
            )
            .add_filter(
                tr(lang, "dialog.filter_photos_raw"),
                &[
                    "jpg", "jpeg", "png", "tif", "tiff", "rw2", "dng", "arw",
                    "cr2", "cr3", "nef", "orf",
                ],
            )
            .add_filter(
                tr(lang, "dialog.filter_video"),
                &["mp4", "mov", "mkv", "webm", "m4v", "avi"],
            )
            .pick_files()
        {
            for (idx, path) in paths.iter().enumerate() {
                if idx == 0 {
                    self.handle_file_path(path, ctx);
                } else {
                    match classify_dropped_file(path) {
                        DroppedFileKind::Image => {
                            let sid = self.state.register_or_activate_session(
                                path.clone(),
                                MediaMode::Photo,
                                false,
                            );
                            self.enqueue_strip_thumb(sid, path.clone(), MediaMode::Photo, ctx);
                        }
                        DroppedFileKind::Video => {
                            let sid = self.state.register_or_activate_session(
                                path.clone(),
                                MediaMode::Video,
                                false,
                            );
                            self.enqueue_strip_thumb(sid, path.clone(), MediaMode::Video, ctx);
                        }
                        _ => self.handle_file_path(path, ctx),
                    }
                }
            }
        }
    }

    fn pick_media_folder(&mut self, ctx: &egui::Context) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                let mut paths: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_file()
                            && matches!(
                                classify_dropped_file(p),
                                DroppedFileKind::Image | DroppedFileKind::Video
                            )
                    })
                    .collect();
                paths.sort();
                let had_active = self.state.active_session_id.is_some();
                for (i, p) in paths.into_iter().take(200).enumerate() {
                    let kind = if classify_dropped_file(&p) == DroppedFileKind::Video {
                        MediaMode::Video
                    } else {
                        MediaMode::Photo
                    };
                    if !had_active && i == 0 {
                        self.handle_file_path(&p, ctx);
                    } else {
                        let sid = self.state.register_or_activate_session(p.clone(), kind, false);
                        self.enqueue_strip_thumb(sid, p, kind, ctx);
                    }
                }
            }
        }
    }

    fn spawn_selected_batch_export(&mut self, ctx: egui::Context) {
        let selected_photos: Vec<(PathBuf, StudioRecipe)> = self
            .state
            .sessions
            .iter()
            .filter(|s| s.batch_selected && s.media_kind == MediaMode::Photo)
            .map(|s| (s.path.clone(), s.recipe.clone()))
            .collect();
        if selected_photos.is_empty() {
            self.state.show_batch_dialog = true;
            return;
        }
        let Some(out_dir) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        let engine = self.engine.clone();
        let store = self.state.store.clone();
        let tx = self.tx.clone();
        let cancel = self.cancel_export.clone();
        cancel.store(false, Ordering::Relaxed);
        let lang = self.state.lang();
        self.busy_export = true;
        self.state.status_message = tr(lang, "status.batch_running").to_string();
        std::thread::spawn(move || {
            let total = selected_photos.len();
            let mut done = 0usize;
            for (idx, (src, recipe)) in selected_photos.into_iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("photo");
                let ext = recipe.export.format.extension();
                let dst = out_dir.join(format!("{stem}_analog.{ext}"));
                let _ = engine.render_file_to_file(
                    &src,
                    &dst,
                    &recipe,
                    &store,
                    None,
                    Some(recipe.export.backend),
                    true,
                );
                done += 1;
                let _ = tx.send(WorkerMsg::ExportProgress((idx + 1) as f32 / total.max(1) as f32));
                ctx.request_repaint();
            }
            let ds = done.to_string();
            let _ = tx.send(WorkerMsg::JobFinished {
                message: tr_fmt(lang, "status.batch_done", &[("done", &ds)]),
                mark_saved: false,
            });
            ctx.request_repaint();
        });
    }

    fn set_video_preview_texture(&mut self, ctx: &egui::Context, image: ColorImage) {
        if let Some(tex) = &mut self.video_tex {
            tex.set(image, TextureOptions::LINEAR);
        } else {
            self.video_tex = Some(ctx.load_texture("video_preview", image, TextureOptions::LINEAR));
        }
    }

    fn start_playback(&mut self, ctx: &egui::Context) {
        if self.playback.playing || self.state.video.loading || self.busy_video_export {
            return;
        }
        let (Some(path), Some(info)) = (
            self.state.video.path.clone(),
            self.state.video.info.clone(),
        ) else {
            return;
        };
        let Some(total) = self.state.video.total_frames() else {
            return;
        };
        let (trim_in, trim_out_opt) = self.state.video.clamped_trim();
        let trim_out = trim_out_opt.unwrap_or(total).min(total).max(trim_in + 1);
        let mut start = self.state.video.frame.clamp(trim_in, trim_out.saturating_sub(1));
        if start >= trim_out.saturating_sub(1) && !self.playback.loop_enabled {
            start = trim_in;
        }
        self.video_preview_cancel.store(true, Ordering::Relaxed);
        self.video_preview_gen = self.video_preview_gen.wrapping_add(1);
        self.video_last_dirty_at = None;

        let mut config = self.state.video.preview_config();
        config.range = ClipRange {
            start_frame: trim_in,
            frame_count: Some(trim_out.saturating_sub(trim_in).max(1)),
        };
        if self.state.recipe.double_exposure.active {
            config.second_exposure = self.second_exposure_preview.clone();
        }
        self.playback.generation = self.playback.generation.wrapping_add(1);
        let generation = self.playback.generation;
        let cancel = Arc::new(AtomicBool::new(false));
        self.playback.cancel = cancel.clone();
        self.playback.playing = true;
        self.state.video.preview_busy = true;
        self.state.video.preview_dirty = false;
        self.state.video.force_preview = false;
        self.state.video.preview_error = None;
        self.playback.last_frame_ms = None;
        let req = PlaybackRequest {
            generation,
            cache_epoch: self.preview_cache_epoch,
            path,
            recipe: self.state.recipe.clone(),
            config,
            start_frame: start,
            end_frame_exclusive: Some(trim_out),
            loop_range_start: trim_in,
            loop_playback: self.playback.loop_enabled,
            fps: info.fps.as_f64(),
            engine: self.engine.clone(),
            store: self.state.store.clone(),
            cancel,
            tx: self.tx.clone(),
            ctx: ctx.clone(),
        };
        let (lock, cvar) = &*self.playback_slot;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        *guard = Some(req);
        cvar.notify_one();
        ctx.request_repaint();
    }

    fn stop_playback(&mut self, refresh_preview: bool) {
        if !self.playback.playing {
            return;
        }
        self.playback.cancel.store(true, Ordering::Relaxed);
        self.playback.playing = false;
        self.state.video.preview_busy = false;
        if refresh_preview {
            self.state.video.preview_dirty = true;
            self.state.video.force_preview = true;
        }
    }

    fn toggle_playback(&mut self, ctx: &egui::Context) {
        if self.playback.playing {
            self.stop_playback(true);
        } else {
            self.start_playback(ctx);
        }
    }

    fn step_frame(&mut self, delta: i64) {
        self.stop_playback(false);
        let total = self.state.video.total_frames();
        let last = total.map(|n| n.saturating_sub(1));
        let current = self.state.video.frame as i64;
        let mut next = (current + delta).max(0) as u64;
        if let Some(last) = last {
            next = next.min(last);
        }
        if next != self.state.video.frame {
            self.state.video.frame = next;
            self.state.video.preview_dirty = true;
            self.state.video.force_preview = true;
        }
    }

    fn jump_frame(&mut self, frame: u64) {
        self.stop_playback(false);
        let total = self.state.video.total_frames();
        let last = total.map(|n| n.saturating_sub(1)).unwrap_or(frame);
        let frame = frame.min(last);
        if frame != self.state.video.frame {
            self.state.video.frame = frame;
            self.state.video.preview_dirty = true;
            self.state.video.force_preview = true;
        }
    }

    fn set_trim_in_here(&mut self) {
        self.stop_playback(false);
        let total = self.state.video.total_frames();
        let frame = self.state.video.frame;
        self.state.video.trim_in = frame;
        if let Some(out) = self.state.video.trim_out {
            if out <= frame {
                self.state.video.trim_out = total.map(|n| (frame + 1).min(n));
            }
        }
        self.state.video.preview_dirty = true;
        self.state.video.force_preview = true;
    }

    fn set_trim_out_here(&mut self) {
        self.stop_playback(false);
        let total = self.state.video.total_frames();
        let end = self.state.video.frame.saturating_add(1);
        let end = total.map(|n| end.min(n)).unwrap_or(end);
        self.state.video.trim_out = Some(end.max(self.state.video.trim_in + 1));
        self.state.video.preview_dirty = true;
        self.state.video.force_preview = true;
    }

    fn handle_video_transport_action(&mut self, action: VideoTransportAction, ctx: &egui::Context) {
        match action {
            VideoTransportAction::None => {}
            VideoTransportAction::TogglePlayback => self.toggle_playback(ctx),
            VideoTransportAction::StepFrame(delta) => self.step_frame(delta),
            VideoTransportAction::JumpFrame(frame) => self.jump_frame(frame),
            VideoTransportAction::ScrubToFrame(frame) => {
                self.stop_playback(false);
                let total = self.state.video.total_frames();
                let last = total.map(|n| n.saturating_sub(1)).unwrap_or(frame);
                self.state.video.frame = frame.min(last);
                self.state.video.preview_dirty = true;
                self.state.video.force_preview = true;
            }
            VideoTransportAction::SetTrimIn => self.set_trim_in_here(),
            VideoTransportAction::SetTrimOut => self.set_trim_out_here(),
        }
    }

    fn open_video(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.stop_playback(false);
        let sid = self
            .state
            .register_or_activate_session(path.clone(), MediaMode::Video, true);
        if self
            .state
            .sessions
            .iter()
            .find(|s| s.id == sid)
            .is_some_and(|s| s.strip_thumb_tex.is_none())
        {
            self.enqueue_strip_thumb(sid, path.clone(), MediaMode::Video, ctx);
        }
        self.state.media_mode = MediaMode::Video;
        self.state.workspace_view = WorkspaceView::Develop;
        self.state.video.loading = true;
        self.state.video.error = None;
        self.state.video.info = None;
        self.state.video.path = Some(path.clone());
        self.state.video.frame = 0;
        self.state.video.trim_in = 0;
        self.state.video.trim_out = None;
        self.state.video.preview_dirty = false;
        self.state.video.force_preview = false;
        self.state.video.preview_busy = false;
        self.state.video.preview_error = None;
        self.state.video.last_preview_frame = None;
        self.state.video.last_preview_ms = None;
        self.state.video.last_preview_backend = None;
        self.video_preview_gen = self.video_preview_gen.wrapping_add(1);
        self.video_preview_cancel.store(true, Ordering::Relaxed);
        self.video_tex = None;
        self.video_histogram = None;
        self.video_last_dirty_at = None;
        let fname = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let lang = self.state.lang();
        self.state.status_message = tr_fmt(lang, "status.video_probing", &[("name", &fname)]);
        let tx = self.tx.clone();
        let ctx_worker = ctx.clone();
        std::thread::spawn(move || {
            match probe_video_file(&path, None) {
                Ok(info) => {
                    let _ = tx.send(WorkerMsg::VideoLoaded {
                        path,
                        info: Box::new(info),
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::VideoLoadFailed {
                        path,
                        error: format!("{e:#}"),
                    });
                }
            }
            ctx_worker.request_repaint();
        });
    }

    fn spawn_video_preview(&mut self, ctx: &egui::Context) {
        let Some(path) = self.state.video.path.clone() else {
            return;
        };
        if self.state.video.loading || self.state.video.info.is_none() {
            return;
        }
        self.video_preview_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.video_preview_cancel = cancel.clone();
        self.video_preview_gen = self.video_preview_gen.wrapping_add(1);
        let generation = self.video_preview_gen;
        let mut config = self.state.video.preview_config();
        if self.state.recipe.double_exposure.active {
            config.second_exposure = self.second_exposure_preview.clone();
        }
        let mut recipe = self.state.recipe.clone();
        if self.state.crop_mode {
            recipe.crop.active = false;
        }
        let req = VideoPreviewRequest {
            generation,
            cache_epoch: self.preview_cache_epoch,
            path,
            frame: self.state.video.frame,
            recipe,
            config,
            engine: self.engine.clone(),
            store: self.state.store.clone(),
            cancel,
            ctx: ctx.clone(),
        };
        self.state.video.preview_dirty = false;
        self.state.video.force_preview = false;
        self.state.video.preview_busy = true;
        self.state.video.preview_error = None;
        {
            let (lock, cvar) = &*self.video_preview_slot;
            let mut guard = match lock.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            *guard = Some(req);
            cvar.notify_one();
        }
        ctx.request_repaint();
    }

    fn spawn_video_export(&mut self, out_path: PathBuf, ctx: egui::Context) {
        let Some(input) = self.state.video.path.clone() else {
            return;
        };
        if self.busy_video_export || self.busy_export {
            return;
        }
        self.stop_playback(true);
        let recipe = self.state.recipe.clone();
        let mut config = self.state.video.export_config();
        if recipe.double_exposure.active {
            config.second_exposure = self
                .second_exposure_loaded
                .as_ref()
                .map(|l| Arc::new(l.linear_rec2020.clone()));
        }
        let engine = self.engine.clone();
        let store = self.state.store.clone();
        let tx = self.tx.clone();
        let cancel = self.cancel_video_export.clone();
        cancel.store(false, Ordering::Relaxed);
        let lang = self.state.lang();
        self.state.video.exporting = true;
        self.busy_video_export = true;
        self.state.video.export_progress = Some(0.0);
        self.state.error_message = None;
        self.state.status_message = tr(lang, "status.video_exporting").to_string();
        let ctx_worker = ctx.clone();
        std::thread::spawn(move || {
            let tx_prog = tx.clone();
            let ctx_prog = ctx_worker.clone();
            let on_progress = move |p: VideoProgress| {
                let frac = p
                    .total_frames
                    .map(|total| {
                        ((p.output_frame + 1) as f32 / total.max(1) as f32).clamp(0.0, 1.0)
                    })
                    .unwrap_or(0.0);
                let _ = tx_prog.send(WorkerMsg::VideoExportProgress(frac));
                ctx_prog.request_repaint();
            };
            match render_video_file(
                &input,
                &out_path,
                &recipe,
                &config,
                &engine,
                &store,
                Some(&cancel),
                on_progress,
            ) {
                Ok(summary) => {
                    let _ = tx.send(WorkerMsg::VideoExportDone {
                        output: out_path,
                        summary: Box::new(summary),
                    });
                }
                Err(e) => {
                    let error = format!("{e:#}");
                    let cancelled = error.contains("cancelled");
                    let _ = tx.send(WorkerMsg::VideoExportFailed { error, cancelled });
                }
            }
            ctx_worker.request_repaint();
        });
    }

    fn spawn_load_image(&mut self, path: PathBuf, ctx: egui::Context) {
        let tx = self.tx.clone();
        let fallback = self
            .state
            .recipe
            .input_color_space_override
            .unwrap_or(self.state.recipe.export.output_color_space);
        let lang = self.state.lang();
        let fname = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        self.state.status_message = tr_fmt(lang, "status.loading_file", &[("name", &fname)]);
        self.state.preview_rendering = true;
        std::thread::spawn(move || {
            match load_image(&path, fallback) {
                Ok(loaded) => {
                    let preview_orig = spektrafilm_studio::engine::resize_max_dim(
                        &loaded.linear_rec2020,
                        PREVIEW_MAX_DIM,
                    );
                    let display = imagebuf_to_egui_color_image(&preview_orig);
                    let _ = tx.send(WorkerMsg::ImageLoaded {
                        path,
                        loaded: Box::new(loaded),
                        preview_input: Arc::new(preview_orig),
                        original_display: display,
                    });
                }
                Err(e) => {
                    let es = format!("{e:#}");
                    let _ = tx.send(WorkerMsg::Error(tr_fmt(
                        lang,
                        "status.err_load_image",
                        &[("error", &es)],
                    )));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_preview_render(&mut self, ctx: egui::Context) {
        let Some(input) = self.preview_input.clone() else {
            return;
        };
        // Immediately cancel any running stale bokeh/film preview job
        self.active_preview_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_preview_cancel = cancel.clone();

        self.render_gen += 1;
        let generation = self.render_gen;
        let mut recipe = self.state.recipe.clone();
        // Always preview the uncropped rotated image while the interactive crop overlay is open.
        if self.state.crop_mode {
            recipe.crop.active = false;
        }
        let store = self.state.store.clone();
        let depth_map = self.depth_map.as_ref().map(|(_, dm)| dm.clone());
        let second_exposure = self.second_exposure_preview.clone();
        let lang = self.state.lang();
        self.state.preview_dirty = false;
        self.state.preview_rendering = true;

        let (lock, cvar) = &*self.preview_slot;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        *guard = Some(PreviewRequest {
            generation,
            cache_epoch: self.preview_cache_epoch,
            input,
            recipe,
            store,
            depth_map,
            second_exposure,
            cancel,
            lang,
            ctx,
        });
        cvar.notify_one();
    }

    fn spawn_full_export(&mut self, out_path: PathBuf, ctx: egui::Context) {
        let Some(loaded) = self.loaded_image.clone() else {
            return;
        };
        let input_path = self.state.current_image_path.clone();
        let depth_path = self.depth_map.as_ref().map(|(p, _)| p.clone());
        let depth_buf = self.depth_map.as_ref().map(|(_, dm)| dm.clone());
        let second_path = if self.state.recipe.double_exposure.active {
            self.state.second_exposure_path.clone()
        } else {
            None
        };
        let second_buf = if self.state.recipe.double_exposure.active {
            self.second_exposure_loaded.clone()
        } else {
            None
        };
        let engine = self.engine.clone();
        let recipe = self.state.recipe.clone();
        let store = self.state.store.clone();
        let tx = self.tx.clone();
        let cancel = self.cancel_export.clone();
        cancel.store(false, Ordering::Relaxed);
        let lang = self.state.lang();
        self.busy_export = true;
        self.state.export_progress = Some(0.02);
        let out_disp = out_path.display().to_string();
        self.state.status_message = tr_fmt(lang, "status.exporting_full", &[("path", &out_disp)]);

        std::thread::spawn(move || {
            if recipe.export.backend == ExportBackend::CpuF64 {
                if let (Some(src_path), Some(f64_bin)) = (input_path.as_deref(), locate_f64_cli()) {
                    match run_f64_subprocess(
                        &f64_bin,
                        src_path,
                        &out_path,
                        &recipe,
                        engine.data_dir(),
                        store.root(),
                        depth_path.as_deref(),
                        second_path.as_deref(),
                        &cancel,
                        lang,
                    ) {
                        Ok(_) => {
                            let ps = out_path.display().to_string();
                            let msg = tr_fmt(
                                lang,
                                "status.exported_f64_ok",
                                &[("cs", recipe.export.output_color_space.display_name()), ("path", &ps)],
                            );
                            let _ = tx.send(WorkerMsg::JobFinished {
                                message: msg,
                                mark_saved: true,
                            });
                            ctx.request_repaint();
                            return;
                        }
                        Err(e) => {
                            let es = format!("{e:#}");
                            let _ = tx.send(WorkerMsg::Error(tr_fmt(
                                lang,
                                "status.err_export_f64",
                                &[("error", &es)],
                            )));
                            ctx.request_repaint();
                            return;
                        }
                    }
                }
            }

            let long_dim = loaded.linear_rec2020.width.max(loaded.linear_rec2020.height);
            let tx_prog = tx.clone();
            let ctx_prog = ctx.clone();
            let on_prog = move |p: f32| {
                let _ = tx_prog.send(WorkerMsg::ExportProgress(p));
                ctx_prog.request_repaint();
            };

            let render_res = if long_dim > 2560 {
                render_image_tiled_with_context(
                    &engine,
                    &loaded.linear_rec2020,
                    &recipe,
                    &store,
                    2048,
                    64,
                    None,
                    depth_buf.as_deref(),
                    second_buf.as_ref().map(|l| &l.linear_rec2020),
                    Some(&cancel),
                    Some(&on_prog),
                )
            } else {
                let de_ctx = second_buf
                    .as_ref()
                    .map(|l| DoubleExposureContext::new(&l.linear_rec2020));
                engine.render_image_with_double_exposure(
                    &loaded.linear_rec2020,
                    &recipe,
                    &store,
                    None,
                    None,
                    None,
                    depth_buf.as_deref(),
                    de_ctx.as_ref(),
                )
            };

            let res = render_res.and_then(|rendered| {
                save_image(
                    &out_path,
                    &rendered.linear_rec2020,
                    &recipe.export,
                    engine.data_dir(),
                    Some(&loaded.metadata),
                )?;
                Ok((
                    rendered.linear_rec2020.width,
                    rendered.linear_rec2020.height,
                    rendered.elapsed_ms,
                ))
            });
            match res {
                Ok((w, h, ms)) => {
                    let ws = w.to_string();
                    let hs = h.to_string();
                    let mss = ms.to_string();
                    let ps = out_path.display().to_string();
                    let _ = tx.send(WorkerMsg::JobFinished {
                        message: tr_fmt(
                            lang,
                            "status.exported_ok",
                            &[
                                ("w", &ws),
                                ("h", &hs),
                                ("cs", recipe.export.output_color_space.display_name()),
                                ("ms", &mss),
                                ("path", &ps),
                            ],
                        ),
                        mark_saved: true,
                    });
                }
                Err(e) => {
                    let es = format!("{e:#}");
                    let _ = tx.send(WorkerMsg::Error(tr_fmt(
                        lang,
                        "status.err_export",
                        &[("error", &es)],
                    )));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_batch_export(&mut self, ctx: egui::Context) {
        let (Some(in_dir), Some(out_dir)) = (
            self.state.batch_input_dir.clone(),
            self.state.batch_output_dir.clone(),
        ) else {
            return;
        };
        let engine = self.engine.clone();
        let recipe = self.state.recipe.clone();
        let store = self.state.store.clone();
        let tx = self.tx.clone();
        let cancel = self.cancel_export.clone();
        cancel.store(false, Ordering::Relaxed);
        let lang = self.state.lang();
        self.busy_export = true;
        self.state.status_message = tr(lang, "status.batch_running").to_string();

        std::thread::spawn(move || {
            let res = run_batch(&engine, &store, &in_dir, &out_dir, &recipe, &cancel);
            match res {
                Ok((done, total, cancelled)) => {
                    let ds = done.to_string();
                    let ts = total.to_string();
                    let msg = if cancelled {
                        tr_fmt(lang, "status.batch_cancelled", &[("done", &ds), ("total", &ts)])
                    } else {
                        tr_fmt(lang, "status.batch_done", &[("done", &ds)])
                    };
                    let _ = tx.send(WorkerMsg::JobFinished {
                        message: msg,
                        mark_saved: !cancelled,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!("{e:#}")));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_s9_lut_export(&mut self, out_path: PathBuf, ctx: egui::Context) {
        let engine = self.engine.clone();
        let recipe = self.state.recipe.clone();
        let store = self.state.store.clone();
        let space = self.state.s9_export_space;
        let size = self.state.s9_export_size;
        let lang = self.state.lang();
        let tx = self.tx.clone();
        self.busy_export = true;
        let sz = size.to_string();
        self.state.status_message = tr_fmt(lang, "status.s9_baking", &[("size", &sz)]);

        std::thread::spawn(move || {
            match engine.bake_lumix_lut(&recipe, &store, space, size, &out_path) {
                Ok(()) => {
                    let ps = out_path.display().to_string();
                    let _ = tx.send(WorkerMsg::JobFinished {
                        message: tr_fmt(
                            lang,
                            "status.s9_done",
                            &[("size", &sz), ("path", &ps)],
                        ),
                        mark_saved: true,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!("{e:#}")));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_app_update_check(&mut self, ctx: egui::Context, manual: bool) {
        if matches!(
            self.state.app_update_phase,
            AppUpdatePhase::Checking | AppUpdatePhase::Downloading(_)
        ) {
            return;
        }
        self.state.app_update_phase = AppUpdatePhase::Checking;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = check_latest_app_release(LATERNA_GITHUB_REPO, CURRENT_APP_VERSION)
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(WorkerMsg::AppUpdateCheckDone {
                manual,
                result: res,
            });
            ctx.request_repaint();
        });
    }

    fn spawn_app_update_download(&mut self, ctx: egui::Context) {
        if matches!(self.state.app_update_phase, AppUpdatePhase::Downloading(_)) {
            return;
        }
        let Some(release) = self.state.app_update_release.clone() else {
            return;
        };
        if !self.state.app_update_portable_install {
            return;
        }
        let user_dir = self.state.store.root().to_path_buf();
        let cancel = self.cancel_app_update.clone();
        cancel.store(false, Ordering::Relaxed);
        let tx = self.tx.clone();
        self.state.app_update_phase = AppUpdatePhase::Downloading(0.0);
        std::thread::spawn(move || {
            let tx_p = tx.clone();
            let ctx_p = ctx.clone();
            match download_and_stage_windows_update(&release, &user_dir, Some(&cancel), |p| {
                let _ = tx_p.send(WorkerMsg::AppUpdateDownloadProgress(p));
                ctx_p.request_repaint();
            }) {
                Ok(staged) => {
                    let _ = tx.send(WorkerMsg::AppUpdateStaged(Box::new(staged)));
                }
                Err(e) => {
                    let cancelled = cancel.load(Ordering::Relaxed);
                    let _ = tx.send(WorkerMsg::AppUpdateFailed {
                        cancelled,
                        error: format!("{e:#}"),
                    });
                }
            }
            ctx.request_repaint();
        });
    }

    fn apply_app_update_and_restart(&mut self, ctx: &egui::Context) {
        let lang = self.state.lang();
        if self.busy_export || self.busy_video_export {
            self.state.status_message = tr(lang, "status.app_update_export_busy").to_string();
            return;
        }
        let (Some(staged), Some(install_dir)) =
            (self.state.app_update_staged.clone(), current_install_dir())
        else {
            return;
        };
        match launch_windows_update_and_exit(&staged, &install_dir, CURRENT_APP_VERSION) {
            Ok(()) => {
                self.stop_playback(false);
                self.state.allow_close_now = true;
                self.state.show_app_update_dialog = false;
                self.state.show_close_confirm_dialog = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
                let msg = format!("{e:#}");
                self.state.app_update_phase = AppUpdatePhase::Error(msg.clone());
                self.state.error_message = Some(msg);
            }
        }
    }

    fn open_app_release_in_browser(&self) {
        let url = self
            .state
            .app_update_staged
            .as_ref()
            .map(|s| s.release_url.as_str())
            .or_else(|| self.state.app_update_release.as_ref().map(|r| r.html_url.as_str()))
            .unwrap_or("");
        if url.is_empty() || !is_allowed_github_url(url, LATERNA_GITHUB_REPO) {
            return;
        }
        #[cfg(windows)]
        {
            let _ = Command::new("explorer.exe").arg(url).spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = Command::new("open").arg(url).spawn();
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let _ = Command::new("xdg-open").arg(url).spawn();
        }
    }

    fn spawn_github_check(&mut self, ctx: egui::Context) {
        let repo = self.state.updater_repo.clone();
        let lang = self.state.lang();
        let tx = self.tx.clone();
        self.state.updater_busy = true;
        self.state.updater_status = Some(tr_fmt(lang, "status.gh_checking", &[("repo", &repo)]));
        std::thread::spawn(move || {
            match check_github_latest_release(&repo) {
                Ok(info) => {
                    let _ = tx.send(WorkerMsg::GithubReleaseFound(info));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!("{e:#}")));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_github_install(&mut self, ctx: egui::Context) {
        let Some(release) = self.state.updater_remote.clone() else {
            return;
        };
        let overlay = self.state.store.spektrafilm_overlay_dir();
        let lang = self.state.lang();
        let tx = self.tx.clone();
        self.state.updater_busy = true;
        self.state.updater_status = Some(tr_fmt(
            lang,
            "status.gh_downloading",
            &[("repo", &release.repo), ("tag", &release.tag_name)],
        ));
        std::thread::spawn(move || {
            match download_and_install_release(&release, &overlay) {
                Ok(rep) => {
                    let ps = rep.profiles_imported.to_string();
                    let as_ = rep.assets_imported.to_string();
                    let _ = tx.send(WorkerMsg::SpektrafilmUpdated(tr_fmt(
                        lang,
                        "status.archive_imported",
                        &[("profiles", &ps), ("assets", &as_), ("source", &rep.source_label)],
                    )));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!("{e:#}")));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_load_second_exposure(&mut self, path: PathBuf, ctx: egui::Context) {
        let fallback_cs = self.state.recipe.export.output_color_space;
        let tx = self.tx.clone();
        let lang = self.state.lang();
        std::thread::spawn(move || {
            match load_image(&path, fallback_cs) {
                Ok(loaded) => {
                    let preview_buf = Arc::new(spektrafilm_studio::engine::resize_max_dim(
                        &loaded.linear_rec2020,
                        PREVIEW_MAX_DIM,
                    ));
                    let thumb_buf =
                        spektrafilm_studio::engine::resize_max_dim(&loaded.linear_rec2020, 320);
                    let thumb = imagebuf_to_egui_color_image(&thumb_buf);
                    let _ = tx.send(WorkerMsg::SecondExposureLoaded {
                        path,
                        loaded: Box::new(loaded),
                        preview_buf,
                        thumb,
                    });
                }
                Err(e) => {
                    let es = format!("{e:#}");
                    let _ = tx.send(WorkerMsg::Error(tr_fmt(
                        lang,
                        "status.err_load_image",
                        &[("error", &es)],
                    )));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_reference_match(&mut self, path: PathBuf, ctx: egui::Context) {
        let engine = self.engine.clone();
        let store = self.state.store.clone();
        let target_preview = self.preview_input.clone();
        let tx = self.tx.clone();
        let lang = self.state.lang();
        let fname = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        // Keep previous reference_image_path untouched until decode & analysis succeed.
        self.state.reference_match_busy = true;
        self.state.error_message = None;
        self.state.status_message = tr_fmt(lang, "status.match_analyzing", &[("name", &fname)]);

        std::thread::spawn(move || {
            let outcome = (|| -> anyhow::Result<(ReferenceMatchReport, ColorImage)> {
                let ref_loaded = load_image(&path, WorkingColorSpace::Srgb)?;
                let thumb_buf =
                    spektrafilm_studio::engine::resize_max_dim(&ref_loaded.linear_rec2020, 320);
                let thumb = imagebuf_to_egui_color_image(&thumb_buf);
                let sig = analyze_reference_image(&ref_loaded.linear_rec2020, &fname);
                drop(ref_loaded);

                let report = match_reference_look(
                    &engine,
                    &store,
                    &sig,
                    target_preview.as_deref(),
                    &ReferenceMatchOptions::default(),
                )?;
                Ok((report, thumb))
            })();

            match outcome {
                Ok((report, thumb)) => {
                    let _ = tx.send(WorkerMsg::ReferenceMatchDone {
                        path,
                        report: Box::new(report),
                        thumb,
                    });
                }
                Err(e) => {
                    let es = format!("{e:#}");
                    let _ = tx.send(WorkerMsg::Error(tr_fmt(
                        lang,
                        "status.match_err",
                        &[("error", &es)],
                    )));
                }
            }
            ctx.request_repaint();
        });
    }

    fn poll_worker(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::ImageLoaded {
                    path,
                    loaded,
                    preview_input,
                    original_display,
                } => {
                    self.stop_playback(false);
                    let existing_sid = self.state.find_session_by_path(&path);
                    let sid = if let Some(eid) = existing_sid {
                        self.state.activate_session(eid);
                        eid
                    } else {
                        let new_id = self.state.register_or_activate_session(
                            path.clone(),
                            MediaMode::Photo,
                            true,
                        );
                        self.state.reset_to_original_for_import();
                        new_id
                    };
                    self.state.media_mode = MediaMode::Photo;
                    self.state.current_image_path = Some(path.clone());
                    self.state.image_dims = Some((
                        loaded.metadata.original_width,
                        loaded.metadata.original_height,
                    ));
                    self.state.detected_icc = loaded.metadata.detected_icc;
                    if existing_sid.is_none() {
                        self.depth_map = None;
                        self.state.reset_view();
                    }
                    self.state.sync_active_into_session();
                    self.original_tex_rotation = self.state.recipe.rotation;
                    let rot_disp = if self.state.recipe.rotation.is_identity() {
                        original_display.clone()
                    } else {
                        let r = spektrafilm_studio::rotate_image(
                            &preview_input,
                            self.state.recipe.rotation,
                        );
                        imagebuf_to_egui_color_image(&r)
                    };
                    if let Some(tex) = &mut self.original_tex {
                        tex.set(rot_disp, TextureOptions::LINEAR);
                    } else {
                        self.original_tex = Some(ctx.load_texture(
                            "original_preview",
                            rot_disp,
                            TextureOptions::LINEAR,
                        ));
                    }
                    let loaded_arc: Arc<LoadedImage> = Arc::from(loaded);
                    self.loaded_image = Some(loaded_arc.clone());
                    self.preview_input = Some(preview_input.clone());
                    self.push_photo_lru(sid, loaded_arc, preview_input.clone(), original_display.clone());
                    if self
                        .state
                        .sessions
                        .iter()
                        .find(|s| s.id == sid)
                        .is_some_and(|s| s.strip_thumb_tex.is_none())
                    {
                        let thumb_img = glass::build_blurred_color_image(&original_display, 160, 0, 0);
                        if let Some(s) = self.state.sessions.iter_mut().find(|s| s.id == sid) {
                            s.strip_thumb_tex = Some(ctx.load_texture(
                                format!("strip_thumb_{sid}"),
                                thumb_img,
                                TextureOptions::LINEAR,
                            ));
                        }
                    }
                    self.update_ambient_backdrop(ctx, &original_display);
                    self.schedule_film_thumbs(ctx, &preview_input);
                    let fname = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                    let w_s = self.state.image_dims.unwrap().0.to_string();
                    let h_s = self.state.image_dims.unwrap().1.to_string();
                    self.state.status_message = self.state.tr_fmt(
                        "status.original_loaded",
                        &[("name", &fname), ("w", &w_s), ("h", &h_s)],
                    );
                    self.spawn_preview_render(ctx.clone());
                }
                WorkerMsg::PreviewDone {
                    generation,
                    image,
                    histogram,
                    elapsed_ms,
                    backend,
                } => {
                    if generation == self.render_gen {
                        self.update_canvas_blur_backdrop(ctx, &image);
                        if let Some(tex) = &mut self.processed_tex {
                            tex.set(image, TextureOptions::LINEAR);
                        } else {
                            self.processed_tex = Some(ctx.load_texture(
                                "processed_preview",
                                image,
                                TextureOptions::LINEAR,
                            ));
                        }
                        self.histogram = Some(histogram);
                        self.state.last_render_ms = Some(elapsed_ms);
                        self.state.last_backend = backend;
                        self.state.preview_rendering = false;
                    }
                }
                WorkerMsg::FilmThumbReady {
                    generation,
                    profile_id,
                    image,
                } => {
                    if generation == self.film_thumb_gen {
                        let tex = ctx.load_texture(
                            format!("film_thumb_{profile_id}"),
                            image,
                            TextureOptions::LINEAR,
                        );
                        self.state.film_thumb_textures.insert(profile_id, tex);
                    }
                }
                WorkerMsg::StripThumbReady { session_id, image } => {
                    if let Some(s) = self.state.sessions.iter_mut().find(|s| s.id == session_id) {
                        s.strip_thumb_tex = Some(ctx.load_texture(
                            format!("strip_thumb_{session_id}"),
                            image,
                            TextureOptions::LINEAR,
                        ));
                    }
                }
                WorkerMsg::ExportProgress(p) => {
                    self.state.export_progress = Some(p.clamp(0.0, 1.0));
                }
                WorkerMsg::JobFinished {
                    message,
                    mark_saved,
                } => {
                    self.busy_export = false;
                    self.state.export_progress = None;
                    if mark_saved {
                        self.state.mark_project_saved();
                    }
                    self.state.status_message = message;
                }
                WorkerMsg::GithubReleaseFound(info) => {
                    self.state.updater_busy = false;
                    self.state.updater_status = Some(self.state.tr_fmt(
                        "status.gh_found",
                        &[("name", &info.name), ("tag", &info.tag_name)],
                    ));
                    self.state.updater_remote = Some(info);
                }
                WorkerMsg::SpektrafilmUpdated(msg) => {
                    self.state.updater_busy = false;
                    self.state.updater_status = Some(msg.clone());
                    self.state.status_message = msg;
                    self.reload_profile_catalogs();
                    self.state.mark_dirty();
                }
                WorkerMsg::AppUpdateCheckDone { manual, result } => match result {
                    Ok(Some(release)) => {
                        let v = release.version.clone();
                        self.state.app_update_release = Some(release);
                        self.state.app_update_phase = AppUpdatePhase::Available;
                        if manual || self.state.theme.auto_download_app_updates {
                            self.state.status_message = self
                                .state
                                .tr_fmt("status.app_update_available", &[("ver", &v)]);
                        }
                        if self.state.theme.auto_download_app_updates
                            && self.state.app_update_portable_install
                        {
                            self.spawn_app_update_download(ctx.clone());
                        }
                    }
                    Ok(None) => {
                        self.state.app_update_release = None;
                        self.state.app_update_phase = AppUpdatePhase::UpToDate;
                        if manual {
                            self.state.status_message = self.state.tr_fmt(
                                "status.app_update_uptodate",
                                &[("ver", CURRENT_APP_VERSION)],
                            );
                        }
                    }
                    Err(err) => {
                        if manual {
                            self.state.app_update_phase = AppUpdatePhase::Error(err.clone());
                            self.state.error_message = Some(err);
                        } else {
                            self.state.app_update_phase = AppUpdatePhase::Idle;
                        }
                    }
                },
                WorkerMsg::AppUpdateDownloadProgress(p) => {
                    if matches!(self.state.app_update_phase, AppUpdatePhase::Downloading(_)) {
                        self.state.app_update_phase = AppUpdatePhase::Downloading(p.clamp(0.0, 1.0));
                    }
                }
                WorkerMsg::AppUpdateStaged(staged) => {
                    let v = staged.version.clone();
                    self.state.app_update_staged = Some(*staged);
                    self.state.app_update_phase = AppUpdatePhase::ReadyToInstall;
                    self.state.status_message = self
                        .state
                        .tr_fmt("status.app_update_ready", &[("ver", &v)]);
                }
                WorkerMsg::AppUpdateFailed { cancelled, error } => {
                    if cancelled {
                        self.state.app_update_phase = if self.state.app_update_release.is_some() {
                            AppUpdatePhase::Available
                        } else {
                            AppUpdatePhase::Idle
                        };
                    } else {
                        self.state.app_update_phase = AppUpdatePhase::Error(error.clone());
                        self.state.error_message = Some(error);
                    }
                }
                WorkerMsg::ReferenceMatchDone {
                    path,
                    report,
                    thumb,
                } => {
                    self.state.reference_match_busy = false;
                    self.state.reference_image_path = Some(path);
                    self.state.reference_thumb_tex = Some(ctx.load_texture(
                        "reference_match_thumb",
                        thumb,
                        TextureOptions::LINEAR,
                    ));
                    let summary = report.candidates.first().map(|c| {
                        (
                            c.film_name.clone(),
                            format!("{:.0}", c.score_pct),
                            report.elapsed_ms.to_string(),
                        )
                    });
                    self.state.reference_match_report = Some(*report);
                    if self.state.apply_matched_candidate(0) {
                        self.state.commit_undo_if_pending(false);
                    }
                    if let Some((film, score, ms)) = summary {
                        self.state.status_message = self.state.tr_fmt(
                            "status.match_done",
                            &[("film", &film), ("score", &score), ("ms", &ms)],
                        );
                    }
                }
                WorkerMsg::SecondExposureLoaded {
                    path,
                    loaded,
                    preview_buf,
                    thumb,
                } => {
                    let fname = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                    self.state.second_exposure_dims = Some((
                        loaded.metadata.original_width,
                        loaded.metadata.original_height,
                    ));
                    self.state.second_exposure_path = Some(path);
                    self.state.second_exposure_thumb_tex = Some(ctx.load_texture(
                        "second_exposure_thumb",
                        thumb,
                        TextureOptions::LINEAR,
                    ));
                    self.second_exposure_loaded = Some(Arc::from(loaded));
                    self.second_exposure_preview = Some(preview_buf);
                    self.state.recipe.double_exposure.active = true;
                    self.state.status_message = self
                        .state
                        .tr_fmt("double.status_loaded", &[("name", &fname)]);
                    self.state.mark_dirty();
                }
                WorkerMsg::VideoLoaded { path, info } => {
                    if self.state.video.path.as_ref() == Some(&path) && self.state.video.loading
                    {
                        let w = info.width;
                        let h = info.height;
                        let fps = info.fps.as_f64();
                        let had_unsaved = self.state.has_unsaved_changes();
                        self.state.video.set_loaded_clip(path.clone(), *info);
                        if !had_unsaved {
                            self.state.mark_project_saved();
                        }
                        self.state.video.preview_busy = false;
                        self.video_tex = None;
                        self.state.error_message = None;
                        let fname = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string();
                        let ws = w.to_string();
                        let hs = h.to_string();
                        let fps_s = format!("{fps:.3}");
                        self.state.status_message = self.state.tr_fmt(
                            "status.video_loaded",
                            &[("name", &fname), ("w", &ws), ("h", &hs), ("fps", &fps_s)],
                        );
                    }
                }
                WorkerMsg::VideoLoadFailed { path, error } => {
                    if self.state.video.path.as_ref() == Some(&path) && self.state.video.loading
                    {
                        self.state.video.loading = false;
                        self.state.video.info = None;
                        self.state.video.preview_dirty = false;
                        self.state.video.preview_busy = false;
                        self.state.video.error = Some(error.clone());
                        self.state.error_message = Some(error);
                    }
                }
                WorkerMsg::VideoPreviewDone {
                    generation,
                    frame,
                    image,
                    elapsed_ms,
                    backend,
                } => {
                    if generation == self.video_preview_gen && !self.playback.playing {
                        self.update_ambient_backdrop(ctx, &image);
                        self.update_canvas_blur_backdrop(ctx, &image);
                        self.video_histogram = Some(PreviewHistogram::from_color_image(&image));
                        self.set_video_preview_texture(ctx, image);
                        self.state.video.preview_busy = false;
                        self.state.video.preview_error = None;
                        self.state.video.last_preview_frame = Some(frame);
                        self.state.video.last_preview_ms = Some(elapsed_ms);
                        self.state.video.last_preview_backend = Some(backend);
                    }
                }
                WorkerMsg::VideoPreviewFailed { generation, error } => {
                    if generation == self.video_preview_gen && !self.playback.playing {
                        self.state.video.preview_busy = false;
                        self.state.video.preview_error = Some(error.clone());
                        self.state.error_message = Some(error);
                    }
                }
                WorkerMsg::PlaybackFrame {
                    generation,
                    frame,
                    image,
                    elapsed_ms,
                    backend,
                } => {
                    if generation == self.playback.generation && self.playback.playing {
                        self.video_histogram = Some(PreviewHistogram::from_color_image(&image));
                        self.set_video_preview_texture(ctx, image);
                        self.state.video.frame = frame;
                        self.state.video.preview_busy = false;
                        self.state.video.preview_dirty = false;
                        self.state.video.preview_error = None;
                        self.state.video.last_preview_frame = Some(frame);
                        self.state.video.last_preview_ms = Some(elapsed_ms);
                        self.state.video.last_preview_backend = Some(backend);
                        self.playback.last_frame_ms = Some(elapsed_ms);
                    }
                }
                WorkerMsg::PlaybackFinished {
                    generation,
                    cancelled,
                } => {
                    if generation == self.playback.generation && self.playback.playing {
                        self.playback.playing = false;
                        self.state.video.preview_busy = false;
                        if cancelled {
                            self.state.video.preview_dirty = true;
                            self.state.video.force_preview = true;
                        }
                    }
                }
                WorkerMsg::PlaybackFailed { generation, error } => {
                    if generation == self.playback.generation {
                        self.playback.playing = false;
                        self.state.video.preview_busy = false;
                        self.state.video.preview_error = Some(error.clone());
                        self.state.error_message = Some(error);
                    }
                }
                WorkerMsg::VideoExportProgress(p) => {
                    self.state.video.export_progress = Some(p.clamp(0.0, 1.0));
                }
                WorkerMsg::VideoExportDone { output, summary } => {
                    self.busy_video_export = false;
                    self.state.video.exporting = false;
                    self.state.video.export_progress = None;
                    self.state.mark_project_saved();
                    let ps = output.display().to_string();
                    let frames = summary.frames_rendered.to_string();
                    let seconds = format!("{:.1}", summary.duration_secs);
                    self.state.status_message = self.state.tr_fmt(
                        "video.export_done",
                        &[("path", &ps), ("frames", &frames), ("seconds", &seconds)],
                    );
                    self.state.error_message = None;
                }
                WorkerMsg::VideoExportFailed { error, cancelled } => {
                    self.busy_video_export = false;
                    self.state.video.exporting = false;
                    self.state.video.export_progress = None;
                    if cancelled {
                        self.state.status_message =
                            self.state.tr("video.export_cancelled").to_string();
                    } else {
                        self.state.error_message = Some(self.state.tr_fmt(
                            "video.export_failed",
                            &[("error", &error)],
                        ));
                    }
                }
                WorkerMsg::Error(err) => {
                    self.busy_export = false;
                    self.state.export_progress = None;
                    self.state.updater_busy = false;
                    self.state.preview_rendering = false;
                    self.state.reference_match_busy = false;
                    self.state.error_message = Some(err);
                }
            }
        }
    }

    fn show_top_bar_contents(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, theme_cfg: &StudioThemeConfig) {
        let lang = self.state.lang();
        let avail_w = ui.available_width().max(240.0);
        let has_media = self.loaded_image.is_some() || self.state.video.info.is_some();

        let paint_left = |app: &mut Self, ui: &mut egui::Ui| {
            ui.label(
                RichText::new(ASCII_LOGO_COMPACT)
                    .monospace()
                    .strong()
                    .size(11.8)
                    .color(theme_cfg.c_accent()),
            );
            ui.label(
                RichText::new("Laterna Magica")
                    .strong()
                    .size(13.2)
                    .color(theme_cfg.c_text()),
            );
            if icon_button(ui, theme_cfg, "+", false, true, tr(lang, "app.open_media_tip")).clicked() {
                app.pick_media_file(ctx);
            }
            let undo_cnt = app.state.undo_count().to_string();
            let tip_undo = tr_fmt(lang, "app.undo_tip", &[("count", &undo_cnt)]);
            if icon_button(ui, theme_cfg, "↶", false, app.state.can_undo(), &tip_undo).clicked() {
                app.state.undo();
            }
            let redo_cnt = app.state.redo_count().to_string();
            let tip_redo = tr_fmt(lang, "app.redo_tip", &[("count", &redo_cnt)]);
            if icon_button(ui, theme_cfg, "↷", false, app.state.can_redo(), &tip_redo).clicked() {
                app.state.redo();
            }
            if icon_button(ui, theme_cfg, "⟲", false, has_media, tr(lang, "app.rotate_ccw_tip")).clicked() {
                app.state.rotate_90_ccw();
            }
            if icon_button(ui, theme_cfg, "⟳", false, has_media, tr(lang, "app.rotate_cw_tip")).clicked() {
                app.state.rotate_90_cw();
            }
            if icon_button(ui, theme_cfg, "⌗", app.state.crop_mode, has_media, tr(lang, "crop.enter_mode")).clicked() {
                if app.state.crop_mode {
                    app.state.cancel_crop_mode();
                } else {
                    app.state.enter_crop_mode();
                }
            }
            let split_active = app.state.compare_mode == CompareMode::Split;
            if icon_button(ui, theme_cfg, "◧", split_active, has_media, tr(lang, "app.split_tip")).clicked() {
                app.state.compare_mode = if split_active { CompareMode::Off } else { CompareMode::Split };
            }
        };

        let paint_tabs = |app: &mut Self, ui: &mut egui::Ui| {
            for &view in WorkspaceView::ALL {
                let active = app.state.workspace_view == view;
                if top_workspace_tab(ui, theme_cfg, view.label_for(lang), active).clicked() {
                    app.state.set_workspace_view(view);
                }
            }
        };

        let paint_right = |app: &mut Self, ui: &mut egui::Ui| {
            let batch_cnt = app.state.batch_selected_count();
            if batch_cnt > 0 {
                let cnt_s = batch_cnt.to_string();
                let lbl = tr_fmt(lang, "topbar.sync_count", &[("count", &cnt_s)]);
                if accent_button(ui, theme_cfg, &lbl, true).clicked() {
                    app.state.sync_active_look_to_batch_selected();
                }
            } else {
                let video_mode = app.state.media_mode == MediaMode::Video;
                let export_enabled = if video_mode {
                    app.state.video.path.is_some() && !app.state.video.exporting
                } else {
                    app.loaded_image.is_some() && !app.busy_export
                };
                if accent_button(ui, theme_cfg, tr(lang, "topbar.export_btn"), export_enabled).clicked() {
                    if video_mode {
                        app.state.video.show_export_dialog = true;
                    } else {
                        app.state.show_export_dialog = true;
                    }
                }
            }
            if let Some(badge) = match &app.state.app_update_phase {
                AppUpdatePhase::Available => app
                    .state
                    .app_update_release
                    .as_ref()
                    .map(|r| tr_fmt(lang, "app.update_badge_avail", &[("ver", &r.version)])),
                AppUpdatePhase::Downloading(p) => {
                    let pct = ((p.clamp(0.0, 1.0) * 100.0).round() as u32).to_string();
                    Some(tr_fmt(lang, "app.update_badge_dl", &[("pct", &pct)]))
                }
                AppUpdatePhase::ReadyToInstall => app
                    .state
                    .app_update_staged
                    .as_ref()
                    .map(|s| tr_fmt(lang, "app.update_badge_ready", &[("ver", &s.version)])),
                _ => None,
            } {
                let highlight = matches!(
                    app.state.app_update_phase,
                    AppUpdatePhase::ReadyToInstall | AppUpdatePhase::Available
                );
                if pill_button(ui, theme_cfg, &badge, highlight)
                    .on_hover_text(tr(lang, "app.update_badge_tip"))
                    .clicked()
                {
                    app.state.show_app_update_dialog = true;
                }
            }
            if icon_button(
                ui,
                theme_cfg,
                "⚙",
                app.state.show_setup_dialog,
                true,
                tr(lang, "setup.modal_title"),
            )
            .clicked()
            {
                app.state.show_setup_dialog = !app.state.show_setup_dialog;
            }
            if icon_button(ui, theme_cfg, "?", app.state.show_about_dialog, true, tr(lang, "app.about_tip"))
                .clicked()
            {
                app.state.show_about_dialog = true;
            }
        };

        if avail_w >= 1040.0 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 0.0);
                paint_left(self, ui);
                let rem = ui.available_width();
                let tabs_est = 390.0_f32;
                let side_gap = ((rem - tabs_est) * 0.35).max(8.0);
                ui.add_space(side_gap);
                paint_tabs(self, ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 0.0);
                    paint_right(self, ui);
                });
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                paint_left(self, ui);
                paint_tabs(self, ui);
                paint_right(self, ui);
            });
        }
    }

    fn show_status_bar_contents(&mut self, ui: &mut egui::Ui, theme_cfg: &StudioThemeConfig) {
        let lang = self.state.lang();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let video_mode = self.state.media_mode == MediaMode::Video;
            if video_mode {
                if self.playback.playing {
                    ui.label(
                        RichText::new(tr(lang, "video.playback_hint"))
                            .small()
                            .strong()
                            .color(theme_cfg.c_accent()),
                    );
                } else if let Some(ms) = self.state.video.last_preview_ms {
                    let backend = self
                        .state
                        .video
                        .last_preview_backend
                        .clone()
                        .unwrap_or_default();
                    ui.label(
                        RichText::new(format!("{backend} · {ms} ms"))
                            .small()
                            .monospace()
                            .color(theme_cfg.c_muted()),
                    );
                }
                if let Some(info) = &self.state.video.info {
                    let (rw, rh) = self
                        .state
                        .recipe
                        .rotation
                        .rotated_dimensions(info.width, info.height);
                    ui.separator();
                    ui.label(
                        RichText::new(format!("{rw}×{rh} px"))
                            .small()
                            .monospace()
                            .color(theme_cfg.c_muted()),
                    );
                }
            } else {
                ui.label(
                    RichText::new(tr(lang, "app.full_res_badge"))
                        .small()
                        .strong()
                        .color(theme_cfg.c_accent()),
                );
                if let Some(ms) = self.state.last_render_ms {
                    ui.separator();
                    ui.label(
                        RichText::new(format!("{} · {ms} ms", self.state.last_backend))
                            .small()
                            .monospace()
                            .color(theme_cfg.c_muted()),
                    );
                }
                if let Some((w, h)) = self.state.image_dims {
                    let (rw, rh) = self.state.recipe.rotation.rotated_dimensions(w, h);
                    ui.separator();
                    ui.label(
                        RichText::new(format!("{rw}×{rh} px"))
                            .small()
                            .monospace()
                            .color(theme_cfg.c_muted()),
                    );
                }
            }
            if self.busy_export {
                if ui.small_button(tr(lang, "app.cancel")).clicked() {
                    self.cancel_export.store(true, Ordering::Relaxed);
                    self.state.status_message = tr(lang, "status.cancel_requested").to_string();
                }
                if let Some(p) = self.state.export_progress {
                    ui.add(
                        egui::ProgressBar::new(p)
                            .desired_width(110.0)
                            .show_percentage(),
                    );
                }
            }
            if self.busy_video_export {
                if ui.small_button(tr(lang, "app.cancel")).clicked() {
                    self.cancel_video_export.store(true, Ordering::Relaxed);
                    self.state.status_message =
                        tr(lang, "status.cancel_requested").to_string();
                }
                if let Some(p) = self.state.video.export_progress {
                    ui.add(
                        egui::ProgressBar::new(p)
                            .desired_width(110.0)
                            .show_percentage(),
                    );
                }
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(err) = &self.state.error_message {
                    let err_txt = tr_fmt(lang, "app.error_prefix", &[("error", err)]);
                    ui.add(
                        egui::Label::new(
                            RichText::new(err_txt)
                                .small()
                                .color(Color32::from_rgb(245, 110, 110)),
                        )
                        .truncate(),
                    )
                    .on_hover_text(err);
                } else {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&self.state.status_message)
                                .small()
                                .color(theme_cfg.c_muted()),
                        )
                        .truncate(),
                    );
                }
            });
        });
    }

    fn handle_panel_action(&mut self, action: PanelAction, ctx: &egui::Context) {
        let lang = self.state.lang();
        match action {
            PanelAction::None => {}
            PanelAction::ImportLutDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(tr(lang, "dialog.filter_lumix_lut"), &["cube", "vlt"])
                    .pick_file()
                {
                    self.handle_file_path(&path, ctx);
                }
            }
            PanelAction::ImportPresetBundleDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(tr(lang, "dialog.filter_preset_bundle"), &["zip", "json"])
                    .pick_file()
                {
                    self.handle_file_path(&path, ctx);
                }
            }
            PanelAction::ExportPresetBundleDialog => {
                let default_name = format!(
                    "{}.sfpreset.zip",
                    sanitize_lumix_filename(&self.state.recipe.name)
                );
                if let Some(out) = rfd::FileDialog::new()
                    .set_file_name(&default_name)
                    .add_filter(tr(lang, "dialog.filter_preset_bundle_zip"), &["zip"])
                    .save_file()
                {
                    match self.state.store.export_preset_bundle(&self.state.recipe, &out) {
                        Ok(()) => {
                            let ps = out.display().to_string();
                            self.state.mark_project_saved();
                            self.state.status_message =
                                self.state.tr_fmt("status.bundle_saved", &[("path", &ps)]);
                        }
                        Err(e) => {
                            self.state.error_message = Some(format!("{e:#}"));
                        }
                    }
                }
            }
            PanelAction::OpenS9LutExportDialog => {
                self.state.show_s9_lut_dialog = true;
            }
            PanelAction::ImportSpektrafilmJsonDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(tr(lang, "dialog.filter_spektra_profile"), &["json"])
                    .pick_file()
                {
                    let overlay = self.state.store.spektrafilm_overlay_dir();
                    match import_profile_json(&path, &overlay) {
                        Ok(summary) => {
                            self.reload_profile_catalogs();
                            self.state.updater_status = Some(self.state.tr_fmt(
                                "status.profile_imported",
                                &[("name", &summary.display_name)],
                            ));
                            self.state.status_message = self.state.tr_fmt(
                                "status.profile_active",
                                &[("name", &summary.display_name)],
                            );
                            self.state.mark_dirty();
                        }
                        Err(e) => {
                            self.state.error_message = Some(format!("{e:#}"));
                        }
                    }
                }
            }
            PanelAction::ImportSpektrafilmZipDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(tr(lang, "dialog.filter_spektra_archive"), &["zip"])
                    .pick_file()
                {
                    let overlay = self.state.store.spektrafilm_overlay_dir();
                    match import_spektrafilm_archive(&path, &overlay, None) {
                        Ok(rep) => {
                            self.reload_profile_catalogs();
                            let p_cnt = rep.profiles_imported.to_string();
                            let a_cnt = rep.assets_imported.to_string();
                            let msg = self.state.tr_fmt(
                                "status.archive_imported",
                                &[
                                    ("profiles", &p_cnt),
                                    ("assets", &a_cnt),
                                    ("source", &rep.source_label),
                                ],
                            );
                            self.state.updater_status = Some(msg.clone());
                            self.state.status_message = msg;
                            self.state.mark_dirty();
                        }
                        Err(e) => {
                            self.state.error_message = Some(format!("{e:#}"));
                        }
                    }
                }
            }
            PanelAction::ImportSpektrafilmDirDialog => {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    let overlay = self.state.store.spektrafilm_overlay_dir();
                    match import_spektrafilm_directory(&dir, &overlay) {
                        Ok(rep) => {
                            self.reload_profile_catalogs();
                            let p_cnt = rep.profiles_imported.to_string();
                            let a_cnt = rep.assets_imported.to_string();
                            let msg = self.state.tr_fmt(
                                "status.folder_imported",
                                &[("profiles", &p_cnt), ("assets", &a_cnt)],
                            );
                            self.state.updater_status = Some(msg.clone());
                            self.state.status_message = msg;
                            self.state.mark_dirty();
                        }
                        Err(e) => {
                            self.state.error_message = Some(format!("{e:#}"));
                        }
                    }
                }
            }
            PanelAction::CheckGithubRelease => {
                self.spawn_github_check(ctx.clone());
            }
            PanelAction::InstallGithubRelease => {
                self.spawn_github_install(ctx.clone());
            }
            PanelAction::RollbackSpektrafilmOverlay => {
                let overlay = self.state.store.spektrafilm_overlay_dir();
                match rollback_overlay(&overlay) {
                    Ok(()) => {
                        self.reload_profile_catalogs();
                        self.state.updater_status = Some(self.state.tr("status.overlay_rollback").into());
                        self.state.mark_dirty();
                    }
                    Err(e) => self.state.error_message = Some(format!("{e:#}")),
                }
            }
            PanelAction::ResetSpektrafilmOverlay => {
                let overlay = self.state.store.spektrafilm_overlay_dir();
                match reset_overlay(&overlay) {
                    Ok(()) => {
                        self.reload_profile_catalogs();
                        self.state.updater_status = Some(self.state.tr("status.overlay_reset").into());
                        self.state.mark_dirty();
                    }
                    Err(e) => self.state.error_message = Some(format!("{e:#}")),
                }
            }
            PanelAction::CheckAppUpdate => {
                self.spawn_app_update_check(ctx.clone(), true);
            }
            PanelAction::DownloadAppUpdate => {
                self.spawn_app_update_download(ctx.clone());
            }
            PanelAction::CancelAppUpdateDownload => {
                self.cancel_app_update.store(true, Ordering::Relaxed);
            }
            PanelAction::ApplyAppUpdateAndRestart => {
                self.apply_app_update_and_restart(ctx);
            }
            PanelAction::OpenAppReleaseInBrowser => {
                self.open_app_release_in_browser();
            }
            PanelAction::LoadDepthMapDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(tr(lang, "dialog.filter_depth_map"), &["png", "jpg", "jpeg", "tif", "tiff"])
                    .pick_file()
                {
                    match DepthMapBuf::from_image_file(&path) {
                        Ok(dm) => {
                            let name = path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string();
                            self.depth_map = Some((path, Arc::new(dm)));
                            self.state.depth_map_name = Some(name.clone());
                            self.state.recipe.vintage_bokeh.depth_source = DepthSource::ExternalMap;
                            self.state.recipe.vintage_bokeh.active = true;
                            self.state.status_message =
                                self.state.tr_fmt("status.depth_loaded", &[("name", &name)]);
                            self.state.mark_dirty();
                        }
                        Err(e) => {
                            let es = format!("{e:#}");
                            self.state.error_message =
                                Some(self.state.tr_fmt("status.err_depth_load", &[("error", &es)]));
                        }
                    }
                }
            }
            PanelAction::ClearDepthMap => {
                self.depth_map = None;
                self.state.depth_map_name = None;
                self.state.recipe.vintage_bokeh.depth_source = DepthSource::RadialZone;
                self.state.status_message = self.state.tr("status.depth_cleared").into();
                self.state.mark_dirty();
            }
            PanelAction::LoadReferenceImageDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        tr(lang, "dialog.filter_photos_raw"),
                        &[
                            "jpg", "jpeg", "png", "tif", "tiff", "rw2", "dng", "arw",
                            "cr2", "cr3", "nef", "orf",
                        ],
                    )
                    .pick_file()
                {
                    self.spawn_reference_match(path, ctx.clone());
                }
            }
            PanelAction::RerunReferenceMatch => {
                if let Some(path) = self.state.reference_image_path.clone() {
                    self.spawn_reference_match(path, ctx.clone());
                }
            }
            PanelAction::SaveMatchPreset => {
                if let Err(e) = self.state.save_current_preset() {
                    self.state.error_message = Some(format!("{e:#}"));
                }
            }
            PanelAction::LoadSecondExposureDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        tr(lang, "dialog.filter_photos_raw"),
                        &[
                            "jpg", "jpeg", "png", "tif", "tiff", "rw2", "dng", "arw",
                            "cr2", "cr3", "nef", "orf",
                        ],
                    )
                    .pick_file()
                {
                    self.spawn_load_second_exposure(path, ctx.clone());
                }
            }
            PanelAction::ClearSecondExposure => {
                self.second_exposure_loaded = None;
                self.second_exposure_preview = None;
                self.state.second_exposure_path = None;
                self.state.second_exposure_dims = None;
                self.state.second_exposure_thumb_tex = None;
                self.state.recipe.double_exposure.active = false;
                self.state.mark_dirty();
            }
            PanelAction::OpenVideoDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        tr(lang, "dialog.filter_video"),
                        &["mp4", "mov", "mkv", "webm", "m4v", "avi"],
                    )
                    .pick_file()
                {
                    self.open_video(path, ctx);
                }
            }
            PanelAction::OpenVideoExportDialog => {
                if self.state.video.path.is_some() && !self.state.video.exporting {
                    self.state.video.show_export_dialog = true;
                }
            }
            PanelAction::SwitchToPhotoMode => {
                self.stop_playback(false);
                self.state.media_mode = MediaMode::Photo;
            }
            PanelAction::SwitchToVideoMode => {
                if self.state.video.path.is_some() {
                    self.state.media_mode = MediaMode::Video;
                    self.state.video.preview_dirty = true;
                    self.state.video.force_preview = true;
                }
            }
        }
    }
}

impl eframe::App for SpektrafilmStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker(ctx);

        // Keep `original_tex` aligned with Stage-0 rotation for Split-Wipe & Spacebar-Hold Original.
        if self.original_tex_rotation != self.state.recipe.rotation {
            if let Some(preview_in) = self.preview_input.as_ref() {
                let rotated =
                    spektrafilm_studio::rotate_image(preview_in, self.state.recipe.rotation);
                let display = imagebuf_to_egui_color_image(&rotated);
                if let Some(tex) = &mut self.original_tex {
                    tex.set(display, TextureOptions::LINEAR);
                } else {
                    self.original_tex = Some(ctx.load_texture(
                        "original_preview",
                        display,
                        TextureOptions::LINEAR,
                    ));
                }
                self.original_tex_rotation = self.state.recipe.rotation;
            }
        }

        // Guard window close against unsaved edits or running exports.
        if ctx.input(|i| i.viewport().close_requested())
            && !self.state.allow_close_now
            && (self.busy_export || self.busy_video_export || self.state.has_unsaved_changes())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.state.show_close_confirm_dialog = true;
        }

        if self.state.theme_dirty {
            theme::apply_studio_theme(ctx, &self.state.theme);
            let _ = self.state.theme.save(&self.state.store.ui_theme_path());
            self.state.theme_dirty = false;
        }

        // Handle Drag & Drop anywhere on the window (multi-file & folder expansion)
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            let mut expanded: Vec<PathBuf> = Vec::new();
            for p in dropped {
                if p.is_dir() {
                    if let Ok(rd) = std::fs::read_dir(&p) {
                        let mut dir_paths: Vec<PathBuf> = rd
                            .flatten()
                            .map(|e| e.path())
                            .filter(|c| c.is_file())
                            .collect();
                        dir_paths.sort();
                        expanded.extend(dir_paths);
                    }
                } else {
                    expanded.push(p);
                }
            }
            let mut opened_media = self.state.active_session_id.is_some();
            for p in expanded.into_iter().take(200) {
                let kind = classify_dropped_file(&p);
                match kind {
                    DroppedFileKind::Image | DroppedFileKind::Video => {
                        let media_mode = if kind == DroppedFileKind::Video {
                            MediaMode::Video
                        } else {
                            MediaMode::Photo
                        };
                        if !opened_media {
                            self.handle_file_path(&p, ctx);
                            opened_media = true;
                        } else {
                            let sid = self.state.register_or_activate_session(
                                p.clone(),
                                media_mode,
                                false,
                            );
                            self.enqueue_strip_thumb(sid, p, media_mode, ctx);
                        }
                    }
                    _ => self.handle_file_path(&p, ctx),
                }
            }
        }

        // Global keyboard shortcuts (ignored while typing in text fields).
        if !ctx.wants_keyboard_input() {
            let video_mode = self.state.media_mode == MediaMode::Video;
            let has_media = self.loaded_image.is_some() || self.state.video.info.is_some();
            let (
                do_undo,
                do_redo,
                do_rot_cw,
                do_rot_ccw,
                open_file,
                export_file,
                toggle_crop,
                apply_crop,
                escape_key,
                space,
                left,
                right,
                set_in,
                set_out,
            ) = ctx.input(|i| {
                let cmd = i.modifiers.command || i.modifiers.ctrl;
                (
                    cmd && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                    cmd
                        && (i.key_pressed(egui::Key::Y)
                            || (i.modifiers.shift && i.key_pressed(egui::Key::Z))),
                    has_media && cmd && !i.modifiers.shift && i.key_pressed(egui::Key::R),
                    has_media
                        && cmd
                        && (i.key_pressed(egui::Key::L)
                            || (i.modifiers.shift && i.key_pressed(egui::Key::R))),
                    cmd && i.key_pressed(egui::Key::O),
                    cmd && i.key_pressed(egui::Key::E),
                    has_media && !cmd && i.key_pressed(egui::Key::C),
                    self.state.crop_mode && i.key_pressed(egui::Key::Enter),
                    i.key_pressed(egui::Key::Escape),
                    video_mode && i.key_pressed(egui::Key::Space),
                    !cmd && i.key_pressed(egui::Key::ArrowLeft),
                    !cmd && i.key_pressed(egui::Key::ArrowRight),
                    video_mode && !cmd && i.key_pressed(egui::Key::I),
                    video_mode && !cmd && i.key_pressed(egui::Key::O),
                )
            });
            if open_file {
                self.pick_media_file(ctx);
            }
            if toggle_crop {
                if self.state.crop_mode {
                    self.state.cancel_crop_mode();
                } else {
                    self.state.enter_crop_mode();
                }
            }
            if apply_crop {
                self.state.apply_crop_draft();
            }
            if escape_key {
                if self.state.crop_mode {
                    self.state.cancel_crop_mode();
                } else if self.state.show_setup_dialog {
                    self.state.show_setup_dialog = false;
                }
            }
            if do_rot_cw {
                self.state.rotate_90_cw();
            } else if do_rot_ccw {
                self.state.rotate_90_ccw();
            }
            if export_file {
                if video_mode {
                    if self.state.video.info.is_some() && !self.state.video.exporting {
                        self.state.video.show_export_dialog = true;
                    }
                } else if self.loaded_image.is_some() && !self.busy_export {
                    self.state.show_export_dialog = true;
                }
            }
            if space {
                self.toggle_playback(ctx);
            }
            if left {
                if video_mode {
                    self.step_frame(-1);
                } else if let Some(pos) = self
                    .state
                    .sessions
                    .iter()
                    .position(|s| Some(s.id) == self.state.active_session_id)
                {
                    if pos > 0 {
                        let prev_id = self.state.sessions[pos - 1].id;
                        self.activate_session_with_reload(prev_id, ctx);
                    }
                }
            }
            if right {
                if video_mode {
                    self.step_frame(1);
                } else if let Some(pos) = self
                    .state
                    .sessions
                    .iter()
                    .position(|s| Some(s.id) == self.state.active_session_id)
                {
                    if pos + 1 < self.state.sessions.len() {
                        let next_id = self.state.sessions[pos + 1].id;
                        self.activate_session_with_reload(next_id, ctx);
                    }
                }
            }
            if set_in {
                self.set_trim_in_here();
            }
            if set_out {
                self.set_trim_out_here();
            }
            if do_undo {
                self.state.undo();
            } else if do_redo {
                self.state.redo();
            }
        }

        let theme_cfg = self.state.theme.clone();
        let screen_rect = ctx.screen_rect();
        let win_w = screen_rect.width().max(320.0);
        let win_h = screen_rect.height().max(240.0);
        let panel_min = 260.0_f32.min((win_w * 0.45).max(200.0));
        let panel_max = (win_w * 0.46).clamp(panel_min, 480.0);
        let panel_default = self.state.theme.sidebar_width.clamp(panel_min, panel_max);
        let glass_r = CornerRadius::same(theme_cfg.corner_radius.saturating_add(2));
        let top_bar_est_h = if win_w < 1040.0 { 76.0 } else { 44.0 };
        let bot_bar_h = 26.0_f32;
        let show_right = matches!(
            self.state.workspace_view,
            WorkspaceView::Develop | WorkspaceView::Match | WorkspaceView::Double
        );
        let show_strip = self.state.show_filmstrip && win_h >= 420.0;
        let strip_h = if show_strip { FILMSTRIP_HEIGHT + 8.0 } else { 0.0 };
        let right_inset = if show_right { panel_default + 16.0 } else { 8.0 };
        let bottom_inset = bot_bar_h
            + strip_h
            + if self.state.media_mode == MediaMode::Video && show_right {
                self.video_transport_height + 16.0
            } else {
                12.0
            };

        // 1. Layer 01 + Central Workspace (`Catalog` / `Develop|Match|Double` / `Export`)
        let mut catalog_action = CatalogAction::None;
        let mut ws_export_action = DialogAction::None;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| match self.state.workspace_view {
                WorkspaceView::Catalog => {
                    glass::paint_ambient_background(
                        ui.painter(),
                        screen_rect,
                        &self.backdrop,
                        &theme_cfg,
                    );
                    let inset_top = top_bar_est_h + 14.0;
                    let inset_bot = bot_bar_h + strip_h + 12.0;
                    let avail = ui.available_rect_before_wrap();
                    let sub = egui::Rect::from_min_max(
                        Pos2::new(avail.left(), avail.top() + inset_top),
                        Pos2::new(avail.right(), (avail.bottom() - inset_bot).max(avail.top() + inset_top + 80.0)),
                    );
                    ui.allocate_ui_at_rect(sub, |ui| {
                        catalog_action = catalog_view::show_catalog_view(ui, &mut self.state, &self.backdrop);
                    });
                    self.backdrop.img_rect = None;
                }
                WorkspaceView::Export => {
                    glass::paint_ambient_background(
                        ui.painter(),
                        screen_rect,
                        &self.backdrop,
                        &theme_cfg,
                    );
                    let inset_top = top_bar_est_h + 14.0;
                    let inset_bot = bot_bar_h + strip_h + 12.0;
                    let avail = ui.available_rect_before_wrap();
                    let sub = egui::Rect::from_min_max(
                        Pos2::new(avail.left(), avail.top() + inset_top),
                        Pos2::new(avail.right(), (avail.bottom() - inset_bot).max(avail.top() + inset_top + 80.0)),
                    );
                    ui.allocate_ui_at_rect(sub, |ui| {
                        ws_export_action = export_dialog::show_export_workspace(
                            ui,
                            &mut self.state,
                            &self.backdrop,
                            self.busy_export,
                        );
                    });
                    self.backdrop.img_rect = None;
                }
                WorkspaceView::Develop | WorkspaceView::Match | WorkspaceView::Double => {
                    let video_mode = self.state.media_mode == MediaMode::Video;
                    let img_r = canvas::show_canvas(
                        ui,
                        &mut self.state,
                        if video_mode {
                            self.video_tex.as_ref()
                        } else {
                            self.processed_tex.as_ref()
                        },
                        if video_mode {
                            None
                        } else {
                            self.original_tex.as_ref()
                        },
                        if video_mode {
                            None
                        } else {
                            self.depth_map.as_ref().map(|(_, dm)| dm.as_ref())
                        },
                        &self.backdrop,
                        [8.0, top_bar_est_h + 12.0, right_inset, bottom_inset],
                    );
                    self.backdrop.img_rect = img_r;
                }
            });

        // Handle Catalog actions
        match catalog_action {
            CatalogAction::None => {}
            CatalogAction::AddFiles => self.pick_media_file(ctx),
            CatalogAction::AddFolder => self.pick_media_folder(ctx),
            CatalogAction::OpenSession(sid) => {
                self.activate_session_with_reload(sid, ctx);
                self.state.set_workspace_view(WorkspaceView::Develop);
            }
            CatalogAction::SyncLookToSelected => {
                self.state.sync_active_look_to_batch_selected();
            }
            CatalogAction::ExportSelectedBatch => {
                self.spawn_selected_batch_export(ctx.clone());
            }
            CatalogAction::LoadPreset(id) => {
                if let Err(e) = self.state.load_preset_by_id(&id) {
                    self.state.error_message = Some(format!("{e:#}"));
                } else {
                    self.state.set_workspace_view(WorkspaceView::Develop);
                }
            }
        }

        // 2. Layer 02: Floating frosted Top Bar
        let top_area = egui::Area::new(egui::Id::new("glass_top_bar"))
            .fixed_pos(Pos2::new(8.0, 8.0))
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let bar_w = (win_w - 16.0).max(200.0);
                let h = if win_w < 1040.0 { 66.0 } else { 38.0 };
                let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, h), egui::Sense::hover());
                glass::paint_frosted_panel(ui.painter(), rect, glass_r, &self.backdrop, &theme_cfg);
                ui.allocate_ui_at_rect(rect.shrink2(Vec2::new(10.0, 4.0)), |ui| {
                    self.show_top_bar_contents(ui, ctx, &theme_cfg);
                });
            });
        let actual_top_bottom = top_area.response.rect.bottom();

        // 3. Layer 02: Floating frosted slim bottom status bar
        let bot_y = (win_h - bot_bar_h - 6.0).max(actual_top_bottom + 8.0);
        egui::Area::new(egui::Id::new("glass_status_bar"))
            .fixed_pos(Pos2::new(8.0, bot_y))
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let bar_w = (win_w - 16.0).max(200.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, bot_bar_h), egui::Sense::hover());
                glass::paint_frosted_panel(
                    ui.painter(),
                    rect,
                    CornerRadius::same(theme_cfg.corner_radius),
                    &self.backdrop,
                    &theme_cfg,
                );
                ui.allocate_ui_at_rect(rect.shrink2(Vec2::new(10.0, 3.0)), |ui| {
                    self.show_status_bar_contents(ui, &theme_cfg);
                });
            });

        // 4. Layer 02: Bottom Lightroom-style frosted Batch Filmstrip
        let strip_top = if show_strip {
            let sy = (bot_y - FILMSTRIP_HEIGHT - 6.0).max(actual_top_bottom + 8.0);
            let mut strip_action = FilmstripAction::None;
            let strip_w = if show_right {
                (win_w - panel_default - 24.0).max(200.0)
            } else {
                (win_w - 16.0).max(200.0)
            };
            egui::Area::new(egui::Id::new("glass_bottom_filmstrip"))
                .fixed_pos(Pos2::new(8.0, sy))
                .order(egui::Order::Middle)
                .show(ctx, |ui| {
                    ui.set_width(strip_w);
                    ui.set_max_width(strip_w);
                    strip_action = filmstrip::show_filmstrip(ui, &mut self.state, &self.backdrop);
                });
            match strip_action {
                FilmstripAction::None => {}
                FilmstripAction::OpenAddFiles => self.pick_media_file(ctx),
                FilmstripAction::ActivateSession(sid) => self.activate_session_with_reload(sid, ctx),
                FilmstripAction::CloseSession(sid) => {
                    let (was_active, next_id) = self.state.remove_session(sid);
                    self.photo_lru.retain(|(id, _, _, _)| *id != sid);
                    if was_active {
                        if let Some(nid) = next_id {
                            self.activate_session_with_reload(nid, ctx);
                        } else {
                            self.loaded_image = None;
                            self.preview_input = None;
                            self.original_tex = None;
                            self.processed_tex = None;
                            self.histogram = None;
                            self.backdrop.ambient_tex = None;
                            self.backdrop.canvas_blur_tex = None;
                        }
                    }
                }
                FilmstripAction::SyncLookToSelected => {
                    self.state.sync_active_look_to_batch_selected();
                }
                FilmstripAction::ClearBatchSelection => {
                    self.state.clear_batch_selection();
                }
                FilmstripAction::ExportSelectedBatch => {
                    self.spawn_selected_batch_export(ctx.clone());
                }
            }
            sy
        } else {
            bot_y
        };

        // 5. Layer 02: Floating frosted video transport bar (only in Video mode)
        if self.state.media_mode == MediaMode::Video && show_right {
            let transport_w = (win_w - panel_default - 24.0).max(200.0);
            let transport_y =
                (strip_top - self.video_transport_height - 8.0).max(actual_top_bottom + 8.0);
            let mut t_action = VideoTransportAction::None;
            let resp = egui::Area::new(egui::Id::new("glass_video_transport"))
                .fixed_pos(Pos2::new(8.0, transport_y))
                .order(egui::Order::Middle)
                .show(ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(transport_w, self.video_transport_height),
                        egui::Sense::hover(),
                    );
                    glass::paint_frosted_panel(ui.painter(), rect, glass_r, &self.backdrop, &theme_cfg);
                    ui.allocate_ui_at_rect(rect.shrink2(Vec2::new(10.0, 6.0)), |ui| {
                        t_action = video_transport::show_transport_bar(
                            ui,
                            &self.state,
                            self.playback.playing,
                            &mut self.playback.loop_enabled,
                        );
                    });
                });
            self.video_transport_height = resp.response.rect.height().clamp(54.0, 140.0);
            self.handle_video_transport_action(t_action, ctx);
        }

        // 6. Layer 02: Floating frosted Right Bar (pinned RGB Histogram + 9 color-coded accordions)
        if show_right {
            let insp_top = actual_top_bottom + 8.0;
            let insp_h = (bot_y - insp_top - 6.0).max(120.0);
            let insp_w = panel_default;
            let insp_x = (win_w - insp_w - 8.0).max(8.0);
            let mut panel_action = PanelAction::None;
            let active_hist = if self.state.media_mode == MediaMode::Video {
                self.video_histogram.as_ref()
            } else {
                self.histogram.as_ref()
            };

            egui::Area::new(egui::Id::new("glass_inspector"))
                .fixed_pos(Pos2::new(insp_x, insp_top))
                .order(egui::Order::Middle)
                .show(ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(insp_w, insp_h),
                        egui::Sense::hover(),
                    );
                    glass::paint_frosted_panel(ui.painter(), rect, glass_r, &self.backdrop, &theme_cfg);
                    ui.allocate_ui_at_rect(rect.shrink2(Vec2::new(10.0, 10.0)), |ui| {
                        let inner_w = (insp_w - 22.0).max(180.0);
                        ui.set_max_width(inner_w);
                        ui.set_width(inner_w);
                        panel_action =
                            panels::show_right_panel(ui, &mut self.state, active_hist);
                    });
                });
            self.handle_panel_action(panel_action, ctx);
        }

        // 7. Frosted Setup & Updates modal dialog
        let setup_action = export_dialog::show_setup_modal(ctx, &mut self.state);
        self.handle_panel_action(setup_action, ctx);

        // Modal dialogs (also dispatch actions returned by the Export workspace view)
        let dlg_action = match ws_export_action {
            DialogAction::None => export_dialog::show_dialogs(ctx, &mut self.state, self.busy_export),
            other => {
                let _ = export_dialog::show_dialogs(ctx, &mut self.state, self.busy_export);
                other
            }
        };
        match dlg_action {
            DialogAction::None => {}
            DialogAction::StartFullExport => {
                let ext = self.state.recipe.export.format.extension();
                let stem = self
                    .state
                    .current_image_path
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .and_then(|s| s.to_str())
                    .unwrap_or("analog_photo");
                let default_name = format!("{stem}_analog.{ext}");
                if let Some(out) = rfd::FileDialog::new()
                    .set_file_name(&default_name)
                    .save_file()
                {
                    self.state.show_export_dialog = false;
                    self.spawn_full_export(out, ctx.clone());
                }
            }
            DialogAction::StartBatchExport => {
                self.state.show_batch_dialog = false;
                self.spawn_batch_export(ctx.clone());
            }
            DialogAction::StartS9LutExport => {
                let fname = format!("{}.cube", sanitize_lumix_filename(&self.state.recipe.name));
                if let Some(out) = rfd::FileDialog::new()
                    .set_file_name(&fname)
                    .add_filter("Lumix .cube LUT", &["cube"])
                    .save_file()
                {
                    self.state.show_s9_lut_dialog = false;
                    self.spawn_s9_lut_export(out, ctx.clone());
                }
            }
            DialogAction::StartVideoExport => {
                if let Some(input) = self.state.video.path.clone() {
                    let stem = input
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("clip");
                    let ext = if self.state.video.codec == "prores_ks" {
                        "mov"
                    } else {
                        "mp4"
                    };
                    let default_name = format!("{stem}_analog.{ext}");
                    let default_dir = default_video_export_dir();
                    if let Some(out) = rfd::FileDialog::new()
                        .set_directory(&default_dir)
                        .set_file_name(&default_name)
                        .add_filter(tr(self.state.lang(), "dialog.filter_video_output"), &[ext])
                        .save_file()
                    {
                        if let Some(out) = resolve_writable_export_target(out, self.state.lang()) {
                            if out.exists() {
                                self.state.video.overwrite = true;
                            }
                            self.state.video.show_export_dialog = false;
                            self.spawn_video_export(out, ctx.clone());
                        }
                    }
                }
            }
            DialogAction::SavePresetAndClose => match self.state.save_current_preset() {
                Ok(()) => {
                    self.stop_playback(false);
                    self.state.allow_close_now = true;
                    self.state.show_close_confirm_dialog = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => {
                    self.state.error_message = Some(format!("{e:#}"));
                }
            },
            DialogAction::DiscardAndClose => {
                self.cancel_export.store(true, Ordering::Relaxed);
                self.cancel_video_export.store(true, Ordering::Relaxed);
                self.stop_playback(false);
                self.state.allow_close_now = true;
                self.state.show_close_confirm_dialog = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            DialogAction::DownloadAppUpdate => {
                self.spawn_app_update_download(ctx.clone());
            }
            DialogAction::CancelAppUpdateDownload => {
                self.cancel_app_update.store(true, Ordering::Relaxed);
            }
            DialogAction::ApplyAppUpdateAndRestart => {
                self.apply_app_update_and_restart(ctx);
            }
            DialogAction::OpenAppReleaseInBrowser => {
                self.open_app_release_in_browser();
            }
        }

        // Commit coalesced Undo snapshot once pointer is released (1 step per click or slider drag)
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        self.state.commit_undo_if_pending(pointer_down);

        // Trigger debounced preview render AFTER all UI panels & canvas ran so every click
        // schedules a repaint in the exact same frame (never stalling until the next mouse move!).
        if self.state.media_mode == MediaMode::Photo
            && self.state.preview_dirty
            && self.preview_input.is_some()
        {
            let now = Instant::now();
            match self.last_dirty_at {
                None => {
                    self.last_dirty_at = Some(now);
                    ctx.request_repaint_after(Duration::from_millis(55));
                }
                Some(t) if now.duration_since(t) >= Duration::from_millis(50) => {
                    self.last_dirty_at = None;
                    self.spawn_preview_render(ctx.clone());
                }
                _ => {
                    ctx.request_repaint_after(Duration::from_millis(20));
                }
            }
        }

        // Stop playback if leaving Video mode or changing any look/temporal setting.
        if self.playback.playing
            && (self.state.media_mode != MediaMode::Video || self.state.video.preview_dirty)
        {
            self.stop_playback(self.state.media_mode == MediaMode::Video);
        }

        // Debounced video scrub/look preview. The worker reuses its prepared
        // session while only the frame index changes.
        let want_video_preview = !self.playback.playing
            && self.state.media_mode == MediaMode::Video
            && self.state.video.preview_dirty
            && self.state.video.info.is_some()
            && !self.state.video.loading
            && (self.state.video.auto_preview || self.state.video.force_preview);
        if want_video_preview {
            let now = Instant::now();
            match self.video_last_dirty_at {
                None => {
                    self.video_last_dirty_at = Some(now);
                    ctx.request_repaint_after(Duration::from_millis(70));
                }
                Some(t) if now.duration_since(t) >= Duration::from_millis(70) => {
                    self.video_last_dirty_at = None;
                    self.spawn_video_preview(ctx);
                }
                _ => {
                    ctx.request_repaint_after(Duration::from_millis(20));
                }
            }
        } else {
            self.video_last_dirty_at = None;
        }
    }
}

fn imagebuf_to_egui_color_image(linear_rec2020: &ImageBuf) -> ColorImage {
    let pixels = encode_linear_rec2020_to_u8_rgba(linear_rec2020, WorkingColorSpace::Srgb);
    ColorImage::from_rgba_unmultiplied(
        [linear_rec2020.width as usize, linear_rec2020.height as usize],
        &pixels,
    )
}

fn locate_f64_cli() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) {
        "spektrafilm-f64.exe"
    } else {
        "spektrafilm-f64"
    };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(exe_name);
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }
    None
}

fn os_flag_path(flag: &str, path: &Path) -> OsString {
    let mut s = OsString::from(flag);
    s.push("=");
    s.push(path.as_os_str());
    s
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn run_f64_subprocess(
    f64_bin: &Path,
    input: &Path,
    output: &Path,
    recipe: &StudioRecipe,
    data_dir: &Path,
    user_dir: &Path,
    depth_map: Option<&Path>,
    second_exposure: Option<&Path>,
    cancel: &AtomicBool,
    lang: ResolvedLanguage,
) -> anyhow::Result<()> {
    let tmp_recipe = std::env::temp_dir().join(format!(
        "sf_f64_recipe_{}.sfrecipe.json",
        std::process::id()
    ));
    std::fs::write(&tmp_recipe, recipe.to_json_pretty()?)?;

    let fmt_arg = match recipe.export.format {
        ExportFormat::Jpeg => "jpeg",
        ExportFormat::Png8 => "png8",
        ExportFormat::Png16 => "png16",
        ExportFormat::Tiff16 => "tiff16",
    };

    let mut cmd = Command::new(f64_bin);
    cmd.arg("render")
        .arg(os_flag_path("--input", input))
        .arg(os_flag_path("--output", output))
        .arg(os_flag_path("--recipe", &tmp_recipe))
        .args(["--format", fmt_arg, "--backend", "cpu-f64"])
        .arg(os_flag_path("--data-dir", data_dir))
        .arg(os_flag_path("--user-dir", user_dir))
        .args(["--overwrite", "--json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dp) = depth_map {
        cmd.arg(os_flag_path("--depth-map", dp));
    }
    if let Some(sp) = second_exposure {
        cmd.arg(os_flag_path("--second-exposure", sp));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn()?;
    let stdout_handle = child.stdout.take().map(|mut s| {
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = s.read_to_string(&mut buf);
            buf
        })
    });
    let stderr_handle = child.stderr.take().map(|mut s| {
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = s.read_to_string(&mut buf);
            buf
        })
    });

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&tmp_recipe);
            anyhow::bail!("{}", tr(lang, "status.export_cancelled"));
        }
        if let Some(status) = child.try_wait()? {
            let _ = std::fs::remove_file(&tmp_recipe);
            let stdout_str = stdout_handle
                .and_then(|h| h.join().ok())
                .unwrap_or_default();
            let stderr_str = stderr_handle
                .and_then(|h| h.join().ok())
                .unwrap_or_default();

            if status.success() {
                return Ok(());
            } else {
                // Persist full diagnostics so any rare edge case can be inspected
                let log_path = user_dir.join("last_f64_export_error.log");
                let _ = std::fs::write(
                    &log_path,
                    format!(
                        "status: {status}\ninput: {}\noutput: {}\n--- STDERR ---\n{stderr_str}\n--- STDOUT ---\n{stdout_str}\n",
                        input.display(),
                        output.display()
                    ),
                );
                let detail: String = stderr_str
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !l.contains("WARN wgpu_hal"))
                    .collect::<Vec<_>>()
                    .join(" | ");
                if detail.is_empty() {
                    let st = status.to_string();
                    anyhow::bail!("{}", tr_fmt(lang, "status.err_f64_exit", &[("status", &st)]));
                } else {
                    anyhow::bail!("spektrafilm-f64 ({status}): {detail}");
                }
            }
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}

fn run_batch(
    engine: &StudioEngine,
    store: &UserStore,
    in_dir: &Path,
    out_dir: &Path,
    recipe: &StudioRecipe,
    cancel: &AtomicBool,
) -> anyhow::Result<(usize, usize, bool)> {
    std::fs::create_dir_all(out_dir)?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(in_dir)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            p.is_file()
                && (is_raw_extension(p)
                    || matches!(
                        p.extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.to_ascii_lowercase())
                            .as_deref(),
                        Some("jpg" | "jpeg" | "png" | "tif" | "tiff")
                    ))
        })
        .collect();
    files.sort();
    let total = files.len();
    let mut done = 0usize;
    let ext = recipe.export.format.extension();
    for file in &files {
        if cancel.load(Ordering::Relaxed) {
            return Ok((done, total, true));
        }
        let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("photo");
        let file_name = file.file_name().and_then(|s| s.to_str()).unwrap_or(stem);
        let file_recipe = recipe.with_batch_file_seed(file_name);
        let out_path = out_dir.join(format!("{stem}_analog.{ext}"));
        engine.render_file_to_file(file, &out_path, &file_recipe, store, None, None, true)?;
        done += 1;
    }
    Ok((done, total, false))
}

fn probe_writable_dir(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".lm-write-test-{}", std::process::id()));
    if std::fs::write(&probe, b"ok").is_err() {
        return false;
    }
    let _ = std::fs::remove_file(&probe);
    true
}

/// Default video export folder, preferring standard user locations and falling
/// back to the executable folder and TEMP when Windows policy protects them.
fn default_video_export_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").filter(|value| !value.is_empty()) {
        let home = PathBuf::from(home);
        candidates.push(home.join("Videos").join("LaternaMagica"));
        candidates.push(home.join("Documents").join("LaternaMagica"));
    }
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        candidates.push(exe_dir.join("exports"));
    }
    let fallback = std::env::temp_dir().join("LaternaMagica-exports");
    candidates.push(fallback.clone());
    for dir in &candidates {
        if probe_writable_dir(dir) {
            return dir.clone();
        }
    }
    let _ = std::fs::create_dir_all(&fallback);
    fallback
}

fn file_is_writable_for_overwrite(path: &Path) -> bool {
    if !path.exists() {
        return true;
    }
    std::fs::OpenOptions::new().write(true).open(path).is_ok()
}

/// Verify the save target chosen in the video export dialog is writable. If Windows
/// protected-folder policy denies it (e.g. Desktop), offer the same filename in
/// the writable default export folder instead.
fn resolve_writable_export_target(out: PathBuf, lang: ResolvedLanguage) -> Option<PathBuf> {
    let parent_ok = out
        .parent()
        .map(|parent| parent.as_os_str().is_empty() || probe_writable_dir(parent))
        .unwrap_or(false);
    if parent_ok && file_is_writable_for_overwrite(&out) {
        return Some(out);
    }
    let fallback_dir = default_video_export_dir();
    let file_name = out
        .file_name()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("video.mp4"));
    let fallback = fallback_dir.join(&file_name);
    let fallback_ok = fallback.parent().map(probe_writable_dir).unwrap_or(false)
        && file_is_writable_for_overwrite(&fallback);
    let out_s = out.display().to_string();
    if !fallback_ok {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Laterna Magica")
            .set_description(tr_fmt(
                lang,
                "video.export_unwritable_none",
                &[("path", &out_s)],
            ))
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        return None;
    }
    let fb_s = fallback.display().to_string();
    let result = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("Laterna Magica")
        .set_description(tr_fmt(
            lang,
            "video.export_unwritable_fallback",
            &[("path", &out_s), ("fallback", &fb_s)],
        ))
        .set_buttons(rfd::MessageButtons::OkCancel)
        .show();
    if result == rfd::MessageDialogResult::Ok {
        Some(fallback)
    } else {
        None
    }
}

fn locate_data_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let near = dir.join("data");
            if near.join("profiles").is_dir() {
                return near;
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

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let initial_file = std::env::args().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(concat!("Laterna Magica v", env!("CARGO_PKG_VERSION")))
            .with_icon(Arc::new(theme::load_app_icon()))
            .with_inner_size([1240.0, 780.0])
            .with_min_inner_size([680.0, 480.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "Laterna Magica",
        options,
        Box::new(move |cc| Ok(Box::new(SpektrafilmStudioApp::new(cc, initial_file)))),
    )
}
