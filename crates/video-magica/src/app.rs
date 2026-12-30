//! Video Magica desktop application.
//!
//! The app deliberately keeps the Laterna Magica visual language and reuses
//! the existing `spektrafilm-gui` building blocks:
//! * `StudioAppState` (recipe, theme, i18n, video UI state, undo/redo),
//! * the full Video inspector tab (clip, timeline, temporal film effects,
//!   analog video, encoder settings),
//! * the Film, Grain and Darkroom (print) inspector tabs,
//! * the shared canvas with fit/zoom/pan and video HUD.
//!
//! What is new here is the standalone shell: video is the only media mode,
//! the shell adds a transport bar with proxy-resolution rendered playback,
//! and the runtime (FFmpeg + data tree) comes from the embedded portable
//! payload when available.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{
    Align, Align2, Color32, ColorImage, ComboBox, CornerRadius, FontId, Frame, Layout, Margin, Pos2,
    Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2,
};
use spektrafilm_gui::canvas;
use spektrafilm_gui::components::{ASCII_LOGO_COMPACT, engraved_divider, pill_button, pill_button_enabled};
use spektrafilm_gui::panels::PanelAction;
use spektrafilm_gui::state::{InspectorTab, MediaMode, StudioAppState, classify_dropped_file, DroppedFileKind};
use spektrafilm_gui::tabs;
use spektrafilm_gui::theme::{self, StudioThemeConfig};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    AppLanguage, ResolvedLanguage, StudioEngine, StudioRecipe, UserStore, WorkingColorSpace,
    encode_linear_rec2020_to_space, tr, tr_fmt,
};
use spektrafilm_video::{
    PreparedVideoFrame, PreparedVideoSession, VideoInfo, VideoRenderConfig, probe_video_file,
    render_video_file,
};

use crate::payload::{APP_VERSION, Runtime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InspectorSection {
    Video,
    Film,
    Grain,
    Print,
}

impl InspectorSection {
    const ALL: [InspectorSection; 4] = [
        InspectorSection::Video,
        InspectorSection::Film,
        InspectorSection::Grain,
        InspectorSection::Print,
    ];

    fn label(self, lang: ResolvedLanguage) -> &'static str {
        match self {
            Self::Video => tr(lang, "tab.video"),
            Self::Film => tr(lang, "tab.film"),
            Self::Grain => tr(lang, "tab.grain"),
            Self::Print => tr(lang, "tab.darkroom"),
        }
    }
}

enum WorkerMsg {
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
        summary: Box<spektrafilm_video::VideoRenderSummary>,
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
}

struct VideoPreviewRequest {
    generation: u64,
    path: PathBuf,
    frame: u64,
    recipe: StudioRecipe,
    config: VideoRenderConfig,
    engine: Arc<StudioEngine>,
    store: UserStore,
    cancel: Arc<AtomicBool>,
    ctx: egui::Context,
}

struct PlaybackRequest {
    generation: u64,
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

pub struct VideoMagicaApp {
    runtime: Runtime,
    engine: Arc<StudioEngine>,
    state: StudioAppState,
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
    video_preview_slot: Arc<(Mutex<Option<VideoPreviewRequest>>, Condvar)>,
    video_preview_gen: u64,
    video_preview_cancel: Arc<AtomicBool>,
    video_last_dirty_at: Option<Instant>,
    video_tex: Option<TextureHandle>,
    export_cancel: Arc<AtomicBool>,
    playback_slot: Arc<(Mutex<Option<PlaybackRequest>>, Condvar)>,
    playback: PlaybackUi,
    section: InspectorSection,
    show_about: bool,
}

impl VideoMagicaApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        runtime: Runtime,
        engine: Arc<StudioEngine>,
        initial_file: Option<PathBuf>,
    ) -> Self {
        theme::install_studio_fonts(&cc.egui_ctx);
        let store = UserStore::new(runtime.user_dir.clone());
        let overlay = store.spektrafilm_overlay_dir();
        let film_summaries = engine
            .list_film_profile_summaries(Some(&overlay))
            .unwrap_or_default();
        let print_summaries = engine
            .list_print_profile_summaries(Some(&overlay))
            .unwrap_or_default();

        let mut state = StudioAppState::new(store, Vec::new(), Vec::new());
        state.set_catalogs(film_summaries, print_summaries);
        state.media_mode = MediaMode::Video;
        state.active_tab = InspectorTab::Video;
        theme::apply_studio_theme(&cc.egui_ctx, &state.theme);

        let (tx, rx) = mpsc::channel();

        // Dedicated serialized video preview worker with a reusable
        // PreparedVideoSession cache (profiles, calibrated pipeline, AE lock).
        let video_preview_slot: Arc<(Mutex<Option<VideoPreviewRequest>>, Condvar)> =
            Arc::new((Mutex::new(None), Condvar::new()));
        {
            let worker_slot = video_preview_slot.clone();
            let worker_tx = tx.clone();
            std::thread::Builder::new()
                .name("video-magica-preview".to_string())
                .spawn(move || {
                    let (lock, cvar) = &*worker_slot;
                    let mut cached_key: Option<String> = None;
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
                            guard.take().expect("preview request")
                        };
                        if req.cancel.load(Ordering::Relaxed) {
                            continue;
                        }
                        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                            || -> anyhow::Result<Option<(ColorImage, u64, String)>> {
                                let key = serde_json::to_string(&(
                                    &req.path,
                                    &req.recipe,
                                    &req.config.temporal,
                                    req.config.range.start_frame,
                                    req.config.range.frame_count,
                                    req.config.max_dim,
                                    format!("{:?}", req.config.backend),
                                    &req.config.ffmpeg_dir,
                                ))
                                .unwrap_or_default();
                                if cached_key.as_deref() != Some(key.as_str())
                                    || cached_session.is_none()
                                {
                                    cached_session = None;
                                    cached_key = None;
                                    let session = PreparedVideoSession::prepare(
                                        &req.path,
                                        &req.recipe,
                                        &req.config,
                                        &req.engine,
                                        &req.store,
                                    )?;
                                    cached_session = Some(session);
                                    cached_key = Some(key);
                                }
                                let started = Instant::now();
                                let rendered = cached_session
                                    .as_mut()
                                    .expect("prepared preview session")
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
                .expect("failed to spawn video preview worker");
        }

        // Dedicated sequential playback worker. Keeps its own prepared session
        // while the clip/look/trim stays unchanged and renders frames through
        // the same shutter / temporal / analog pipeline as export.
        let playback_slot: Arc<(Mutex<Option<PlaybackRequest>>, Condvar)> =
            Arc::new((Mutex::new(None), Condvar::new()));
        {
            let worker_slot = playback_slot.clone();
            std::thread::Builder::new()
                .name("video-magica-playback".to_string())
                .spawn(move || {
                    let (lock, cvar) = &*worker_slot;
                    let mut cached_key: Option<String> = None;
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
                        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                            || -> anyhow::Result<u64> {
                                let key = serde_json::to_string(&(
                                    &req.path,
                                    &req.recipe,
                                    &req.config.temporal,
                                    req.config.range.start_frame,
                                    req.config.range.frame_count,
                                    req.config.max_dim,
                                    format!("{:?}", req.config.backend),
                                    &req.config.ffmpeg_dir,
                                ))
                                .unwrap_or_default();
                                if cached_key.as_deref() != Some(key.as_str())
                                    || cached_session.is_none()
                                {
                                    cached_session = None;
                                    cached_key = None;
                                    let session = PreparedVideoSession::prepare(
                                        &req.path,
                                        &req.recipe,
                                        &req.config,
                                        &req.engine,
                                        &req.store,
                                    )?;
                                    cached_session = Some(session);
                                    cached_key = Some(key);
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
                                            let target =
                                                Duration::from_secs_f64(rel / fps);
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
                .expect("failed to spawn playback worker");
        }

        let mut app = Self {
            runtime,
            engine,
            state,
            tx,
            rx,
            video_preview_slot,
            video_preview_gen: 0,
            video_preview_cancel: Arc::new(AtomicBool::new(false)),
            video_last_dirty_at: None,
            video_tex: None,
            export_cancel: Arc::new(AtomicBool::new(false)),
            playback_slot,
            playback: PlaybackUi {
                playing: false,
                generation: 0,
                cancel: Arc::new(AtomicBool::new(false)),
                loop_enabled: false,
                last_frame_ms: None,
            },
            section: InspectorSection::Video,
            show_about: false,
        };
        if let Some(path) = initial_file {
            app.open_video(path, &cc.egui_ctx);
        }
        app
    }

    fn ffmpeg_dir(&self) -> Option<PathBuf> {
        self.runtime.ffmpeg_dir().map(Path::to_path_buf)
    }

    fn open_video(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.stop_playback(ctx, false);
        self.state.media_mode = MediaMode::Video;
        self.section = InspectorSection::Video;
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
        self.video_last_dirty_at = None;
        let fname = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let lang = self.state.lang();
        self.state.status_message =
            tr_fmt(lang, "status.video_probing", &[("name", &fname)]);
        let tx = self.tx.clone();
        let ctx_worker = ctx.clone();
        let ffmpeg_dir = self.ffmpeg_dir();
        std::thread::spawn(move || {
            match probe_video_file(&path, ffmpeg_dir.as_deref()) {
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

    fn pick_video_file(&mut self, ctx: &egui::Context) {
        let lang = self.state.lang();
        let picked = rfd::FileDialog::new()
            .add_filter(
                tr(lang, "dialog.filter_video"),
                &["mp4", "mov", "mkv", "webm", "m4v", "avi"],
            )
            .pick_file();
        if let Some(path) = picked {
            self.open_video(path, ctx);
        }
    }

    fn handle_dropped_path(&mut self, path: &Path, ctx: &egui::Context) {
        self.state.error_message = None;
        match classify_dropped_file(path) {
            DroppedFileKind::Video => self.open_video(path.to_path_buf(), ctx),
            DroppedFileKind::Recipe => {
                let result = std::fs::read_to_string(path)
                    .map_err(anyhow::Error::from)
                    .and_then(|text| StudioRecipe::from_json_str(&text));
                match result {
                    Ok(mut recipe) => {
                        recipe.randomize_defect_seeds();
                        self.state.recipe = recipe;
                        self.state.mark_dirty();
                        let lang = self.state.lang();
                        let ps = path.display().to_string();
                        self.state.status_message =
                            tr_fmt(lang, "status.recipe_loaded", &[("path", &ps)]);
                    }
                    Err(e) => {
                        self.state.error_message = Some(format!("{e:#}"));
                    }
                }
            }
            _ => {
                let lang = self.state.lang();
                let ps = path.display().to_string();
                self.state.error_message =
                    Some(tr_fmt(lang, "status.err_unsupported", &[("path", &ps)]));
            }
        }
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
        config.ffmpeg_dir = self.ffmpeg_dir();
        let req = VideoPreviewRequest {
            generation,
            path,
            frame: self.state.video.frame,
            recipe: self.state.recipe.clone(),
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
        if self.state.video.exporting {
            return;
        }
        self.stop_playback(&ctx, true);
        let recipe = self.state.recipe.clone();
        let mut config = self.state.video.export_config();
        config.ffmpeg_dir = self.ffmpeg_dir();
        let engine = self.engine.clone();
        let store = self.state.store.clone();
        let tx = self.tx.clone();
        let cancel = self.export_cancel.clone();
        cancel.store(false, Ordering::Relaxed);
        let lang = self.state.lang();
        self.state.video.exporting = true;
        self.state.video.export_progress = Some(0.0);
        self.state.error_message = None;
        self.state.status_message = tr(lang, "status.video_exporting").to_string();
        let ctx_worker = ctx.clone();
        std::thread::spawn(move || {
            let tx_prog = tx.clone();
            let ctx_prog = ctx_worker.clone();
            let on_progress = move |p: spektrafilm_video::VideoProgress| {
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

    fn start_playback(&mut self, ctx: &egui::Context) {
        if self.playback.playing || self.state.video.loading {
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
        // Cancel any in-flight single-frame preview so the session cache is
        // not contended while playback renders sequentially.
        self.video_preview_cancel.store(true, Ordering::Relaxed);
        self.video_preview_gen = self.video_preview_gen.wrapping_add(1);
        self.video_last_dirty_at = None;

        let mut config = self.state.video.preview_config();
        config.range = spektrafilm_video::ClipRange {
            start_frame: trim_in,
            frame_count: Some(trim_out.saturating_sub(trim_in).max(1)),
        };
        config.ffmpeg_dir = self.ffmpeg_dir();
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
        {
            let (lock, cvar) = &*self.playback_slot;
            let mut guard = match lock.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            *guard = Some(req);
            cvar.notify_one();
        }
        ctx.request_repaint();
    }

    fn stop_playback(&mut self, _ctx: &egui::Context, refresh_preview: bool) {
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
            self.stop_playback(ctx, true);
        } else {
            self.start_playback(ctx);
        }
    }

    fn step_frame(&mut self, ctx: &egui::Context, delta: i64) {
        self.stop_playback(ctx, false);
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

    fn jump_frame(&mut self, ctx: &egui::Context, frame: u64) {
        self.stop_playback(ctx, false);
        let total = self.state.video.total_frames();
        let last = total.map(|n| n.saturating_sub(1)).unwrap_or(frame);
        let frame = frame.min(last);
        if frame != self.state.video.frame {
            self.state.video.frame = frame;
            self.state.video.preview_dirty = true;
            self.state.video.force_preview = true;
        }
    }

    fn set_trim_in_here(&mut self, ctx: &egui::Context) {
        self.stop_playback(ctx, false);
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

    fn set_trim_out_here(&mut self, ctx: &egui::Context) {
        self.stop_playback(ctx, false);
        let total = self.state.video.total_frames();
        let end = self.state.video.frame.saturating_add(1);
        let end = total.map(|n| end.min(n)).unwrap_or(end);
        self.state.video.trim_out = Some(end.max(self.state.video.trim_in + 1));
        self.state.video.preview_dirty = true;
        self.state.video.force_preview = true;
    }

    fn start_export_flow(&mut self, ctx: &egui::Context) {
        if self.state.video.exporting {
            return;
        }
        let Some(input) = self.state.video.path.clone() else {
            return;
        };
        let lang = self.state.lang();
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
        let default_dir = default_export_dir();
        let Some(out) = rfd::FileDialog::new()
            .set_directory(&default_dir)
            .set_file_name(&default_name)
            .add_filter(tr(lang, "dialog.filter_video_output"), &[ext])
            .save_file()
        else {
            return;
        };
        let Some(out) = resolve_writable_export_target(out) else {
            return;
        };
        if out.exists() {
            self.state.video.overwrite = true;
        }
        self.state.video.show_export_dialog = false;
        self.spawn_video_export(out, ctx.clone());
    }

    fn show_top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, theme_cfg: &StudioThemeConfig) {
        let lang = self.state.lang();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
            ui.label(
                RichText::new(ASCII_LOGO_COMPACT)
                    .monospace()
                    .strong()
                    .size(13.0)
                    .color(theme_cfg.c_accent()),
            );
            ui.label(
                RichText::new("VIDEO MAGICA")
                    .strong()
                    .size(15.0)
                    .color(theme_cfg.c_text()),
            );
            ui.label(
                RichText::new(format!("v{APP_VERSION}"))
                    .small()
                    .color(theme_cfg.c_muted()),
            );
            ui.add_space(4.0);
            if pill_button(ui, theme_cfg, tr(lang, "video.open_btn"), false).clicked() {
                self.pick_video_file(ctx);
            }
            let can_export = self.state.video.info.is_some()
                && !self.state.video.exporting
                && !self.state.video.loading;
            if pill_button_enabled(
                ui,
                theme_cfg,
                tr(lang, "video.export_btn"),
                false,
                can_export,
            )
            .clicked()
            {
                self.state.video.show_export_dialog = true;
            }
            let inspector_label = if self.state.inspector_collapsed {
                tr(lang, "app.panel_show")
            } else {
                tr(lang, "app.panel_hide")
            };
            if pill_button(ui, theme_cfg, inspector_label, false).clicked() {
                self.state.inspector_collapsed = !self.state.inspector_collapsed;
            }

            // Compact language switcher (reuses the 5 built-in i18n catalogs).
            let current_lang = self.state.lang();
            let mut chosen = match current_lang {
                ResolvedLanguage::De => AppLanguage::De,
                ResolvedLanguage::En => AppLanguage::En,
                ResolvedLanguage::Fr => AppLanguage::Fr,
                ResolvedLanguage::Es => AppLanguage::Es,
                ResolvedLanguage::It => AppLanguage::It,
            };
            ComboBox::from_id_salt("vm_language")
                .selected_text(lang_code(current_lang))
                .width(48.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, AppLanguage::De, "DE");
                    ui.selectable_value(&mut chosen, AppLanguage::En, "EN");
                    ui.selectable_value(&mut chosen, AppLanguage::Fr, "FR");
                    ui.selectable_value(&mut chosen, AppLanguage::Es, "ES");
                    ui.selectable_value(&mut chosen, AppLanguage::It, "IT");
                });
            if chosen != app_language_for(current_lang) {
                self.state.set_language(chosen);
            }
            if pill_button(ui, theme_cfg, "?", false).on_hover_text("About Video Magica").clicked() {
                self.show_about = !self.show_about;
            }
        });
    }

    fn show_status_bar(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context, theme_cfg: &StudioThemeConfig) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
            let status_color = if self.state.error_message.is_some() {
                theme_cfg.c_accent()
            } else {
                theme_cfg.c_muted()
            };
            let message = self
                .state
                .error_message
                .clone()
                .unwrap_or_else(|| self.state.status_message.clone());
            ui.add(
                egui::Label::new(RichText::new(message).small().color(status_color)).truncate(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.state.video.exporting {
                    let progress = self.state.video.export_progress.unwrap_or(0.0);
                    if pill_button(ui, theme_cfg, tr(self.state.lang(), "app.cancel"), false)
                        .clicked()
                    {
                        self.export_cancel.store(true, Ordering::Relaxed);
                    }
                    ui.add(
                        egui::ProgressBar::new(progress)
                            .desired_width(160.0)
                            .show_percentage(),
                    );
                    ui.label(
                        RichText::new(tr(self.state.lang(), "status.video_exporting"))
                            .small()
                            .color(theme_cfg.c_accent()),
                    );
                } else if self.playback.playing {
                    ui.label(
                        RichText::new(tr(self.state.lang(), "video.playback_hint"))
                            .small()
                            .color(theme_cfg.c_accent()),
                    );
                } else if let Some(ms) = self.state.video.last_preview_ms {
                    let backend = self
                        .state
                        .video
                        .last_preview_backend
                        .clone()
                        .unwrap_or_default();
                    let dims = self
                        .state
                        .video
                        .info
                        .as_ref()
                        .map(|i| format!("{}x{}", i.width, i.height))
                        .unwrap_or_default();
                    ui.label(
                        RichText::new(format!("{dims} | {ms} ms | {backend}"))
                            .small()
                            .monospace()
                            .color(theme_cfg.c_muted()),
                    );
                }
            });
        });
    }

    fn show_inspector(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let theme_cfg = self.state.theme.clone();
        let lang = self.state.lang();
        let panel_w = ui.available_width().max(180.0);
        ui.set_max_width(panel_w);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            for section in InspectorSection::ALL {
                if pill_button(
                    ui,
                    &theme_cfg,
                    section.label(lang),
                    self.section == section,
                )
                .clicked()
                {
                    self.section = section;
                }
            }
        });
        ui.add_space(5.0);
        engraved_divider(ui);
        ui.add_space(6.0);
        let mut panel_action = PanelAction::None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let scroll_w = (panel_w - 8.0).max(170.0);
                ui.set_max_width(scroll_w);
                panel_action = match self.section {
                    InspectorSection::Video => tabs::video::show(ui, &mut self.state),
                    InspectorSection::Film => {
                        tabs::film::show(ui, &mut self.state);
                        PanelAction::None
                    }
                    InspectorSection::Grain => {
                        tabs::grain::show(ui, &mut self.state);
                        PanelAction::None
                    }
                    InspectorSection::Print => {
                        tabs::darkroom::show(ui, &mut self.state);
                        PanelAction::None
                    }
                };
            });
        match panel_action {
            PanelAction::OpenVideoDialog => self.pick_video_file(ctx),
            PanelAction::OpenVideoExportDialog => {
                self.state.video.show_export_dialog = true;
            }
            _ => {}
        }
    }

    fn show_transport(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let theme_cfg = self.state.theme.clone();
        let lang = self.state.lang();
        let has_clip =
            self.state.video.info.is_some() && self.state.video.path.is_some() && !self.state.video.loading;

        // Timeline track with trim region and playhead.
        let mut scrub_changed = false;
        if let Some(total) = self.state.video.total_frames().filter(|n| *n > 0) {
            let last = total.saturating_sub(1);
            let width = ui.available_width().max(80.0);
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            let corner = CornerRadius::same(6);
            painter.rect_filled(rect, corner, theme_cfg.c_recessed());
            painter.rect_stroke(
                rect,
                corner,
                Stroke::new(1.0_f32, theme_cfg.c_border()),
                StrokeKind::Inside,
            );
            let pad = 10.0;
            let track = Rect::from_min_max(
                Pos2::new(rect.left() + pad, rect.center().y - 3.0),
                Pos2::new(rect.right() - pad, rect.center().y + 3.0),
            );
            painter.rect_filled(track, CornerRadius::same(3), theme_cfg.c_canvas());
            let x_frac = |frac: f32| track.left() + frac.clamp(0.0, 1.0) * track.width();
            let (trim_in, trim_out) = self.state.video.clamped_trim();
            let total_f = total.max(1) as f32;
            let out_frame = trim_out.unwrap_or(total).min(total);
            let sel_left = x_frac(trim_in as f32 / total_f);
            let sel_right = x_frac(out_frame as f32 / total_f);
            let sel_rect = Rect::from_min_max(
                Pos2::new(sel_left, track.top() - 2.0),
                Pos2::new(sel_right.max(sel_left + 1.0), track.bottom() + 2.0),
            );
            painter.rect_filled(
                sel_rect,
                CornerRadius::same(3),
                theme_cfg.c_accent().gamma_multiply(0.55),
            );
            painter.line_segment(
                [
                    Pos2::new(sel_left, rect.top() + 6.0),
                    Pos2::new(sel_left, rect.bottom() - 6.0),
                ],
                Stroke::new(2.0_f32, theme_cfg.c_accent()),
            );
            painter.line_segment(
                [
                    Pos2::new(sel_right, rect.top() + 6.0),
                    Pos2::new(sel_right, rect.bottom() - 6.0),
                ],
                Stroke::new(2.0_f32, theme_cfg.c_accent()),
            );
            let frame = self.state.video.frame.min(last);
            let playhead_x = x_frac((frame as f32 + 0.5) / total_f);
            painter.line_segment(
                [
                    Pos2::new(playhead_x, rect.top() + 3.0),
                    Pos2::new(playhead_x, rect.bottom() - 3.0),
                ],
                Stroke::new(2.0_f32, Color32::WHITE),
            );
            painter.circle_filled(Pos2::new(playhead_x, rect.top() + 5.0), 4.0, theme_cfg.c_accent());
            if response.clicked() || response.dragged() {
                if let Some(pos) = response.interact_pointer_pos() {
                    let frac = ((pos.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
                    let new_frame = ((frac * total_f).floor() as u64).min(last);
                    if self.playback.playing {
                        self.stop_playback(ctx, false);
                    }
                    if new_frame != self.state.video.frame {
                        self.state.video.frame = new_frame;
                        scrub_changed = true;
                    }
                }
            }
        } else {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, CornerRadius::same(6), theme_cfg.c_recessed());
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                tr(lang, "video.no_clip"),
                FontId::proportional(11.5),
                theme_cfg.c_muted(),
            );
        }
        if scrub_changed {
            self.state.video.preview_dirty = true;
            self.state.video.force_preview = true;
        }

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            let frame = self.state.video.frame;
            if pill_button_enabled(ui, &theme_cfg, "|<", false, has_clip && frame > 0)
                .on_hover_text("Start")
                .clicked()
            {
                self.jump_frame(ctx, 0);
            }
            if pill_button_enabled(ui, &theme_cfg, "<", false, has_clip && frame > 0)
                .on_hover_text("Previous frame")
                .clicked()
            {
                self.step_frame(ctx, -1);
            }
            let play_label = if self.playback.playing {
                tr(lang, "video.pause_btn")
            } else {
                tr(lang, "video.play_btn")
            };
            let can_play = has_clip && !self.state.video.exporting;
            if pill_button_enabled(ui, &theme_cfg, play_label, self.playback.playing, can_play)
                .clicked()
            {
                self.toggle_playback(ctx);
            }
            let last = self.state.video.last_source_frame().unwrap_or(frame);
            if pill_button_enabled(ui, &theme_cfg, ">", false, has_clip && frame < last)
                .on_hover_text("Next frame")
                .clicked()
            {
                self.step_frame(ctx, 1);
            }
            if pill_button_enabled(ui, &theme_cfg, ">|", false, has_clip && frame < last)
                .on_hover_text("End")
                .clicked()
            {
                self.jump_frame(ctx, last);
            }
            if pill_button(ui, &theme_cfg, tr(lang, "video.set_in"), false).clicked() {
                self.set_trim_in_here(ctx);
            }
            if pill_button(ui, &theme_cfg, tr(lang, "video.set_out"), false).clicked() {
                self.set_trim_out_here(ctx);
            }
            ui.checkbox(&mut self.playback.loop_enabled, tr(lang, "video.loop_btn"));
            if let Some(total) = self.state.video.total_frames() {
                let txt = tr(lang, "video.frame_label")
                    .replace("{frame}", &(frame + 1).to_string())
                    .replace("{total}", &total.to_string());
                ui.label(
                    RichText::new(txt)
                        .small()
                        .monospace()
                        .color(theme_cfg.c_muted()),
                );
            }
        });
    }

    fn show_export_dialog(&mut self, ctx: &egui::Context) {
        if !self.state.video.show_export_dialog {
            return;
        }
        let theme_cfg = self.state.theme.clone();
        let lang = self.state.lang();
        let mut open = true;
        let mut start_requested = false;
        egui::Window::new(tr(lang, "video.export_dialog_title"))
            .id(egui::Id::new("video_export_dialog_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(tr(lang, "video.export_dialog_desc"));
                if let (Some(path), Some(info)) =
                    (&self.state.video.path, &self.state.video.info)
                {
                    let fname = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new(format!(
                            "{fname} | {}x{} px | {:.3} fps",
                            info.width,
                            info.height,
                            info.fps.as_f64()
                        ))
                        .small()
                        .color(theme_cfg.c_muted()),
                    );
                    let range = self.state.video.trim_range();
                    let frame_count = range.frame_count.unwrap_or(0);
                    let trim_txt = tr(lang, "video.export_dialog_range")
                        .replace("{start}", &(range.start_frame + 1).to_string())
                        .replace("{count}", &frame_count.to_string());
                    ui.label(RichText::new(trim_txt).small().color(theme_cfg.c_muted()));
                }
                ui.add_space(8.0);
                let _ = tabs::video::show_encoder_controls(ui, &mut self.state);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let ready = !self.state.video.exporting
                        && self.state.video.path.is_some()
                        && self.state.video.info.is_some();
                    if pill_button_enabled(
                        ui,
                        &theme_cfg,
                        tr(lang, "video.export_start"),
                        true,
                        ready,
                    )
                    .clicked()
                    {
                        start_requested = true;
                    }
                    if pill_button(ui, &theme_cfg, tr(lang, "app.close"), false).clicked() {
                        self.state.video.show_export_dialog = false;
                    }
                });
            });
        if !open {
            self.state.video.show_export_dialog = false;
        }
        if start_requested {
            self.start_export_flow(ctx);
        }
    }

    fn show_about_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let theme_cfg = self.state.theme.clone();
        let mut open = true;
        egui::Window::new("Video Magica")
            .id(egui::Id::new("video_magica_about"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(480.0);
                ui.label(
                    RichText::new(format!("Video Magica v{APP_VERSION}"))
                        .strong()
                        .size(14.0)
                        .color(theme_cfg.c_accent()),
                );
                ui.label("Eigenständige Video-Filmlabor-App auf Basis der Laterna-Magica-Engine.");
                ui.label("GPL-3.0. Später als Video-Modul in Laterna Magica integrierbar.");
                ui.add_space(6.0);
                ui.label("Gebündelte Laufzeit:");
                ui.label(
                    RichText::new(self.runtime.summary())
                        .small()
                        .monospace()
                        .color(theme_cfg.c_muted()),
                );
                ui.add_space(6.0);
                ui.label("Enthaltene Drittkomponenten:");
                ui.label(
                    RichText::new(
                        "FFmpeg n9.1 shared build (GPLv3, siehe ffmpeg/LICENSE.txt im Laufzeitordner)\n\
                         ntsc-rs (MIT OR ISC OR Apache-2.0)\n\
                         vhs-phys / vhsphys-core (PolyForm Noncommercial 1.0.0, Lizenzklärung durch den Nutzer)\n\
                         Laterna Magica Daten & Engine (GPL-3.0)",
                    )
                    .small()
                    .color(theme_cfg.c_muted()),
                );
                ui.add_space(8.0);
                if pill_button(ui, &theme_cfg, tr(self.state.lang(), "app.close"), false)
                    .clicked()
                {
                    self.show_about = false;
                }
            });
        if !open {
            self.show_about = false;
        }
    }

    fn poll_worker(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::VideoLoaded { path, info } => {
                    if self.state.video.path.as_ref() == Some(&path) && self.state.video.loading
                    {
                        let w = info.width;
                        let h = info.height;
                        let fps = info.fps.as_f64();
                        self.state.video.set_loaded_clip(path.clone(), *info);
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
                        let lang = self.state.lang();
                        self.state.status_message = tr_fmt(
                            lang,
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
                        self.set_preview_texture(ctx, image);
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
                WorkerMsg::VideoExportProgress(p) => {
                    self.state.video.export_progress = Some(p.clamp(0.0, 1.0));
                }
                WorkerMsg::VideoExportDone { output, summary } => {
                    self.state.video.exporting = false;
                    self.state.video.export_progress = None;
                    let lang = self.state.lang();
                    let ps = output.display().to_string();
                    let frames = summary.frames_rendered.to_string();
                    let seconds = format!("{:.1}", summary.duration_secs);
                    self.state.status_message = tr_fmt(
                        lang,
                        "video.export_done",
                        &[("path", &ps), ("frames", &frames), ("seconds", &seconds)],
                    );
                    self.state.error_message = None;
                }
                WorkerMsg::VideoExportFailed { error, cancelled } => {
                    self.state.video.exporting = false;
                    self.state.video.export_progress = None;
                    if cancelled {
                        let lang = self.state.lang();
                        self.state.status_message =
                            tr(lang, "video.export_cancelled").to_string();
                    } else {
                        let lang = self.state.lang();
                        self.state.error_message = Some(tr_fmt(
                            lang,
                            "video.export_failed",
                            &[("error", &error)],
                        ));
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
                        self.set_preview_texture(ctx, image);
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
            }
        }
    }

    fn set_preview_texture(&mut self, ctx: &egui::Context, image: ColorImage) {
        if let Some(tex) = &mut self.video_tex {
            tex.set(image, TextureOptions::LINEAR);
        } else {
            self.video_tex = Some(ctx.load_texture("video_preview", image, TextureOptions::LINEAR));
        }
    }
}

impl eframe::App for VideoMagicaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker(ctx);

        if self.state.theme_dirty {
            theme::apply_studio_theme(ctx, &self.state.theme);
            let _ = self.state.theme.save(&self.state.store.ui_theme_path());
            self.state.theme_dirty = false;
        }

        // Drag & drop anywhere on the window.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            self.handle_dropped_path(&path, ctx);
        }

        // Keyboard shortcuts (ignored while typing in text fields).
        if !ctx.wants_keyboard_input() {
            let (
                space,
                left,
                right,
                set_in,
                set_out,
                open_file,
                export_file,
                undo,
                redo,
            ) = ctx.input(|i| {
                let cmd = i.modifiers.command || i.modifiers.ctrl;
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::ArrowLeft) && !cmd,
                    i.key_pressed(egui::Key::ArrowRight) && !cmd,
                    i.key_pressed(egui::Key::I) && !cmd,
                    i.key_pressed(egui::Key::O) && !cmd,
                    cmd && i.key_pressed(egui::Key::O),
                    cmd && i.key_pressed(egui::Key::E),
                    cmd && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                    cmd
                        && (i.key_pressed(egui::Key::Y)
                            || (i.modifiers.shift && i.key_pressed(egui::Key::Z))),
                )
            });
            if open_file {
                self.pick_video_file(ctx);
            }
            if export_file && self.state.video.info.is_some() && !self.state.video.exporting {
                self.state.video.show_export_dialog = true;
            }
            if space {
                self.toggle_playback(ctx);
            }
            if left {
                self.step_frame(ctx, -1);
            }
            if right {
                self.step_frame(ctx, 1);
            }
            if set_in {
                self.set_trim_in_here(ctx);
            }
            if set_out {
                self.set_trim_out_here(ctx);
            }
            if undo {
                self.state.undo();
                self.state.video.preview_dirty = true;
                self.state.video.force_preview = true;
            } else if redo {
                self.state.redo();
                self.state.video.preview_dirty = true;
                self.state.video.force_preview = true;
            }
        }

        let theme_cfg = self.state.theme.clone();
        let screen_rect = ctx.screen_rect();
        let win_w = screen_rect.width().max(320.0);
        let panel_min = 300.0_f32.min((win_w * 0.5).max(220.0));
        let panel_max = (win_w * 0.5).clamp(panel_min, 500.0);
        let panel_default = theme_cfg.sidebar_width.clamp(panel_min, panel_max);

        egui::TopBottomPanel::top("vm_top_bar")
            .frame(
                Frame::new()
                    .fill(theme_cfg.c_topbar())
                    .stroke(Stroke::new(1.0_f32, theme_cfg.c_border()))
                    .inner_margin(Margin::symmetric(10, 7)),
            )
            .show(ctx, |ui| {
                self.show_top_bar(ui, ctx, &theme_cfg);
            });

        egui::TopBottomPanel::bottom("vm_status_bar")
            .frame(
                Frame::new()
                    .fill(theme_cfg.c_topbar())
                    .stroke(Stroke::new(1.0_f32, theme_cfg.c_border()))
                    .inner_margin(Margin::symmetric(12, 5)),
            )
            .show(ctx, |ui| {
                self.show_status_bar(ui, ctx, &theme_cfg);
            });

        if !self.state.inspector_collapsed {
            egui::SidePanel::right("vm_inspector")
                .frame(
                    Frame::new()
                        .fill(theme_cfg.c_panel())
                        .stroke(Stroke::new(1.0_f32, theme_cfg.c_border()))
                        .inner_margin(Margin::symmetric(10, 10)),
                )
                .resizable(true)
                .default_width(panel_default)
                .min_width(panel_min)
                .max_width(panel_max)
                .show(ctx, |ui| {
                    self.show_inspector(ui, ctx);
                });
        }

        egui::CentralPanel::default()
            .frame(Frame::new())
            .show(ctx, |ui| {
                egui::TopBottomPanel::bottom("vm_transport_bar")
                    .frame(
                        Frame::new()
                            .fill(theme_cfg.c_panel())
                            .stroke(Stroke::new(1.0_f32, theme_cfg.c_border()))
                            .inner_margin(Margin::symmetric(12, 8)),
                    )
                    .show_inside(ui, |ui| {
                        self.show_transport(ui, ctx);
                    });
                canvas::show_canvas(
                    ui,
                    &mut self.state,
                    self.video_tex.as_ref(),
                    None,
                    None,
                    None,
                    [0.0; 4],
                );
            });

        self.show_export_dialog(ctx);
        self.show_about_dialog(ctx);

        // Coalesce undo snapshots (one step per click/slider drag).
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        self.state.commit_undo_if_pending(pointer_down);

        // Any look/temporal edit during playback stops playback and returns to
        // the debounced single-frame preview for the new settings.
        if self.playback.playing
            && self.state.video.preview_dirty
        {
            self.stop_playback(ctx, true);
        }

        // Debounced single-frame preview after all panels have been drawn.
        let want_video_preview = !self.playback.playing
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

fn lang_code(lang: ResolvedLanguage) -> &'static str {
    match lang {
        ResolvedLanguage::De => "DE",
        ResolvedLanguage::En => "EN",
        ResolvedLanguage::Fr => "FR",
        ResolvedLanguage::Es => "ES",
        ResolvedLanguage::It => "IT",
    }
}

fn app_language_for(lang: ResolvedLanguage) -> AppLanguage {
    match lang {
        ResolvedLanguage::De => AppLanguage::De,
        ResolvedLanguage::En => AppLanguage::En,
        ResolvedLanguage::Fr => AppLanguage::Fr,
        ResolvedLanguage::Es => AppLanguage::Es,
        ResolvedLanguage::It => AppLanguage::It,
    }
}

fn imagebuf_to_egui_color_image(linear_rec2020: &ImageBuf) -> ColorImage {
    let encoded = encode_linear_rec2020_to_space(linear_rec2020, WorkingColorSpace::Srgb);
    let mut pixels = Vec::with_capacity(encoded.len() * 4);
    for px in encoded {
        pixels.push((px[0] * 255.0).round().clamp(0.0, 255.0) as u8);
        pixels.push((px[1] * 255.0).round().clamp(0.0, 255.0) as u8);
        pixels.push((px[2] * 255.0).round().clamp(0.0, 255.0) as u8);
        pixels.push(255u8);
    }
    ColorImage::from_rgba_unmultiplied(
        [linear_rec2020.width as usize, linear_rec2020.height as usize],
        &pixels,
    )
}

/// Check whether a directory can be created and accepts a scratch file.
fn probe_writable_dir(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".vm-write-test-{}", std::process::id()));
    if std::fs::write(&probe, b"ok").is_err() {
        return false;
    }
    let _ = std::fs::remove_file(&probe);
    true
}

/// Default export folder, preferring standard user locations and falling back
/// to the executable folder and TEMP when Windows policy protects them.
fn default_export_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").filter(|value| !value.is_empty()) {
        let home = PathBuf::from(home);
        candidates.push(home.join("Videos").join("VideoMagica"));
        candidates.push(home.join("Documents").join("VideoMagica"));
    }
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        candidates.push(exe_dir.join("exports"));
    }
    let fallback = std::env::temp_dir().join("VideoMagica-exports");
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

/// Verify the save target chosen in the file dialog is writable. If Windows
/// protected-folder policy denies it (e.g. Desktop), offer the same filename in
/// the writable default export folder instead.
fn resolve_writable_export_target(out: PathBuf) -> Option<PathBuf> {
    let parent_ok = out
        .parent()
        .map(|parent| parent.as_os_str().is_empty() || probe_writable_dir(parent))
        .unwrap_or(false);
    if parent_ok && file_is_writable_for_overwrite(&out) {
        return Some(out);
    }
    let fallback_dir = default_export_dir();
    let file_name = out
        .file_name()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("video.mp4"));
    let fallback = fallback_dir.join(&file_name);
    let fallback_ok = fallback
        .parent()
        .map(probe_writable_dir)
        .unwrap_or(false)
        && file_is_writable_for_overwrite(&fallback);
    if !fallback_ok {
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Video Magica")
            .set_description(format!(
                "Der gewählte Speicherort ist nicht beschreibbar:\n{}\n\nAuch kein Ersatzordner war beschreibbar. Bitte wähle einen anderen Ordner.",
                out.display()
            ))
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        return None;
    }
    let result = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("Video Magica")
        .set_description(format!(
            "Der gewählte Speicherort ist nicht beschreibbar:\n{}\n\nStattdessen das Video hierhin exportieren?\n{}",
            out.display(),
            fallback.display()
        ))
        .set_buttons(rfd::MessageButtons::OkCancel)
        .show();
    if result == rfd::MessageDialogResult::Ok {
        Some(fallback)
    } else {
        None
    }
}
