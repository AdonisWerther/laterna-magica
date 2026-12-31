use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    DepthMapBuf, DoubleExposureContext, ExportBackend, ProfileSummary, StudioEngine, StudioRecipe,
    UserStore, WorkingColorSpace, encode_linear_rec2020_to_u8_rgba, load_image,
};
use spektrafilm_video::{PreparedVideoSession, VideoRenderConfig, probe_video_file};
use tauri::{AppHandle, Emitter};

use crate::state::{
    AppBackend, HistogramData, MediaKind, compute_histogram, rgba_to_bmp,
};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewReadyEvent {
    #[serde(rename = "gen")]
    pub generation: u64,
    pub width: u32,
    pub height: u32,
    pub elapsed_ms: u64,
    pub backend: String,
    pub histogram: HistogramData,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilmThumbReadyEvent {
    #[serde(rename = "gen")]
    pub generation: u64,
    pub profile_id: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetThumbReadyEvent {
    pub kind: String,
    pub id: String,
    #[serde(rename = "gen")]
    pub generation: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StripThumbReadyEvent {
    pub session_id: u64,
    #[serde(rename = "gen")]
    pub generation: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoFrameReadyEvent {
    #[serde(rename = "gen")]
    pub generation: u64,
    pub frame: u64,
    pub width: u32,
    pub height: u32,
    pub elapsed_ms: u64,
    pub backend: String,
    pub histogram: HistogramData,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackStateEvent {
    pub playing: bool,
}

pub struct PreviewJob {
    pub generation: u64,
    #[allow(dead_code)]
    pub cache_epoch: u64,
    pub input: Arc<ImageBuf>,
    pub recipe: StudioRecipe,
    pub store: UserStore,
    pub depth_map: Option<Arc<DepthMapBuf>>,
    pub second_exposure: Option<Arc<ImageBuf>>,
    pub cancel: Arc<AtomicBool>,
}

pub struct FilmThumbJob {
    pub generation: u64,
    pub base_thumb: Arc<ImageBuf>,
    pub films: Vec<ProfileSummary>,
    pub store: UserStore,
    pub cancel: Arc<AtomicBool>,
}

pub struct PresetThumbJob {
    pub session_id: Option<u64>,
    pub kind: String,
    pub generation: u64,
    pub base_thumb: Arc<ImageBuf>,
    pub recipe_base: StudioRecipe,
    pub print_catalog: Vec<ProfileSummary>,
    pub store: UserStore,
    pub cancel: Arc<AtomicBool>,
}

pub struct VideoPreviewJob {
    pub generation: u64,
    #[allow(dead_code)]
    pub cache_epoch: u64,
    pub path: PathBuf,
    pub frame: u64,
    pub recipe: StudioRecipe,
    pub config: VideoRenderConfig,
    pub engine: Arc<StudioEngine>,
    pub store: UserStore,
    pub cancel: Arc<AtomicBool>,
}

pub struct PlaybackJob {
    pub generation: u64,
    #[allow(dead_code)]
    pub cache_epoch: u64,
    pub path: PathBuf,
    pub recipe: StudioRecipe,
    pub config: VideoRenderConfig,
    pub start_frame: u64,
    pub end_frame_exclusive: Option<u64>,
    pub loop_range_start: u64,
    pub loop_playback: bool,
    pub fps: f64,
    pub engine: Arc<StudioEngine>,
    pub store: UserStore,
    pub cancel: Arc<AtomicBool>,
}

pub type StripThumbJob = (u64, PathBuf, MediaKind, WorkingColorSpace);

#[derive(Clone)]
pub struct WorkerHub {
    pub preview_slot: Arc<(Mutex<Option<PreviewJob>>, Condvar)>,
    pub film_thumb_slot: Arc<(Mutex<Option<FilmThumbJob>>, Condvar)>,
    pub preset_thumb_slot: Arc<(Mutex<std::collections::VecDeque<PresetThumbJob>>, Condvar)>,
    pub strip_thumb_tx: Sender<StripThumbJob>,
    pub video_preview_slot: Arc<(Mutex<Option<VideoPreviewJob>>, Condvar)>,
    pub playback_slot: Arc<(Mutex<Option<PlaybackJob>>, Condvar)>,
}

impl WorkerHub {
    pub fn spawn(app: AppHandle, backend: AppBackend, engine: Arc<StudioEngine>, data_dir: PathBuf) -> Self {
        let preview_slot: Arc<(Mutex<Option<PreviewJob>>, Condvar)> =
            Arc::new((Mutex::new(None), Condvar::new()));
        let film_thumb_slot: Arc<(Mutex<Option<FilmThumbJob>>, Condvar)> =
            Arc::new((Mutex::new(None), Condvar::new()));
        let preset_thumb_slot: Arc<(Mutex<std::collections::VecDeque<PresetThumbJob>>, Condvar)> =
            Arc::new((Mutex::new(std::collections::VecDeque::new()), Condvar::new()));
        let video_preview_slot: Arc<(Mutex<Option<VideoPreviewJob>>, Condvar)> =
            Arc::new((Mutex::new(None), Condvar::new()));
        let playback_slot: Arc<(Mutex<Option<PlaybackJob>>, Condvar)> =
            Arc::new((Mutex::new(None), Condvar::new()));
        let (strip_thumb_tx, strip_thumb_rx) = mpsc::channel::<StripThumbJob>();

        // 1. Serialized photo preview worker (stage-checkpoint cache + cooperative cancel)
        {
            let slot = preview_slot.clone();
            let eng = engine.clone();
            let b = backend.clone();
            let app_h = app.clone();
            std::thread::Builder::new()
                .name("laterna-preview-worker".into())
                .spawn(move || {
                    let (lock, cvar) = &*slot;
                    let mut prepared = eng.prepare_render_with_stage_cache();
                    let mut last_epoch = 0u64;
                    loop {
                        let req = {
                            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                            while guard.is_none() {
                                guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                            }
                            guard.take().unwrap()
                        };
                        if req.cancel.load(Ordering::Relaxed) {
                            continue;
                        }
                        if req.cache_epoch != last_epoch {
                            prepared.clear_cache();
                            last_epoch = req.cache_epoch;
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
                            Ok(Ok(Some(res))) if !req.cancel.load(Ordering::Relaxed) => {
                                let w = res.linear_rec2020.width;
                                let h = res.linear_rec2020.height;
                                let rgba = encode_linear_rec2020_to_u8_rgba(
                                    &res.linear_rec2020,
                                    WorkingColorSpace::Srgb,
                                );
                                let histogram = compute_histogram(&rgba);
                                if let Ok(mut blobs) = b.blobs.write() {
                                    blobs.processed_rgba = Some((req.generation, w, h, rgba));
                                }
                                if let Ok(mut c) = b.core.lock() {
                                    if req.generation >= c.processed_gen {
                                        c.processed_gen = req.generation;
                                        c.last_histogram = Some(histogram.clone());
                                        c.last_render_ms = Some(res.elapsed_ms);
                                        c.last_backend = res.backend_used.clone();
                                    }
                                }
                                let _ = app_h.emit(
                                    "preview-ready",
                                    PreviewReadyEvent {
                                        generation: req.generation,
                                        width: w,
                                        height: h,
                                        elapsed_ms: res.elapsed_ms,
                                        backend: res.backend_used,
                                        histogram,
                                    },
                                );
                            }
                            Ok(Err(e)) if !req.cancel.load(Ordering::Relaxed) => {
                                if let Ok(mut c) = b.core.lock() {
                                    c.error_message = Some(format!("{e:#}"));
                                }
                                let _ = app_h.emit("state-changed", ());
                            }
                            _ => {}
                        }
                    }
                })
                .expect("spawn preview worker");
        }

        // 2. CPU-only film thumbnail worker (zero GPU contention)
        {
            let slot = film_thumb_slot.clone();
            let b = backend.clone();
            let app_h = app.clone();
            let dd = data_dir.clone();
            std::thread::Builder::new()
                .name("laterna-film-thumb-worker".into())
                .spawn(move || {
                    let Ok(cpu_eng) = StudioEngine::new_cpu_only(&dd) else {
                        return;
                    };
                    let mut prepared = cpu_eng.prepare_render();
                    let (lock, cvar) = &*slot;
                    loop {
                        let req = {
                            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                            while guard.is_none() {
                                guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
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
                                let rgba = encode_linear_rec2020_to_u8_rgba(
                                    &rendered,
                                    WorkingColorSpace::Srgb,
                                );
                                let bmp = rgba_to_bmp(rendered.width, rendered.height, &rgba);
                                if let Ok(mut blobs) = b.blobs.write() {
                                    blobs
                                        .film_thumbs_bmp
                                        .insert(film.id.clone(), (req.generation, bmp));
                                }
                                if let Ok(mut c) = b.core.lock() {
                                    if req.generation == c.film_thumb_gen {
                                        c.film_thumb_gens.insert(film.id.clone(), req.generation);
                                    }
                                }
                                let _ = app_h.emit(
                                    "film-thumb-ready",
                                    FilmThumbReadyEvent {
                                        generation: req.generation,
                                        profile_id: film.id.clone(),
                                    },
                                );
                            }
                        }
                    }
                })
                .expect("spawn film thumb worker");
        }

        // 2b. Lazy on-demand CPU preset thumbnail worker (paper, scanner, leak, scratch, texture)
        {
            let slot = preset_thumb_slot.clone();
            let b = backend.clone();
            let app_h = app.clone();
            let dd = data_dir.clone();
            std::thread::Builder::new()
                .name("laterna-preset-thumb-worker".into())
                .spawn(move || {
                    let Ok(cpu_eng) = StudioEngine::new_cpu_only(&dd) else {
                        return;
                    };
                    let mut prepared = cpu_eng.prepare_render();
                    let (lock, cvar) = &*slot;
                    loop {
                        let req = {
                            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                            while guard.is_empty() {
                                guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                            }
                            guard.pop_front().unwrap()
                        };
                        if req.cancel.load(Ordering::Relaxed) {
                            continue;
                        }
                        let emit_bmp = |kind: &str, id: &str, img: &ImageBuf, generation: u64| {
                            let rgba = encode_linear_rec2020_to_u8_rgba(img, WorkingColorSpace::Srgb);
                            let bmp = rgba_to_bmp(img.width, img.height, &rgba);
                            if let Ok(mut blobs) = b.blobs.write() {
                                blobs
                                    .preset_thumbs_bmp
                                    .insert((kind.to_string(), id.to_string()), (generation, bmp));
                            }
                            if let Ok(mut c) = b.core.lock() {
                                if c.active_session_id == req.session_id {
                                    c.preset_thumb_gens
                                        .entry(kind.to_string())
                                        .or_default()
                                        .insert(id.to_string(), generation);
                                }
                            }
                            let _ = app_h.emit(
                                "preset-thumb-ready",
                                PresetThumbReadyEvent {
                                    kind: kind.to_string(),
                                    id: id.to_string(),
                                    generation,
                                },
                            );
                        };
                        let overlay = req.store.spektrafilm_overlay_dir();
                        let overlay_opt = overlay.is_dir().then_some(overlay.as_path());
                        let (film_is_pos, film_is_bw) =
                            cpu_eng.resolve_film_traits(&req.recipe_base, overlay_opt);
                        match req.kind.as_str() {
                            "paper" => {
                                let thumb = spektrafilm_studio::engine::resize_max_dim(&req.base_thumb, 160);
                                let mut base = req.recipe_base.clone();
                                base.film_active = true;
                                base.scan_film = false;
                                base.force_print_positive = false;
                                if base.film_profile.is_empty() || film_is_pos {
                                    base.film_profile = "kodak_portra_400".into();
                                }
                                base.runtime.camera.auto_exposure = false;
                                base.runtime.film_render.grain.active = false;
                                base.runtime.film_render.halation.active = false;
                                base.vintage_bokeh.active = false;
                                base.creative_optics.active = false;
                                base.chromatic_aberration.active = false;
                                base.analog_defects.light_leaks.active = false;
                                base.analog_defects.scratches.active = false;
                                base.analog_defects.textures.active = false;
                                base.analog_video.enabled = false;
                                base.paper_frame.active = false;
                                base.double_exposure.active = false;
                                base.runtime.settings.rgb_to_raw_method = "mallett2019".into();
                                for paper in &req.print_catalog {
                                    if req.cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let mut rec = base.clone();
                                    rec.print_profile = Some(paper.id.clone());
                                    if let Ok(Some(res)) = prepared.render_image(
                                        &thumb,
                                        &rec,
                                        &req.store,
                                        None,
                                        Some(ExportBackend::CpuF64),
                                        None,
                                        Some(&req.cancel),
                                    ) {
                                        emit_bmp("paper", &paper.id, &res.linear_rec2020, req.generation);
                                    }
                                }
                            }
                            "scanner" => {
                                let thumb = spektrafilm_studio::engine::resize_max_dim(&req.base_thumb, 160);
                                for p in spektrafilm_studio::scanner_presets() {
                                    if req.cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let mut img = thumb.clone();
                                    if p.lens_blur > 0.01 {
                                        img = spektrafilm_math::gaussian::gaussian_blur(&img, p.lens_blur * 0.75);
                                    }
                                    spektrafilm_studio::scanner_fx::apply_scanner_light_noise_in_place(
                                        &mut img,
                                        &p.scanner_fx,
                                        0,
                                        0,
                                    );
                                    emit_bmp("scanner", &p.id, &img, req.generation);
                                }
                            }
                            "leak" => {
                                let thumb = spektrafilm_studio::engine::resize_max_dim(&req.base_thumb, 160);
                                let coord = spektrafilm_studio::FullFrameCoord::full(thumb.width, thumb.height);
                                for p in spektrafilm_studio::light_leak_presets() {
                                    if req.cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let mut img = thumb.clone();
                                    let params = spektrafilm_studio::analog_defects::evaluate_light_leak_at_time(
                                        &p.params,
                                        0.85,
                                    );
                                    spektrafilm_studio::analog_defects::apply_light_leaks_in_place(
                                        &mut img,
                                        &params,
                                        coord,
                                    );
                                    emit_bmp("leak", &p.id, &img, req.generation);
                                }
                            }
                            "scratch" => {
                                let thumb = spektrafilm_studio::engine::resize_max_dim(&req.base_thumb, 192);
                                let coord = spektrafilm_studio::FullFrameCoord::full(thumb.width, thumb.height);
                                for p in spektrafilm_studio::scratch_presets() {
                                    if req.cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let mut img = thumb.clone();
                                    spektrafilm_studio::analog_defects::apply_scratches_and_dust_in_place(
                                        &mut img,
                                        &p.params,
                                        film_is_pos,
                                        film_is_bw,
                                        coord,
                                    );
                                    emit_bmp("scratch", &p.id, &img, req.generation);
                                }
                            }
                            "texture" => {
                                let thumb = spektrafilm_studio::engine::resize_max_dim(&req.base_thumb, 192);
                                let coord = spektrafilm_studio::FullFrameCoord::full(thumb.width, thumb.height);
                                for p in spektrafilm_studio::texture_presets() {
                                    if req.cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let mut img = thumb.clone();
                                    spektrafilm_studio::analog_defects::apply_analog_textures_in_place(
                                        &mut img,
                                        &p.params,
                                        coord,
                                        film_is_bw,
                                    );
                                    emit_bmp("texture", &p.id, &img, req.generation);
                                }
                            }
                            _ => {}
                        }
                    }
                })
                .expect("spawn preset thumb worker");
        }

        // 3. Background strip thumbnail worker (photos + FFmpeg video frame 1)
        {
            let b = backend.clone();
            let app_h = app.clone();
            std::thread::Builder::new()
                .name("laterna-strip-thumb-worker".into())
                .spawn(move || {
                    while let Ok((session_id, path, kind, cs)) = strip_thumb_rx.recv() {
                        let bmp_opt = match kind {
                            MediaKind::Photo => load_image(&path, cs).ok().map(|loaded| {
                                let small = spektrafilm_studio::engine::resize_max_dim(
                                    &loaded.linear_rec2020,
                                    180,
                                );
                                let rgba = encode_linear_rec2020_to_u8_rgba(
                                    &small,
                                    WorkingColorSpace::Srgb,
                                );
                                rgba_to_bmp(small.width, small.height, &rgba)
                            }),
                            MediaKind::Video => probe_video_file(&path, None).ok().and_then(|_| {
                                let tmp = std::env::temp_dir().join(format!(
                                    "lm_tauri_strip_{}_{}.png",
                                    std::process::id(),
                                    session_id
                                ));
                                let tools = spektrafilm_video::FfmpegTools::discover(None).ok()?;
                                let mut cmd = std::process::Command::new(&tools.ffmpeg);
                                cmd.args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
                                    .arg(&path)
                                    .args(["-frames:v", "1", "-vf", "scale='min(180,iw)':-2"])
                                    .arg(&tmp);
                                #[cfg(windows)]
                                {
                                    use std::os::windows::process::CommandExt;
                                    cmd.creation_flags(0x0800_0000);
                                }
                                let ok = cmd.status().is_ok_and(|s| s.success());
                                let out = if ok {
                                    image::open(&tmp).ok().map(|dyn_img| {
                                        let rgba = dyn_img.to_rgba8();
                                        let (w, h) = rgba.dimensions();
                                        rgba_to_bmp(w, h, rgba.as_raw())
                                    })
                                } else {
                                    None
                                };
                                let _ = std::fs::remove_file(&tmp);
                                out
                            }),
                        };
                        if let Some(bmp) = bmp_opt {
                            let new_gen = {
                                let mut g = 1u64;
                                if let Ok(mut c) = b.core.lock() {
                                    if let Some(s) =
                                        c.sessions.iter_mut().find(|s| s.id == session_id)
                                    {
                                        s.strip_thumb_gen = s.strip_thumb_gen.wrapping_add(1).max(1);
                                        g = s.strip_thumb_gen;
                                    }
                                }
                                g
                            };
                            if let Ok(mut blobs) = b.blobs.write() {
                                blobs.strip_thumbs_bmp.insert(session_id, (new_gen, bmp));
                            }
                            let _ = app_h.emit(
                                "strip-thumb-ready",
                                StripThumbReadyEvent {
                                    session_id,
                                    generation: new_gen,
                                },
                            );
                        }
                    }
                })
                .expect("spawn strip thumb worker");
        }

        // 4. Serialized video preview worker
        {
            let slot = video_preview_slot.clone();
            let thumb_slot = film_thumb_slot.clone();
            let b = backend.clone();
            let app_h = app.clone();
            std::thread::Builder::new()
                .name("laterna-video-preview-worker".into())
                .spawn(move || {
                    let (lock, cvar) = &*slot;
                    let mut cached_clip_key: Option<String> = None;
                    let mut cached_look_key: Option<String> = None;
                    let mut last_epoch = 0u64;
                    let mut session: Option<PreparedVideoSession> = None;
                    loop {
                        let req = {
                            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                            while guard.is_none() {
                                guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                            }
                            guard.take().unwrap()
                        };
                        if req.cancel.load(Ordering::Relaxed) {
                            continue;
                        }
                        let clip_key = serde_json::to_string(&(
                            &req.path,
                            req.config.range.start_frame,
                            req.config.range.frame_count,
                        ))
                        .unwrap_or_default();
                        let look_key = serde_json::to_string(&(
                            &req.recipe,
                            &req.config.temporal,
                            req.config.max_dim,
                            req.config.fast_decode_scale,
                        ))
                        .unwrap_or_default();
                        let started = Instant::now();
                        let res = std::panic::catch_unwind(AssertUnwindSafe(|| {
                            if cached_clip_key.as_deref() != Some(clip_key.as_str())
                                || session.is_none()
                            {
                                let mut s = PreparedVideoSession::prepare(
                                    &req.path,
                                    &req.recipe,
                                    &req.config,
                                    &req.engine,
                                    &req.store,
                                )?;
                                s.set_post_film_cache(true);
                                session = Some(s);
                                cached_clip_key = Some(clip_key);
                                cached_look_key = Some(look_key);
                                last_epoch = req.cache_epoch;
                            } else if req.cache_epoch != last_epoch
                                || cached_look_key.as_deref() != Some(look_key.as_str())
                            {
                                let s = session.as_mut().unwrap();
                                if req.cache_epoch != last_epoch {
                                    s.clear_render_cache();
                                    last_epoch = req.cache_epoch;
                                }
                                s.update_look(&req.recipe, &req.config, &req.engine, &req.store)?;
                                cached_look_key = Some(look_key);
                            }
                            session
                                .as_mut()
                                .unwrap()
                                .render_source_frame(req.frame, Some(&req.cancel))
                        }));
                        if let Ok(Ok(Some(frame))) = res {
                            if !req.cancel.load(Ordering::Relaxed) {
                                let w = frame.image.width;
                                let h = frame.image.height;
                                let rgba = encode_linear_rec2020_to_u8_rgba(
                                    &frame.image,
                                    WorkingColorSpace::Srgb,
                                );
                                let histogram = compute_histogram(&rgba);
                                let amb_src = spektrafilm_studio::engine::resize_max_dim(&frame.image, 220);
                                let amb_rgba = encode_linear_rec2020_to_u8_rgba(&amb_src, WorkingColorSpace::Srgb);
                                let amb_bmp = rgba_to_bmp(amb_src.width, amb_src.height, &amb_rgba);
                                let elapsed = started.elapsed().as_millis() as u64;
                                if let Ok(mut blobs) = b.blobs.write() {
                                    blobs.processed_rgba = Some((req.generation, w, h, rgba));
                                    blobs.ambient_bmp = Some((req.generation, amb_bmp));
                                }
                                let (active_sid, need_film_thumbs) = if let Ok(mut c) = b.core.lock() {
                                    c.processed_gen = req.generation;
                                    c.ambient_gen = req.generation;
                                    c.last_histogram = Some(histogram.clone());
                                    if let Some(s) = c.active_session_mut() {
                                        s.video.last_preview_frame = Some(req.frame);
                                        s.video.last_preview_ms = Some(elapsed);
                                        s.video.last_preview_backend =
                                            Some(frame.backend_used.clone());
                                    }
                                    let sid = c.active_session_id;
                                    let need = sid.is_some() && c.film_thumb_session_id != sid;
                                    (sid, need)
                                } else {
                                    (None, false)
                                };
                                if need_film_thumbs {
                                    let thumb_base = Arc::new(spektrafilm_studio::engine::resize_max_dim(&frame.image, 224));
                                    let small = Arc::new(spektrafilm_studio::engine::resize_max_dim(&frame.image, 128));
                                    let orig_rgba = encode_linear_rec2020_to_u8_rgba(&small, WorkingColorSpace::Srgb);
                                    let orig_bmp = rgba_to_bmp(small.width, small.height, &orig_rgba);
                                    let thumb_job = if let Ok(mut c) = b.core.lock() {
                                        c.thumb_base = Some(thumb_base);
                                        c.cancel_film_thumbs.store(true, Ordering::Relaxed);
                                        let cancel = Arc::new(AtomicBool::new(false));
                                        c.cancel_film_thumbs = cancel.clone();
                                        c.film_thumb_gen = c.film_thumb_gen.wrapping_add(1).max(1);
                                        c.film_thumb_orig_gen = c.film_thumb_gen;
                                        c.film_thumb_session_id = active_sid;
                                        c.film_thumb_gens.clear();
                                        let priority_cat = c.film_category_priority.clone();
                                        let mut films = c.film_catalog.clone();
                                        films.sort_by_key(|f| {
                                            let in_cat = priority_cat == "all" || f.category_key() == priority_cat;
                                            let common = matches!(
                                                f.id.as_str(),
                                                "kodak_portra_400"
                                                    | "fujifilm_reala_100"
                                                    | "kodak_gold_200"
                                                    | "kodak_ektar_100"
                                                    | "fujifilm_velvia_50"
                                                    | "fujifilm_provia_100f"
                                                    | "cinestill_800t"
                                                    | "ilford_hp5_plus"
                                                    | "kodak_trix_400"
                                            );
                                            (
                                                if common { 0u8 } else { 1u8 },
                                                if in_cat { 0u8 } else { 1u8 },
                                                f.display_name.to_lowercase(),
                                            )
                                        });
                                        Some((
                                            c.film_thumb_orig_gen,
                                            FilmThumbJob {
                                                generation: c.film_thumb_gen,
                                                base_thumb: small,
                                                films,
                                                store: c.store.clone(),
                                                cancel,
                                            },
                                        ))
                                    } else {
                                        None
                                    };
                                    if let Some((orig_g, job)) = thumb_job {
                                        if let Ok(mut blobs) = b.blobs.write() {
                                            blobs.film_thumbs_bmp.clear();
                                            blobs.film_thumb_orig_bmp = Some((orig_g, orig_bmp));
                                        }
                                        let (lock, cvar) = &*thumb_slot;
                                        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
                                        *g = Some(job);
                                        cvar.notify_one();
                                        let _ = app_h.emit("state-changed", ());
                                    }
                                }
                                let _ = app_h.emit(
                                    "video-frame-ready",
                                    VideoFrameReadyEvent {
                                        generation: req.generation,
                                        frame: req.frame,
                                        width: w,
                                        height: h,
                                        elapsed_ms: elapsed,
                                        backend: frame.backend_used,
                                        histogram,
                                    },
                                );
                            }
                        } else if let Ok(Err(e)) = res {
                            if !req.cancel.load(Ordering::Relaxed) {
                                if let Ok(mut c) = b.core.lock() {
                                    c.error_message = Some(format!("{e:#}"));
                                }
                                let _ = app_h.emit("state-changed", ());
                            }
                        }
                    }
                })
                .expect("spawn video preview worker");
        }

        // 5. Video playback worker
        {
            let slot = playback_slot.clone();
            let b = backend.clone();
            let app_h = app.clone();
            std::thread::Builder::new()
                .name("laterna-video-playback".into())
                .spawn(move || {
                    let (lock, cvar) = &*slot;
                    loop {
                        let req = {
                            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                            while guard.is_none() {
                                guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                            }
                            guard.take().unwrap()
                        };
                        if req.cancel.load(Ordering::Relaxed) {
                            continue;
                        }
                        let frame_dur = Duration::from_secs_f64(1.0 / req.fps.max(1.0));
                        let mut start = req.start_frame;
                        let mut seq_gen = req.generation;
                        'play: loop {
                            let Ok(mut session) = PreparedVideoSession::prepare(
                                &req.path,
                                &req.recipe,
                                &req.config,
                                &req.engine,
                                &req.store,
                            ) else {
                                break 'play;
                            };
                            session.set_post_film_cache(false);
                            let mut last_frame = Instant::now() - frame_dur;
                            let end_opt = req.end_frame_exclusive;
                            let _ = session.render_sequence(
                                start,
                                end_opt.map(|e| e.saturating_sub(start).max(1)),
                                Some(&req.cancel),
                                |pf| {
                                    let now = Instant::now();
                                    let spent = now.duration_since(last_frame);
                                    if spent < frame_dur {
                                        std::thread::sleep(frame_dur - spent);
                                    }
                                    last_frame = Instant::now();
                                    seq_gen = seq_gen.wrapping_add(1);
                                    let w = pf.image.width;
                                    let h = pf.image.height;
                                    let rgba = encode_linear_rec2020_to_u8_rgba(
                                        &pf.image,
                                        WorkingColorSpace::Srgb,
                                    );
                                    let histogram = compute_histogram(&rgba);
                                    if let Ok(mut blobs) = b.blobs.write() {
                                        blobs.processed_rgba = Some((seq_gen, w, h, rgba));
                                    }
                                    if let Ok(mut c) = b.core.lock() {
                                        c.processed_gen = seq_gen;
                                        if let Some(s) = c.active_session_mut() {
                                            s.video.frame = pf.source_frame;
                                            s.video.last_preview_frame = Some(pf.source_frame);
                                        }
                                    }
                                    let _ = app_h.emit(
                                        "video-frame-ready",
                                        VideoFrameReadyEvent {
                                            generation: seq_gen,
                                            frame: pf.source_frame,
                                            width: w,
                                            height: h,
                                            elapsed_ms: 0,
                                            backend: pf.backend_used,
                                            histogram,
                                        },
                                    );
                                    !req.cancel.load(Ordering::Relaxed)
                                },
                            );
                            if !req.loop_playback || req.cancel.load(Ordering::Relaxed) {
                                break 'play;
                            }
                            start = req.loop_range_start;
                        }
                        if let Ok(mut c) = b.core.lock() {
                            if let Some(s) = c.active_session_mut() {
                                s.video.playing = false;
                            }
                        }
                        let _ = app_h.emit("playback-state", PlaybackStateEvent { playing: false });
                    }
                })
                .expect("spawn playback worker");
        }

        Self {
            preview_slot,
            film_thumb_slot,
            preset_thumb_slot,
            strip_thumb_tx,
            video_preview_slot,
            playback_slot,
        }
    }

    pub fn enqueue_preview(&self, backend: &AppBackend) {
        let job_opt = {
            let Ok(mut c) = backend.core.lock() else {
                return;
            };
            let Some(input) = c.preview_input.clone() else {
                return;
            };
            let Some(active) = c.active_session() else {
                return;
            };
            if active.media_kind != MediaKind::Photo {
                return;
            }
            let mut recipe = active.recipe.clone();
            let depth_map = active.depth_map.clone();
            c.cancel_preview.store(true, Ordering::Relaxed);
            let cancel = Arc::new(AtomicBool::new(false));
            c.cancel_preview = cancel.clone();
            c.preview_gen = c.preview_gen.wrapping_add(1).max(1);
            if c.crop_mode {
                recipe.crop.active = false;
            }
            Some(PreviewJob {
                generation: c.preview_gen,
                cache_epoch: c.preview_cache_epoch,
                input,
                recipe,
                store: c.store.clone(),
                depth_map,
                second_exposure: c.second_exposure_preview.clone(),
                cancel,
            })
        };
        if let Some(job) = job_opt {
            let (lock, cvar) = &*self.preview_slot;
            let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
            *g = Some(job);
            cvar.notify_one();
        }
    }

    pub fn enqueue_video_preview(&self, backend: &AppBackend) {
        let job_opt = {
            let Ok(mut c) = backend.core.lock() else {
                return;
            };
            let Some(active) = c.active_session() else {
                return;
            };
            if active.media_kind != MediaKind::Video || active.video.info.is_none() {
                return;
            }
            let mut recipe = active.recipe.clone();
            let mut cfg = active.video.preview_config();
            let path = active.path.clone();
            let frame = active.video.frame;
            c.cancel_video_preview.store(true, Ordering::Relaxed);
            let cancel = Arc::new(AtomicBool::new(false));
            c.cancel_video_preview = cancel.clone();
            c.video_preview_gen = c.video_preview_gen.wrapping_add(1).max(1);
            if c.crop_mode {
                recipe.crop.active = false;
            }
            if recipe.double_exposure.active {
                cfg.second_exposure = c.second_exposure_preview.clone();
            }
            Some(VideoPreviewJob {
                generation: c.video_preview_gen,
                cache_epoch: c.preview_cache_epoch,
                path,
                frame,
                recipe,
                config: cfg,
                engine: c.engine.clone(),
                store: c.store.clone(),
                cancel,
            })
        };
        if let Some(job) = job_opt {
            let (lock, cvar) = &*self.video_preview_slot;
            let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
            *g = Some(job);
            cvar.notify_one();
        }
    }

    pub fn enqueue_film_thumbs(&self, backend: &AppBackend, base_input: &ImageBuf) {
        let thumb_base = Arc::new(spektrafilm_studio::engine::resize_max_dim(base_input, 224));
        let small = Arc::new(spektrafilm_studio::engine::resize_max_dim(base_input, 128));
        let orig_rgba = encode_linear_rec2020_to_u8_rgba(&small, WorkingColorSpace::Srgb);
        let orig_bmp = rgba_to_bmp(small.width, small.height, &orig_rgba);

        let job_opt = {
            let Ok(mut c) = backend.core.lock() else {
                return;
            };
            c.thumb_base = Some(thumb_base);
            c.cancel_film_thumbs.store(true, Ordering::Relaxed);
            let cancel = Arc::new(AtomicBool::new(false));
            c.cancel_film_thumbs = cancel.clone();
            c.film_thumb_gen = c.film_thumb_gen.wrapping_add(1).max(1);
            c.film_thumb_orig_gen = c.film_thumb_gen;
            c.film_thumb_session_id = c.active_session_id;
            c.film_thumb_gens.clear();
            let priority_cat = c.film_category_priority.clone();
            let mut films = c.film_catalog.clone();
            films.sort_by_key(|f| {
                let in_cat = priority_cat == "all" || f.category_key() == priority_cat;
                let common = matches!(
                    f.id.as_str(),
                    "kodak_portra_400"
                        | "fujifilm_reala_100"
                        | "kodak_gold_200"
                        | "kodak_ektar_100"
                        | "fujifilm_velvia_50"
                        | "fujifilm_provia_100f"
                        | "cinestill_800t"
                        | "ilford_hp5_plus"
                        | "kodak_trix_400"
                );
                (
                    if common { 0u8 } else { 1u8 },
                    if in_cat { 0u8 } else { 1u8 },
                    f.display_name.to_lowercase(),
                )
            });
            if let Ok(mut blobs) = backend.blobs.write() {
                blobs.film_thumbs_bmp.clear();
                blobs.film_thumb_orig_bmp = Some((c.film_thumb_orig_gen, orig_bmp));
            }
            Some(FilmThumbJob {
                generation: c.film_thumb_gen,
                base_thumb: small,
                films,
                store: c.store.clone(),
                cancel,
            })
        };
        if let Some(job) = job_opt {
            let (lock, cvar) = &*self.film_thumb_slot;
            let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
            *g = Some(job);
            cvar.notify_one();
        }
    }

    pub fn enqueue_preset_thumbs(&self, backend: &AppBackend, kind: &str) {
        let job_opt = {
            let Ok(mut c) = backend.core.lock() else {
                return;
            };
            let Some(base_thumb) = c.thumb_base.clone() else {
                return;
            };
            if c.preset_thumb_session_id != c.active_session_id {
                c.preset_thumb_gens.clear();
                c.preset_thumb_session_id = c.active_session_id;
                c.cancel_preset_thumbs.store(true, Ordering::Relaxed);
                c.cancel_preset_thumbs = Arc::new(AtomicBool::new(false));
                if let Ok(mut blobs) = backend.blobs.write() {
                    blobs.preset_thumbs_bmp.clear();
                }
            }
            let cancel = c.cancel_preset_thumbs.clone();
            c.preset_thumb_gen = c.preset_thumb_gen.wrapping_add(1).max(1);
            Some(PresetThumbJob {
                session_id: c.active_session_id,
                kind: kind.to_string(),
                generation: c.preset_thumb_gen,
                base_thumb,
                recipe_base: c.current_recipe().clone(),
                print_catalog: c.print_catalog.clone(),
                store: c.store.clone(),
                cancel,
            })
        };
        if let Some(job) = job_opt {
            let (lock, cvar) = &*self.preset_thumb_slot;
            let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
            g.retain(|j| j.kind != job.kind);
            g.push_back(job);
            cvar.notify_one();
        }
    }

    pub fn enqueue_strip_thumb(&self, session_id: u64, path: PathBuf, kind: MediaKind, cs: WorkingColorSpace) {
        let _ = self.strip_thumb_tx.send((session_id, path, kind, cs));
    }
}
