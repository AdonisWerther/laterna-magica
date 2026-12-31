use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;
use spektrafilm_lut::{LutColorSpace, sanitize_lumix_filename};
use spektrafilm_studio::{
    BokehPreset, CaPreset, CURRENT_APP_VERSION, CropAspectInfo, CropAspectPreset,
    CropOrientation, CropParams, DepthMapBuf, DepthSource,
    DoubleExposurePreset, ExportBackend, FilmFormatPreset,
    HalationPreset, LATERNA_GITHUB_REPO, LightLeakPreset, PaperFramePreset, ReferenceMatchOptions,
    ReferenceTransferControls, ScannerPreset, ScratchPreset, StarterLook, StudioRecipe,
    TexturePreset, ToningPreset, WorkingColorSpace, WorkflowMode, analyze_reference_image,
    bokeh_presets, ca_presets, check_github_latest_release, check_latest_app_release,
    crop_aspect_presets, double_exposure_presets, download_and_install_release,
    download_and_stage_windows_update, encode_linear_rec2020_to_u8_rgba, film_format_presets,
    frame_presets, halation_presets, import_profile_json, import_spektrafilm_archive,
    import_spektrafilm_directory, is_allowed_github_url, launch_windows_update_and_exit,
    light_leak_presets, load_image, match_reference_look, render_image_tiled_with_context,
    reset_overlay, rollback_overlay, rotate_image, save_image, scanner_presets, scratch_presets,
    starter_looks, texture_presets, toning_presets, tr, tr_fmt,
};
use spektrafilm_video::{probe_video_file, render_video_file};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, State, Window};

use crate::state::{
    AppBackend, DroppedFileKind, MediaKind, PREVIEW_MAX_DIM, UiPrefs, UiSnapshot,
    classify_file, crop_for_preset, default_video_export_dir, infer_format, load_i18n_dictionary,
    locate_f64_cli, pack_frame_rgba, parse_rotation_action, rgba_to_bmp,
};
use crate::workers::{PlaybackJob, PlaybackStateEvent, WorkerHub};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub version: String,
    pub snapshot: UiSnapshot,
    pub translations: HashMap<String, String>,
    pub film_formats: Vec<FilmFormatPreset>,
    pub bokeh_presets: Vec<BokehPreset>,
    pub ca_presets: Vec<CaPreset>,
    pub halation_presets: Vec<HalationPreset>,
    pub scanner_presets: Vec<ScannerPreset>,
    pub light_leak_presets: Vec<LightLeakPreset>,
    pub scratch_presets: Vec<ScratchPreset>,
    pub texture_presets: Vec<TexturePreset>,
    pub toning_presets: Vec<ToningPreset>,
    pub frame_presets: Vec<PaperFramePreset>,
    pub crop_aspects: Vec<CropAspectInfo>,
    pub starter_looks: Vec<StarterLook>,
    pub double_exposure_presets: Vec<DoubleExposurePreset>,
}

fn snap(backend: &AppBackend) -> Result<UiSnapshot, String> {
    let c = backend.core.lock().map_err(|e| e.to_string())?;
    let b = backend.blobs.read().map_err(|e| e.to_string())?;
    Ok(c.to_snapshot(&b))
}

fn emit_state(app: &AppHandle, backend: &AppBackend) {
    if let Ok(s) = snap(backend) {
        let _ = app.emit("state-snapshot", s);
    }
}

fn transform_depth_map(
    dm: &DepthMapBuf,
    rotation: spektrafilm_studio::Rotation90,
    crop: &CropParams,
) -> DepthMapBuf {
    let rotated = if !rotation.is_identity() {
        Some(spektrafilm_studio::crop::rotate_depth_map(dm, rotation))
    } else {
        None
    };
    let after_rot = rotated.as_ref().unwrap_or(dm);
    if crop.is_active() {
        spektrafilm_studio::crop::crop_depth_map(after_rot, crop)
    } else {
        after_rot.clone()
    }
}

fn sync_depth_preview_bmp(backend: &AppBackend) {
    let dm_opt = {
        let Ok(c) = backend.core.lock() else {
            return;
        };
        let Some(s) = c.active_session() else {
            return;
        };
        s.depth_map
            .as_ref()
            .map(|dm| transform_depth_map(dm, s.recipe.rotation, &s.recipe.crop))
    };
    if let Some(dm) = dm_opt {
        let rgba = spektrafilm_studio::auto_depth::depth_map_to_preview_rgba(&dm);
        let bmp = rgba_to_bmp(dm.width, dm.height, &rgba);
        if let Ok(mut c) = backend.core.lock() {
            c.depth_preview_gen = c.depth_preview_gen.wrapping_add(1).max(1);
            let dg = c.depth_preview_gen;
            if let Ok(mut blobs) = backend.blobs.write() {
                blobs.depth_preview_bmp = Some((dg, bmp));
            }
        }
    } else if let Ok(mut c) = backend.core.lock() {
        c.depth_preview_gen = 0;
        if let Ok(mut blobs) = backend.blobs.write() {
            blobs.depth_preview_bmp = None;
        }
    }
}

fn sync_original_and_ambient(backend: &AppBackend, preview_input: &spektrafilm_math::image::ImageBuf, rotation: spektrafilm_studio::Rotation90) {
    let rotated = rotate_image(preview_input, rotation);
    let orig_rgba = encode_linear_rec2020_to_u8_rgba(&rotated, WorkingColorSpace::Srgb);
    let amb_small = spektrafilm_studio::engine::resize_max_dim(&rotated, 240);
    let amb_rgba = encode_linear_rec2020_to_u8_rgba(&amb_small, WorkingColorSpace::Srgb);
    let amb_bmp = rgba_to_bmp(amb_small.width, amb_small.height, &amb_rgba);
    if let Ok(mut c) = backend.core.lock() {
        c.original_gen = c.original_gen.wrapping_add(1).max(1);
        c.ambient_gen = c.ambient_gen.wrapping_add(1).max(1);
        c.original_rotation = rotation;
        if let Ok(mut blobs) = backend.blobs.write() {
            blobs.original_rgba = Some((c.original_gen, rotated.width, rotated.height, orig_rgba));
            blobs.ambient_bmp = Some((c.ambient_gen, amb_bmp));
        }
    }
}

pub fn open_media_paths_internal(
    paths: Vec<PathBuf>,
    app: &AppHandle,
    backend: &AppBackend,
    workers: &WorkerHub,
) {
    let mut expanded: Vec<PathBuf> = Vec::new();
    for p in paths {
        if p.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&p) {
                let mut children: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|f| f.is_file())
                    .collect();
                children.sort();
                expanded.extend(children);
            }
        } else {
            expanded.push(p);
        }
    }

    let media_count = expanded
        .iter()
        .filter(|p| matches!(classify_file(p), DroppedFileKind::Image | DroppedFileKind::Video))
        .count();
    let mut first_to_activate: Option<(PathBuf, MediaKind)> = None;
    let mut deferred_thumbs: Vec<(u64, PathBuf, MediaKind, WorkingColorSpace)> = Vec::new();
    for path in expanded.into_iter().take(200) {
        match classify_file(&path) {
            DroppedFileKind::Image => {
                if first_to_activate.is_none() {
                    let has_active = backend
                        .core
                        .lock()
                        .ok()
                        .and_then(|c| c.active_session_id)
                        .is_some();
                    if !has_active || media_count == 1 {
                        if let Ok(mut c) = backend.core.lock() {
                            c.register_or_activate_session(path.clone(), MediaKind::Photo, true);
                        }
                        first_to_activate = Some((path, MediaKind::Photo));
                        continue;
                    }
                }
                let (sid, cs) = {
                    let Ok(mut c) = backend.core.lock() else {
                        continue;
                    };
                    let (id, _) = c.register_or_activate_session(path.clone(), MediaKind::Photo, false);
                    let cs = c
                        .current_recipe()
                        .input_color_space_override
                        .unwrap_or(c.current_recipe().export.output_color_space);
                    (id, cs)
                };
                deferred_thumbs.push((sid, path, MediaKind::Photo, cs));
            }
            DroppedFileKind::Video => {
                if first_to_activate.is_none() {
                    let has_active = backend
                        .core
                        .lock()
                        .ok()
                        .and_then(|c| c.active_session_id)
                        .is_some();
                    if !has_active || media_count == 1 {
                        if let Ok(mut c) = backend.core.lock() {
                            c.register_or_activate_session(path.clone(), MediaKind::Video, true);
                        }
                        first_to_activate = Some((path, MediaKind::Video));
                        continue;
                    }
                }
                let (sid, cs) = {
                    let Ok(mut c) = backend.core.lock() else {
                        continue;
                    };
                    let (id, _) = c.register_or_activate_session(path.clone(), MediaKind::Video, false);
                    let cs = c.current_recipe().export.output_color_space;
                    (id, cs)
                };
                deferred_thumbs.push((sid, path, MediaKind::Video, cs));
            }
            DroppedFileKind::Lut => {
                if let Ok(mut c) = backend.core.lock() {
                    match c.store.import_lut(&path) {
                        Ok(entry) => {
                            if let Some(s) = c.active_session_mut() {
                                s.recipe.lut.lut_id = Some(entry.id.clone());
                                s.recipe.lut.lut_name = Some(entry.display_name.clone());
                                s.recipe.lut.input_space = entry.detected_space;
                                if s.recipe.mode == WorkflowMode::Spektrafilm {
                                    s.recipe.mode = WorkflowMode::SpektrafilmPlusLut;
                                }
                            }
                            c.reload_catalogs();
                            c.status_message = format!("LUT imported: {}", entry.display_name);
                        }
                        Err(e) => c.error_message = Some(format!("{e:#}")),
                    }
                }
                workers.enqueue_preview(backend);
            }
            DroppedFileKind::Recipe => {
                if let Ok(raw) = std::fs::read_to_string(&path) {
                    if let Ok(mut rec) = StudioRecipe::from_json_str(&raw) {
                        rec.randomize_defect_seeds();
                        if let Ok(mut c) = backend.core.lock() {
                            let prev = c.current_recipe().clone();
                            if let Some(s) = c.active_session_mut() {
                                s.recipe = rec;
                            } else {
                                c.neutral_fallback_recipe = rec;
                            }
                            c.push_undo_snapshot(prev);
                        }
                        workers.enqueue_preview(backend);
                        emit_state(app, backend);
                        continue;
                    }
                }
                if let Ok(mut c) = backend.core.lock() {
                    let overlay = c.store.spektrafilm_overlay_dir();
                    match import_profile_json(&path, &overlay) {
                        Ok(sum) => {
                            c.reload_catalogs();
                            c.status_message = format!("Profile imported: {}", sum.display_name);
                        }
                        Err(e) => c.error_message = Some(format!("{e:#}")),
                    }
                }
            }
            DroppedFileKind::PresetBundle => {
                if let Ok(mut c) = backend.core.lock() {
                    match c.store.import_preset_bundle(&path) {
                        Ok(mut rec) => {
                            rec.randomize_defect_seeds();
                            let prev = c.current_recipe().clone();
                            if let Some(s) = c.active_session_mut() {
                                s.recipe = rec;
                            } else {
                                c.neutral_fallback_recipe = rec;
                            }
                            c.push_undo_snapshot(prev);
                            c.reload_catalogs();
                        }
                        Err(e) => c.error_message = Some(format!("{e:#}")),
                    }
                }
                workers.enqueue_preview(backend);
            }
            DroppedFileKind::SpektrafilmArchive => {
                if let Ok(mut c) = backend.core.lock() {
                    let overlay = c.store.spektrafilm_overlay_dir();
                    match import_spektrafilm_archive(&path, &overlay, None) {
                        Ok(rep) => {
                            c.reload_catalogs();
                            c.status_message = format!(
                                "Archive imported ({} profiles, {} assets)",
                                rep.profiles_imported, rep.assets_imported
                            );
                        }
                        Err(e) => c.error_message = Some(format!("{e:#}")),
                    }
                }
            }
            DroppedFileKind::Unsupported => {}
        }
    }

    if let Some((first_path, kind)) = first_to_activate {
        load_active_media_internal(first_path, kind, app.clone(), backend.clone(), workers.clone());
    }
    for (sid, p, k, cs) in deferred_thumbs {
        workers.enqueue_strip_thumb(sid, p, k, cs);
    }
    emit_state(app, backend);
}

pub fn load_active_media_internal(
    path: PathBuf,
    kind: MediaKind,
    app: AppHandle,
    backend: AppBackend,
    workers: WorkerHub,
) {
    let (sid, cs) = {
        let Ok(mut c) = backend.core.lock() else {
            return;
        };
        c.cancel_playback.store(true, Ordering::Relaxed);
        let (id, _) = c.register_or_activate_session(path.clone(), kind, true);
        let cs = c
            .current_recipe()
            .input_color_space_override
            .unwrap_or(c.current_recipe().export.output_color_space);
        c.error_message = None;
        let fname = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        c.status_message = format!("Lade {fname}…");
        (id, cs)
    };
    emit_state(&app, &backend);
    workers.enqueue_strip_thumb(sid, path.clone(), kind, cs);

    match kind {
        MediaKind::Photo => {
            std::thread::spawn(move || {
                match load_image(&path, cs) {
                    Ok(loaded) => {
                        let preview = Arc::new(spektrafilm_studio::engine::resize_max_dim(
                            &loaded.linear_rec2020,
                            PREVIEW_MAX_DIM,
                        ));
                        let loaded_arc = Arc::new(loaded);
                        let orig_rot = {
                            let Ok(mut c) = backend.core.lock() else {
                                return;
                            };
                            if let Some(s) = c.sessions.iter_mut().find(|s| s.id == sid) {
                                s.image_dims = Some((
                                    loaded_arc.metadata.original_width,
                                    loaded_arc.metadata.original_height,
                                ));
                                s.detected_icc = loaded_arc.metadata.detected_icc;
                            }
                            let rot = c
                                .sessions
                                .iter()
                                .find(|s| s.id == sid)
                                .map(|s| s.recipe.rotation)
                                .unwrap_or_default();
                            c.loaded_image = Some(loaded_arc.clone());
                            c.preview_input = Some(preview.clone());
                            c.push_photo_lru(sid, loaded_arc, preview.clone());
                            let fname = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                            c.status_message = format!("{fname}");
                            rot
                        };
                        sync_original_and_ambient(&backend, &preview, orig_rot);
                        // Also populate active photo's filmstrip thumb immediately from preview (0 extra decode)
                        let strip_small = spektrafilm_studio::engine::resize_max_dim(&preview, 180);
                        let strip_rgba = encode_linear_rec2020_to_u8_rgba(&strip_small, WorkingColorSpace::Srgb);
                        let strip_bmp = rgba_to_bmp(strip_small.width, strip_small.height, &strip_rgba);
                        let hist = {
                            let rot_orig = rotate_image(&preview, orig_rot);
                            let orig_rgba = encode_linear_rec2020_to_u8_rgba(&rot_orig, WorkingColorSpace::Srgb);
                            crate::state::compute_histogram(&orig_rgba)
                        };
                        let sg_opt = backend.core.lock().ok().and_then(|mut c| {
                            c.last_histogram = Some(hist);
                            c.sessions.iter_mut().find(|s| s.id == sid).map(|s| {
                                s.strip_thumb_gen = s.strip_thumb_gen.wrapping_add(1).max(1);
                                s.strip_thumb_gen
                            })
                        });
                        if let Some(sg) = sg_opt {
                            if let Ok(mut blobs) = backend.blobs.write() {
                                blobs.strip_thumbs_bmp.insert(sid, (sg, strip_bmp));
                            }
                        }
                        workers.enqueue_film_thumbs(&backend, &preview);
                        workers.enqueue_preview(&backend);
                        emit_state(&app, &backend);
                    }
                    Err(e) => {
                        if let Ok(mut c) = backend.core.lock() {
                            c.error_message = Some(format!("{e:#}"));
                        }
                        emit_state(&app, &backend);
                    }
                }
            });
        }
        MediaKind::Video => {
            if let Ok(mut c) = backend.core.lock() {
                c.cancel_preview.store(true, Ordering::Relaxed);
                c.original_gen = 0;
                c.processed_gen = 0;
                c.last_histogram = None;
                c.loaded_image = None;
                c.preview_input = None;
            }
            if let Ok(mut blobs) = backend.blobs.write() {
                blobs.original_rgba = None;
                blobs.processed_rgba = None;
            }
            emit_state(&app, &backend);
            std::thread::spawn(move || {
                if let Ok(mut c) = backend.core.lock() {
                    if let Some(s) = c.sessions.iter_mut().find(|s| s.id == sid) {
                        s.video.loading = true;
                        s.video.error = None;
                    }
                }
                emit_state(&app, &backend);
                match probe_video_file(&path, None) {
                    Ok(info) => {
                        if let Ok(mut c) = backend.core.lock() {
                            if let Some(s) = c.sessions.iter_mut().find(|s| s.id == sid) {
                                let was_clean = !s.is_dirty();
                                s.video.trim_in = 0;
                                s.video.trim_out = info.frame_count;
                                s.video.frame = 0;
                                s.video.loading = false;
                                s.video.info = Some(info);
                                s.image_dims = s.video.info.as_ref().map(|i| (i.width, i.height));
                                if was_clean {
                                    s.saved_snapshot = s.snapshot();
                                }
                            }
                            let fname = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                            c.status_message = fname;
                        }
                        workers.enqueue_video_preview(&backend);
                        emit_state(&app, &backend);
                    }
                    Err(e) => {
                        if let Ok(mut c) = backend.core.lock() {
                            if let Some(s) = c.sessions.iter_mut().find(|s| s.id == sid) {
                                s.video.loading = false;
                                s.video.error = Some(format!("{e:#}"));
                            }
                            c.error_message = Some(format!("{e:#}"));
                        }
                        emit_state(&app, &backend);
                    }
                }
            });
        }
    }
}

#[tauri::command]
pub fn bootstrap_state(backend: State<'_, AppBackend>) -> Result<BootstrapPayload, String> {
    let c = backend.core.lock().map_err(|e| e.to_string())?;
    let b = backend.blobs.read().map_err(|e| e.to_string())?;
    let translations = load_i18n_dictionary(&c.data_dir, c.lang());
    Ok(BootstrapPayload {
        version: CURRENT_APP_VERSION.into(),
        snapshot: c.to_snapshot(&b),
        translations,
        film_formats: film_format_presets(),
        bokeh_presets: bokeh_presets(),
        ca_presets: ca_presets(),
        halation_presets: halation_presets(),
        scanner_presets: scanner_presets(),
        light_leak_presets: light_leak_presets(),
        scratch_presets: scratch_presets(),
        texture_presets: texture_presets(),
        toning_presets: toning_presets(),
        frame_presets: frame_presets(),
        crop_aspects: crop_aspect_presets(),
        starter_looks: starter_looks(),
        double_exposure_presets: double_exposure_presets(),
    })
}

#[tauri::command]
pub fn get_snapshot(backend: State<'_, AppBackend>) -> Result<UiSnapshot, String> {
    snap(&backend)
}

#[tauri::command]
pub fn get_frame_rgba(kind: String, backend: State<'_, AppBackend>) -> Result<Response, String> {
    let blobs = backend.blobs.read().map_err(|e| e.to_string())?;
    let opt = match kind.as_str() {
        "processed" => blobs.processed_rgba.as_ref(),
        "original" => blobs.original_rgba.as_ref(),
        _ => None,
    };
    let Some((_, w, h, rgba)) = opt else {
        return Ok(Response::new(Vec::new()));
    };
    Ok(Response::new(pack_frame_rgba(*w, *h, rgba)))
}

#[tauri::command]
pub fn set_language(
    language: spektrafilm_studio::AppLanguage,
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<HashMap<String, String>, String> {
    let (data_dir, resolved) = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        c.prefs.language = language;
        let _ = c.prefs.save(&c.store.ui_theme_path());
        (c.data_dir.clone(), c.lang())
    };
    emit_state(&app, &backend);
    Ok(load_i18n_dictionary(&data_dir, resolved))
}

#[tauri::command]
pub fn update_ui_prefs(
    prefs: UiPrefs,
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        c.prefs = prefs;
        c.prefs.glass_opacity = c.prefs.glass_opacity.clamp(0.35, 0.96);
        c.prefs.ambient_bg_opacity = c.prefs.ambient_bg_opacity.clamp(0.0, 0.25);
        let _ = c.prefs.save(&c.store.ui_theme_path());
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub async fn open_media_dialog(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let lang = backend.core.lock().map_err(|e| e.to_string())?.lang();
    let filter_label = tr(lang, "dialog.filter_all_media").to_string();
    let b = backend.inner().clone();
    let w = workers.inner().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .add_filter(
                &filter_label,
                &[
                    "jpg", "jpeg", "png", "tif", "tiff", "webp", "avif", "heic", "heif", "jxl",
                    "exr", "hdr", "bmp", "gif", "tga", "qoi", "psd", "jp2", "j2k", "dpx", "pnm",
                    "ppm", "pgm", "rw2", "dng", "arw", "srf", "sr2", "cr2", "cr3", "crw", "nef",
                    "nrw", "orf", "ori", "raf", "pef", "ptx", "srw", "iiq", "3fr", "fff", "erf",
                    "mef", "mrw", "rwl", "x3f", "gpr", "kdc", "dcr", "mos", "raw", "ari", "mp4",
                    "mov", "mkv", "webm", "m4v", "avi", "mts", "m2ts", "ts", "mpg", "mpeg", "wmv",
                    "flv", "ogv", "3gp", "mxf", "vob", "y4m", "apng",
                ],
            )
            .add_filter("Alle Dateien (*.*)", &["*"])
            .pick_files()
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Some(paths) = picked {
        open_media_paths_internal(paths, &app, &b, &w);
    }
    Ok(())
}

#[tauri::command]
pub async fn open_folder_dialog(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let b = backend.inner().clone();
    let w = workers.inner().clone();
    let picked = tauri::async_runtime::spawn_blocking(move || rfd::FileDialog::new().pick_folder())
        .await
        .map_err(|e| e.to_string())?;
    if let Some(dir) = picked {
        open_media_paths_internal(vec![dir], &app, &b, &w);
    }
    Ok(())
}

#[tauri::command]
pub fn activate_session(
    session_id: u64,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let action = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        c.cancel_playback.store(true, Ordering::Relaxed);
        let Some((path, kind, rot)) = c
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .map(|s| (s.path.clone(), s.media_kind, s.recipe.rotation))
        else {
            return Ok(());
        };
        c.active_session_id = Some(session_id);
        c.crop_mode = false;
        c.depth_preview_gen = 0;
        c.depth_provider = None;
        c.preset_thumb_session_id = None;
        c.preset_thumb_gens.clear();
        c.cancel_preset_thumbs.store(true, Ordering::Relaxed);
        c.cancel_preset_thumbs = Arc::new(AtomicBool::new(false));
        if let Ok(mut blobs) = backend.blobs.write() {
            blobs.preset_thumbs_bmp.clear();
            blobs.depth_preview_bmp = None;
        }
        let lru_hit = c
            .photo_lru
            .iter()
            .find(|(id, _, _)| *id == session_id)
            .map(|(_, l, p)| (l.clone(), p.clone()));
        let has_video_info = c
            .sessions
            .iter()
            .find(|s| s.id == session_id)
            .is_some_and(|s| s.video.info.is_some());
        (path, kind, rot, lru_hit, has_video_info)
    };
    sync_depth_preview_bmp(&backend);
    let (path, kind, rot, lru_hit, has_video_info) = action;
    match kind {
        MediaKind::Photo => {
            if let Some((loaded, preview)) = lru_hit {
                if let Ok(mut c) = backend.core.lock() {
                    c.loaded_image = Some(loaded);
                    c.preview_input = Some(preview.clone());
                }
                sync_original_and_ambient(&backend, &preview, rot);
                workers.enqueue_film_thumbs(&backend, &preview);
                workers.enqueue_preview(&backend);
                emit_state(&app, &backend);
            } else {
                load_active_media_internal(path, kind, app, backend.inner().clone(), workers.inner().clone());
            }
        }
        MediaKind::Video => {
            if let Ok(mut c) = backend.core.lock() {
                c.cancel_preview.store(true, Ordering::Relaxed);
                c.original_gen = 0;
                c.processed_gen = 0;
                c.last_histogram = None;
                c.loaded_image = None;
                c.preview_input = None;
            }
            if let Ok(mut blobs) = backend.blobs.write() {
                blobs.original_rgba = None;
                blobs.processed_rgba = None;
            }
            if has_video_info {
                emit_state(&app, &backend);
                workers.enqueue_video_preview(&backend);
            } else {
                load_active_media_internal(path, kind, app, backend.inner().clone(), workers.inner().clone());
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub fn close_session(
    session_id: u64,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let next_to_load = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let Some(pos) = c.sessions.iter().position(|s| s.id == session_id) else {
            return Ok(());
        };
        let was_active = c.active_session_id == Some(session_id);
        c.sessions.remove(pos);
        c.photo_lru.retain(|(id, _, _)| *id != session_id);
        if let Ok(mut blobs) = backend.blobs.write() {
            blobs.strip_thumbs_bmp.remove(&session_id);
        }
        if !was_active {
            None
        } else if c.sessions.is_empty() {
            c.active_session_id = None;
            c.loaded_image = None;
            c.preview_input = None;
            c.depth_preview_gen = 0;
            c.depth_provider = None;
            c.preset_thumb_session_id = None;
            c.preset_thumb_gens.clear();
            c.cancel_preset_thumbs.store(true, Ordering::Relaxed);
            c.thumb_base = None;
            if let Ok(mut blobs) = backend.blobs.write() {
                blobs.processed_rgba = None;
                blobs.original_rgba = None;
                blobs.ambient_bmp = None;
                blobs.film_thumbs_bmp.clear();
                blobs.film_thumb_orig_bmp = None;
                blobs.preset_thumbs_bmp.clear();
                blobs.depth_preview_bmp = None;
            }
            c.processed_gen = 0;
            c.original_gen = 0;
            c.ambient_gen = 0;
            None
        } else {
            let next_pos = pos.min(c.sessions.len() - 1);
            let next = &c.sessions[next_pos];
            Some(next.id)
        }
    };
    if let Some(nid) = next_to_load {
        activate_session(nid, app, backend, workers)?;
    } else {
        emit_state(&app, &backend);
    }
    Ok(())
}

#[tauri::command]
pub fn set_session_meta(
    session_id: u64,
    rating: Option<u8>,
    flagged: Option<bool>,
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        if let Some(s) = c.sessions.iter_mut().find(|s| s.id == session_id) {
            if let Some(r) = rating {
                s.rating = r.min(5);
            }
            if let Some(f) = flagged {
                s.flagged = f;
            }
        }
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn toggle_batch_select(
    session_id: u64,
    shift_range: bool,
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        if shift_range {
            if let (Some(anchor), Some(ti)) = (
                c.last_batch_anchor_id,
                c.sessions.iter().position(|s| s.id == session_id),
            ) {
                if let Some(ai) = c.sessions.iter().position(|s| s.id == anchor) {
                    let lo = ai.min(ti);
                    let hi = ai.max(ti);
                    for s in &mut c.sessions[lo..=hi] {
                        s.batch_selected = true;
                    }
                    c.last_batch_anchor_id = Some(session_id);
                    drop(c);
                    emit_state(&app, &backend);
                    return Ok(());
                }
            }
        }
        if let Some(s) = c.sessions.iter_mut().find(|s| s.id == session_id) {
            s.batch_selected = !s.batch_selected;
            c.last_batch_anchor_id = Some(session_id);
        }
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn select_all_sessions(app: AppHandle, backend: State<'_, AppBackend>) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        for s in &mut c.sessions {
            s.batch_selected = true;
        }
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn clear_batch_selection(app: AppHandle, backend: State<'_, AppBackend>) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        for s in &mut c.sessions {
            s.batch_selected = false;
        }
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn sync_active_look_to_batch(
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<usize, String> {
    let count = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let n = c.sync_active_look_to_batch();
        if n > 0 {
            let cnt = n.to_string();
            c.status_message = tr_fmt(c.lang(), "status.batch_look_synced", &[("count", &cnt)]);
        }
        n
    };
    emit_state(&app, &backend);
    Ok(count)
}

#[tauri::command]
pub fn update_recipe(
    recipe: StudioRecipe,
    commit_undo: bool,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let (rot_changed, preview_input, is_video) = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let prev = c.current_recipe().clone();
        let rot = recipe.rotation;
        let rot_changed = rot != c.original_rotation;
        if let Some(s) = c.active_session_mut() {
            s.recipe = recipe;
        } else {
            c.neutral_fallback_recipe = recipe;
        }
        if commit_undo {
            c.push_undo_snapshot(prev);
        }
        let is_video = c.active_session().is_some_and(|s| s.media_kind == MediaKind::Video);
        let pi = c.preview_input.clone();
        (rot_changed.then_some(rot), pi, is_video)
    };
    if let (Some(rot), Some(pi)) = (rot_changed, preview_input) {
        sync_original_and_ambient(&backend, &pi, rot);
    }
    if is_video {
        workers.enqueue_video_preview(&backend);
    } else {
        workers.enqueue_preview(&backend);
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn select_film_profile(
    profile_id: String,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let is_video = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        c.select_film_on_active(&profile_id);
        c.active_session().is_some_and(|s| s.media_kind == MediaKind::Video)
    };
    if is_video {
        workers.enqueue_video_preview(&backend);
    } else {
        workers.enqueue_preview(&backend);
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn undo(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let (is_video, rot_sync, pi) = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let mut rot_sync = None;
        let orig_rot = c.original_rotation;
        if let Some(s) = c.active_session_mut() {
            if let Some(prev) = s.undo_stack.pop() {
                let cur = std::mem::replace(&mut s.recipe, prev);
                s.redo_stack.push(cur);
                if s.recipe.rotation != orig_rot {
                    rot_sync = Some(s.recipe.rotation);
                }
            }
        }
        let is_video = c.active_session().is_some_and(|s| s.media_kind == MediaKind::Video);
        (is_video, rot_sync, c.preview_input.clone())
    };
    if let (Some(rot), Some(pi)) = (rot_sync, pi) {
        sync_original_and_ambient(&backend, &pi, rot);
    }
    sync_depth_preview_bmp(&backend);
    if is_video {
        workers.enqueue_video_preview(&backend);
    } else {
        workers.enqueue_preview(&backend);
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn redo(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let (is_video, rot_sync, pi) = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let mut rot_sync = None;
        let orig_rot = c.original_rotation;
        if let Some(s) = c.active_session_mut() {
            if let Some(next) = s.redo_stack.pop() {
                let cur = std::mem::replace(&mut s.recipe, next);
                s.undo_stack.push(cur);
                if s.recipe.rotation != orig_rot {
                    rot_sync = Some(s.recipe.rotation);
                }
            }
        }
        let is_video = c.active_session().is_some_and(|s| s.media_kind == MediaKind::Video);
        (is_video, rot_sync, c.preview_input.clone())
    };
    if let (Some(rot), Some(pi)) = (rot_sync, pi) {
        sync_original_and_ambient(&backend, &pi, rot);
    }
    sync_depth_preview_bmp(&backend);
    if is_video {
        workers.enqueue_video_preview(&backend);
    } else {
        workers.enqueue_preview(&backend);
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn reset_module(
    module: String,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let (is_video, rot_sync, pi) = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        c.reset_module_on_active(&module);
        let rot_sync = (c.current_recipe().rotation != c.original_rotation)
            .then_some(c.current_recipe().rotation);
        let is_video = c.active_session().is_some_and(|s| s.media_kind == MediaKind::Video);
        (is_video, rot_sync, c.preview_input.clone())
    };
    if let (Some(rot), Some(pi)) = (rot_sync, pi) {
        sync_original_and_ambient(&backend, &pi, rot);
    }
    if is_video {
        workers.enqueue_video_preview(&backend);
    } else {
        workers.enqueue_preview(&backend);
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn rotate_90(
    direction: String,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let (is_video, rot, pi) = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let prev = c.current_recipe().clone();
        let next_rot = parse_rotation_action(&direction, prev.rotation);
        if let Some(s) = c.active_session_mut() {
            if prev.crop.is_active() {
                s.recipe.crop = match direction.as_str() {
                    "cw" => prev.crop.rotate_cw(),
                    "ccw" => prev.crop.rotate_ccw(),
                    _ => prev.crop,
                };
            }
            s.recipe.rotation = next_rot;
        }
        if c.crop_mode {
            c.crop_draft = match direction.as_str() {
                "cw" => c.crop_draft.rotate_cw(),
                "ccw" => c.crop_draft.rotate_ccw(),
                _ => c.crop_draft,
            };
        }
        c.push_undo_snapshot(prev);
        let is_video = c.active_session().is_some_and(|s| s.media_kind == MediaKind::Video);
        (is_video, next_rot, c.preview_input.clone())
    };
    if let Some(pi) = pi {
        sync_original_and_ambient(&backend, &pi, rot);
    }
    sync_depth_preview_bmp(&backend);
    if is_video {
        workers.enqueue_video_preview(&backend);
    } else {
        workers.enqueue_preview(&backend);
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn set_crop_mode(
    enabled: bool,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let is_video = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        c.crop_mode = enabled;
        if enabled {
            let cur = c.current_recipe().crop;
            c.crop_draft = if cur.is_active() {
                cur.sanitized()
            } else {
                CropParams {
                    active: true,
                    x0: 0.0,
                    y0: 0.0,
                    x1: 1.0,
                    y1: 1.0,
                    aspect: cur.aspect,
                    orientation: cur.orientation,
                }
            };
        }
        c.active_session().is_some_and(|s| s.media_kind == MediaKind::Video)
    };
    if is_video {
        workers.enqueue_video_preview(&backend);
    } else {
        workers.enqueue_preview(&backend);
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn set_crop_preset(
    aspect: CropAspectPreset,
    orientation: CropOrientation,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let is_video = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let dims = c
            .active_session()
            .and_then(|s| s.image_dims)
            .map(|(w, h)| c.current_recipe().rotation.rotated_dimensions(w, h))
            .unwrap_or((3, 2));
        let box_p = crop_for_preset(dims.0, dims.1, aspect, orientation, c.crop_draft);
        c.crop_draft = box_p;
        c.crop_mode = true;
        c.active_session().is_some_and(|s| s.media_kind == MediaKind::Video)
    };
    if is_video {
        workers.enqueue_video_preview(&backend);
    } else {
        workers.enqueue_preview(&backend);
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn apply_crop(
    crop: CropParams,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let is_video = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let mut s_crop = crop.sanitized();
        let trims = s_crop.x0 > 1e-4 || s_crop.y0 > 1e-4 || s_crop.x1 < 1.0 - 1e-4 || s_crop.y1 < 1.0 - 1e-4;
        s_crop.active = trims;
        if !trims {
            s_crop.x0 = 0.0;
            s_crop.y0 = 0.0;
            s_crop.x1 = 1.0;
            s_crop.y1 = 1.0;
        }
        let prev = c.current_recipe().clone();
        if let Some(s) = c.active_session_mut() {
            s.recipe.crop = s_crop;
        }
        c.crop_draft = s_crop;
        c.crop_mode = false;
        c.push_undo_snapshot(prev);
        c.active_session().is_some_and(|s| s.media_kind == MediaKind::Video)
    };
    sync_depth_preview_bmp(&backend);
    if is_video {
        workers.enqueue_video_preview(&backend);
    } else {
        workers.enqueue_preview(&backend);
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn reset_crop(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    apply_crop(CropParams::default(), app, backend, workers)
}

#[tauri::command]
pub fn apply_starter_look(
    look_id: String,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let Some(look) = starter_looks().into_iter().find(|l| l.id == look_id) else {
        return Ok(());
    };
    let is_video = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let prev = c.current_recipe().clone();
        let mut next = look.recipe;
        next.export = prev.export.clone();
        next.rotation = prev.rotation;
        next.crop = prev.crop;
        next.randomize_defect_seeds();
        if let Some(s) = c.active_session_mut() {
            s.recipe = next;
        } else {
            c.neutral_fallback_recipe = next;
        }
        c.push_undo_snapshot(prev);
        c.active_session().is_some_and(|s| s.media_kind == MediaKind::Video)
    };
    if is_video {
        workers.enqueue_video_preview(&backend);
    } else {
        workers.enqueue_preview(&backend);
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn save_preset(
    name: String,
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let mut rec = c.current_recipe().clone();
        if !name.trim().is_empty() {
            rec.name = name.trim().to_string();
        }
        let path = c.store.save_preset(&rec).map_err(|e| format!("{e:#}"))?;
        if let Some(s) = c.active_session_mut() {
            s.recipe.name = rec.name.clone();
            s.saved_snapshot = s.snapshot();
            s.selected_preset_id = path
                .file_name()
                .and_then(|f| f.to_str())
                .map(|f| f.trim_end_matches(".sfrecipe.json").to_string());
        }
        c.reload_catalogs();
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn load_preset(
    preset_id: String,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let is_video = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let mut rec = c.store.load_preset(&preset_id).map_err(|e| format!("{e:#}"))?;
        rec.randomize_defect_seeds();
        let prev = c.current_recipe().clone();
        if let Some(s) = c.active_session_mut() {
            s.recipe = rec;
            s.selected_preset_id = Some(preset_id);
        } else {
            c.neutral_fallback_recipe = rec;
        }
        c.push_undo_snapshot(prev);
        c.active_session().is_some_and(|s| s.media_kind == MediaKind::Video)
    };
    if is_video {
        workers.enqueue_video_preview(&backend);
    } else {
        workers.enqueue_preview(&backend);
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub async fn import_lut_dialog(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let b = backend.inner().clone();
    let w = workers.inner().clone();
    let picked = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .add_filter("LUT", &["cube", "vlt", "3dl", "csp", "look", "clf"])
            .pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Some(path) = picked {
        open_media_paths_internal(vec![path], &app, &b, &w);
    }
    Ok(())
}

#[tauri::command]
pub async fn export_lut_dialog(
    space: LutColorSpace,
    output_space: Option<WorkingColorSpace>,
    size: usize,
    format: Option<spektrafilm_lut::LutFileFormat>,
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    let (engine, recipe, store) = {
        let c = backend.core.lock().map_err(|e| e.to_string())?;
        (c.engine.clone(), c.current_recipe().clone(), c.store.clone())
    };
    let fmt = format.unwrap_or(spektrafilm_lut::LutFileFormat::Cube);
    let out_cs = output_space.unwrap_or(WorkingColorSpace::Srgb);
    let ext = fmt.extension();
    let fname = format!("{}.{ext}", sanitize_lumix_filename(&recipe.name));
    let Some(out) = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_file_name(&fname)
            .add_filter(&format!(".{ext} LUT"), &[ext])
            .save_file()
    })
    .await
    .map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    let b = backend.inner().clone();
    std::thread::spawn(move || {
        let res = engine.bake_universal_lut(&recipe, &store, space, out_cs, size.clamp(17, 65), fmt, &out);
        if let Ok(mut c) = b.core.lock() {
            match res {
                Ok(()) => c.status_message = format!("LUT gespeichert: {}", out.display()),
                Err(e) => c.error_message = Some(format!("{e:#}")),
            }
        }
        emit_state(&app, &b);
    });
    Ok(())
}

#[tauri::command]
pub async fn export_s9_lut_dialog(
    space: LutColorSpace,
    size: usize,
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    export_lut_dialog(
        space,
        Some(WorkingColorSpace::Srgb),
        size.clamp(17, 33),
        Some(spektrafilm_lut::LutFileFormat::Cube),
        app,
        backend,
    )
    .await
}

#[tauri::command]
pub async fn load_depth_map_dialog(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let Some(path) = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .add_filter("Depth Map", &["png", "jpg", "jpeg", "tif", "tiff"])
            .pick_file()
    })
    .await
    .map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    let dm = DepthMapBuf::from_image_file(&path).map_err(|e| format!("{e:#}"))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    if let Ok(mut c) = backend.core.lock() {
        c.depth_provider = Some("External Map".into());
        if let Some(s) = c.active_session_mut() {
            s.depth_map_path = Some(path);
            s.depth_map_name = Some(name);
            s.depth_map = Some(Arc::new(dm));
            s.recipe.vintage_bokeh.depth_source = DepthSource::ExternalMap;
            s.recipe.vintage_bokeh.active = true;
        }
    }
    sync_depth_preview_bmp(&backend);
    workers.enqueue_preview(&backend);
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn estimate_auto_depth(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let (img_opt, user_dir, session_id) = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        if c.depth_estimating {
            return Ok(());
        }
        let img = c
            .preview_input
            .clone()
            .or_else(|| c.loaded_image.as_ref().map(|l| Arc::new(l.linear_rec2020.clone())));
        let sid = c.active_session_id;
        if img.is_none() || sid.is_none() {
            return Err("Kein Foto geladen.".into());
        }
        c.depth_estimating = true;
        c.error_message = None;
        c.status_message = "KI-Tiefenkarte wird berechnet…".into();
        (img, c.store.root().to_path_buf(), sid.unwrap())
    };
    emit_state(&app, &backend);
    let b = backend.inner().clone();
    let w = workers.inner().clone();
    std::thread::spawn(move || {
        let res = spektrafilm_studio::auto_depth::estimate_auto_depth_with_onnx(
            &user_dir,
            &img_opt.unwrap(),
        );
        match res {
            Ok((dm, provider)) => {
                if let Ok(mut c) = b.core.lock() {
                    c.depth_estimating = false;
                    c.depth_provider = Some(provider.clone());
                    if let Some(s) = c.sessions.iter_mut().find(|s| s.id == session_id) {
                        let transformed = transform_depth_map(&dm, s.recipe.rotation, &s.recipe.crop);
                        let sampled = transformed.sample_bilinear(0.5, 0.5);
                        s.depth_map_name = Some(format!("KI ({provider})"));
                        s.depth_map_path = None;
                        s.depth_map = Some(Arc::new(dm));
                        s.recipe.vintage_bokeh.depth_source = DepthSource::AutoAi;
                        s.recipe.vintage_bokeh.invert_depth = true;
                        s.recipe.vintage_bokeh.focus_depth = 1.0 - sampled;
                        s.recipe.vintage_bokeh.active = true;
                    }
                    c.status_message = format!("KI-Tiefenkarte fertig ({provider})");
                }
                sync_depth_preview_bmp(&b);
                w.enqueue_preview(&b);
            }
            Err(e) => {
                if let Ok(mut c) = b.core.lock() {
                    c.depth_estimating = false;
                    c.error_message = Some(format!("{e:#}"));
                }
            }
        }
        emit_state(&app, &b);
    });
    Ok(())
}

#[tauri::command]
pub fn pick_focus_point(
    x: f32,
    y: f32,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let cx = x.clamp(0.0, 1.0);
    let cy = y.clamp(0.0, 1.0);
    if let Ok(mut c) = backend.core.lock() {
        let prev = c.current_recipe().clone();
        if let Some(s) = c.active_session_mut() {
            s.recipe.vintage_bokeh.focus_x = cx;
            s.recipe.vintage_bokeh.focus_y = cy;
            s.recipe.vintage_bokeh.active = true;
            if s.recipe.vintage_bokeh.depth_source != DepthSource::RadialZone {
                if let Some(ref dm) = s.depth_map {
                    let transformed = transform_depth_map(dm, s.recipe.rotation, &s.recipe.crop);
                    let raw = transformed.sample_bilinear(cx, cy);
                    s.recipe.vintage_bokeh.focus_depth = if s.recipe.vintage_bokeh.invert_depth {
                        1.0 - raw
                    } else {
                        raw
                    };
                }
            }
        }
        c.push_undo_snapshot(prev);
    }
    workers.enqueue_preview(&backend);
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn request_preset_thumbs(
    kind: String,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    if matches!(kind.as_str(), "paper" | "scanner" | "leak" | "scratch" | "texture") {
        workers.enqueue_preset_thumbs(&backend, &kind);
    }
    Ok(())
}

#[tauri::command]
pub fn clear_depth_map(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        c.depth_preview_gen = 0;
        c.depth_provider = None;
        if let Ok(mut blobs) = backend.blobs.write() {
            blobs.depth_preview_bmp = None;
        }
        if let Some(s) = c.active_session_mut() {
            s.depth_map_path = None;
            s.depth_map_name = None;
            s.depth_map = None;
            s.recipe.vintage_bokeh.depth_source = DepthSource::RadialZone;
        }
    }
    workers.enqueue_preview(&backend);
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub async fn load_reference_image_dialog(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let Some(path) = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .add_filter(
                "Reference Photo",
                &["jpg", "jpeg", "png", "tif", "tiff", "rw2", "dng", "arw", "cr2", "cr3", "nef", "orf"],
            )
            .pick_file()
    })
    .await
    .map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    run_reference_match(path, app, backend.inner().clone(), workers.inner().clone());
    Ok(())
}

#[tauri::command]
pub fn rerun_reference_match(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let path_opt = backend.core.lock().map_err(|e| e.to_string())?.reference_path.clone();
    if let Some(path) = path_opt {
        run_reference_match(path, app, backend.inner().clone(), workers.inner().clone());
    }
    Ok(())
}

fn run_reference_match(path: PathBuf, app: AppHandle, backend: AppBackend, workers: WorkerHub) {
    let (engine, store, target_buf) = {
        let Ok(mut c) = backend.core.lock() else {
            return;
        };
        c.reference_busy = true;
        c.reference_path = Some(path.clone());
        (c.engine.clone(), c.store.clone(), c.preview_input.clone())
    };
    emit_state(&app, &backend);
    std::thread::spawn(move || {
        let res = (|| -> anyhow::Result<_> {
            let loaded = load_image(&path, WorkingColorSpace::Srgb)?;
            let thumb_img = spektrafilm_studio::engine::resize_max_dim(&loaded.linear_rec2020, 220);
            let thumb_rgba = encode_linear_rec2020_to_u8_rgba(&thumb_img, WorkingColorSpace::Srgb);
            let thumb_bmp = rgba_to_bmp(thumb_img.width, thumb_img.height, &thumb_rgba);
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
            let sig = analyze_reference_image(&loaded.linear_rec2020, &name);
            let opts = ReferenceMatchOptions::default();
            let report = match_reference_look(
                &engine,
                &store,
                &sig,
                target_buf.as_deref(),
                &opts,
            )?;
            Ok((report, thumb_bmp))
        })();
        match res {
            Ok((report, bmp)) => {
                if let Ok(mut c) = backend.core.lock() {
                    c.reference_busy = false;
                    c.reference_report = Some(report);
                    c.ref_thumb_gen = c.ref_thumb_gen.wrapping_add(1).max(1);
                    let g = c.ref_thumb_gen;
                    if let Ok(mut blobs) = backend.blobs.write() {
                        blobs.ref_thumb_bmp = Some((g, bmp));
                    }
                    c.apply_match_candidate(0);
                }
                workers.enqueue_preview(&backend);
            }
            Err(e) => {
                if let Ok(mut c) = backend.core.lock() {
                    c.reference_busy = false;
                    c.error_message = Some(format!("{e:#}"));
                }
            }
        }
        emit_state(&app, &backend);
    });
}

#[tauri::command]
pub fn apply_match_candidate(
    index: usize,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        c.apply_match_candidate(index);
    }
    workers.enqueue_preview(&backend);
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn update_reference_controls(
    controls: ReferenceTransferControls,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        c.reference_controls = controls;
        if let Some(idx) = c.selected_match_index {
            c.apply_match_candidate(idx);
        } else {
            let f = c.reference_controls.color_fidelity.clamp(0.0, 1.0);
            if let Some(s) = c.active_session_mut() {
                if s.recipe.reference_grade.active {
                    s.recipe.reference_grade.strength = f;
                    s.recipe.reference_grade.active = f > 1e-4;
                }
            }
        }
    }
    workers.enqueue_preview(&backend);
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn clear_reference_grade(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        if let Some(s) = c.active_session_mut() {
            s.recipe.reference_grade.active = false;
        }
        c.reference_controls.color_fidelity = 0.0;
    }
    workers.enqueue_preview(&backend);
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn clear_reference_match(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        c.reference_path = None;
        c.reference_report = None;
        c.selected_match_index = None;
        c.reference_busy = false;
        c.ref_thumb_gen = 0;
        if let Some(s) = c.active_session_mut() {
            s.recipe.reference_grade.active = false;
        }
    }
    if let Ok(mut blobs) = backend.blobs.write() {
        blobs.ref_thumb_bmp = None;
    }
    workers.enqueue_preview(&backend);
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub async fn load_second_exposure_dialog(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let Some(path) = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .add_filter(
                "Second Exposure",
                &["jpg", "jpeg", "png", "tif", "tiff", "rw2", "dng", "arw", "cr2", "cr3", "nef", "orf"],
            )
            .pick_file()
    })
    .await
    .map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    let b = backend.inner().clone();
    let w = workers.inner().clone();
    std::thread::spawn(move || {
        match load_image(&path, WorkingColorSpace::Srgb) {
            Ok(loaded) => {
                let dims = (loaded.metadata.original_width, loaded.metadata.original_height);
                let prev_buf = Arc::new(spektrafilm_studio::engine::resize_max_dim(
                    &loaded.linear_rec2020,
                    PREVIEW_MAX_DIM,
                ));
                let thumb = spektrafilm_studio::engine::resize_max_dim(&loaded.linear_rec2020, 220);
                let thumb_rgba = encode_linear_rec2020_to_u8_rgba(&thumb, WorkingColorSpace::Srgb);
                let thumb_bmp = rgba_to_bmp(thumb.width, thumb.height, &thumb_rgba);
                if let Ok(mut c) = b.core.lock() {
                    c.second_exposure_path = Some(path);
                    c.second_exposure_dims = Some(dims);
                    c.second_exposure_loaded = Some(Arc::new(loaded));
                    c.second_exposure_preview = Some(prev_buf);
                    c.exp2_thumb_gen = c.exp2_thumb_gen.wrapping_add(1).max(1);
                    let g = c.exp2_thumb_gen;
                    if let Ok(mut blobs) = b.blobs.write() {
                        blobs.exp2_thumb_bmp = Some((g, thumb_bmp));
                    }
                    if let Some(s) = c.active_session_mut() {
                        s.recipe.double_exposure.active = true;
                    }
                }
                w.enqueue_preview(&b);
            }
            Err(e) => {
                if let Ok(mut c) = b.core.lock() {
                    c.error_message = Some(format!("{e:#}"));
                }
            }
        }
        emit_state(&app, &b);
    });
    Ok(())
}

#[tauri::command]
pub fn clear_second_exposure(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        c.second_exposure_path = None;
        c.second_exposure_dims = None;
        c.second_exposure_loaded = None;
        c.second_exposure_preview = None;
        c.exp2_thumb_gen = 0;
        if let Some(s) = c.active_session_mut() {
            s.recipe.double_exposure.active = false;
        }
    }
    if let Ok(mut blobs) = backend.blobs.write() {
        blobs.exp2_thumb_bmp = None;
    }
    workers.enqueue_preview(&backend);
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn update_video_state(
    frame: Option<u64>,
    trim_in: Option<u64>,
    trim_out: Option<Option<u64>>,
    temporal: Option<spektrafilm_video::TemporalParams>,
    preview_max_dim: Option<u32>,
    output_max_dim: Option<Option<u32>>,
    codec: Option<String>,
    crf: Option<u32>,
    encoder_preset: Option<String>,
    audio_copy: Option<bool>,
    parallel_encode: Option<bool>,
    use_hardware_encoder: Option<bool>,
    overwrite: Option<bool>,
    loop_enabled: Option<bool>,
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        c.cancel_playback.store(true, Ordering::Relaxed);
        if let Some(s) = c.active_session_mut() {
            s.video.playing = false;
            if let Some(f) = frame {
                s.video.frame = f;
            }
            if let Some(ti) = trim_in {
                s.video.trim_in = ti;
            }
            if let Some(to) = trim_out {
                s.video.trim_out = to;
            }
            if let Some(t) = temporal {
                s.video.temporal = t;
            }
            if let Some(pd) = preview_max_dim {
                s.video.preview_max_dim = pd.clamp(160, 2560);
            }
            if let Some(od) = output_max_dim {
                s.video.output_max_dim = od.map(|v| v.clamp(160, 4320));
            }
            if let Some(cd) = codec {
                s.video.codec = cd;
            }
            if let Some(q) = crf {
                s.video.crf = q.clamp(0, 51);
            }
            if let Some(ep) = encoder_preset {
                s.video.encoder_preset = ep;
            }
            if let Some(a) = audio_copy {
                s.video.audio_copy = a;
            }
            if let Some(p) = parallel_encode {
                s.video.parallel_encode = p;
            }
            if let Some(hw) = use_hardware_encoder {
                s.video.use_hardware_encoder = hw;
            }
            if let Some(ov) = overwrite {
                s.video.overwrite = ov;
            }
            if let Some(l) = loop_enabled {
                s.video.loop_enabled = l;
            }
        }
    }
    workers.enqueue_video_preview(&backend);
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn video_toggle_playback(
    app: AppHandle,
    backend: State<'_, AppBackend>,
    workers: State<'_, WorkerHub>,
) -> Result<(), String> {
    let job_opt = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let Some(s) = c.active_session() else {
            return Ok(());
        };
        if s.media_kind != MediaKind::Video || s.video.info.is_none() {
            return Ok(());
        }
        if s.video.playing {
            c.cancel_playback.store(true, Ordering::Relaxed);
            if let Some(sm) = c.active_session_mut() {
                sm.video.playing = false;
            }
            let _ = app.emit("playback-state", PlaybackStateEvent { playing: false });
            None
        } else {
            let info = s.video.info.clone().unwrap();
            let (trim_in, trim_out_opt) = s.video.clamped_trim();
            let total = s.video.total_frames().unwrap_or(1);
            let trim_out = trim_out_opt.unwrap_or(total).min(total).max(trim_in + 1);
            let path = s.path.clone();
            let recipe = s.recipe.clone();
            let config = s.video.preview_config();
            let start_frame = s.video.frame.clamp(trim_in, trim_out.saturating_sub(1));
            let loop_playback = s.video.loop_enabled;
            c.cancel_playback.store(true, Ordering::Relaxed);
            let cancel = Arc::new(AtomicBool::new(false));
            c.cancel_playback = cancel.clone();
            c.playback_gen = c.playback_gen.wrapping_add(1).max(1);
            let job = PlaybackJob {
                generation: c.playback_gen,
                cache_epoch: c.preview_cache_epoch,
                path,
                recipe,
                config,
                start_frame,
                end_frame_exclusive: Some(trim_out),
                loop_range_start: trim_in,
                loop_playback,
                fps: info.fps.as_f64(),
                engine: c.engine.clone(),
                store: c.store.clone(),
                cancel,
            };
            if let Some(sm) = c.active_session_mut() {
                sm.video.playing = true;
            }
            let _ = app.emit("playback-state", PlaybackStateEvent { playing: true });
            Some(job)
        }
    };
    if let Some(job) = job_opt {
        let (lock, cvar) = &*workers.playback_slot;
        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(job);
        cvar.notify_one();
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub async fn export_photo_dialog(
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    let (loaded, src_path, recipe, engine, store, data_dir, depth_path, depth_buf, exp2_path, exp2_buf, cancel) = {
        let c = backend.core.lock().map_err(|e| e.to_string())?;
        let Some(active) = c.active_session() else {
            return Ok(());
        };
        if active.media_kind != MediaKind::Photo {
            return Ok(());
        }
        let Some(loaded) = c.loaded_image.clone() else {
            return Ok(());
        };
        c.cancel_export.store(false, Ordering::Relaxed);
        (
            loaded,
            active.path.clone(),
            active.recipe.clone(),
            c.engine.clone(),
            c.store.clone(),
            c.data_dir.clone(),
            active.depth_map_path.clone(),
            active.depth_map.clone(),
            c.second_exposure_path.clone(),
            c.second_exposure_loaded.clone(),
            c.cancel_export.clone(),
        )
    };
    let stem = src_path.file_stem().and_then(|s| s.to_str()).unwrap_or("photo").to_string();
    let ext = recipe.export.format.extension().to_string();
    let Some(out_path) = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_file_name(format!("{stem}_analog.{ext}"))
            .save_file()
    })
    .await
    .map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    if let Ok(mut c) = backend.core.lock() {
        c.exporting = true;
        c.export_progress = 0.05;
    }
    emit_state(&app, &backend);
    let b = backend.inner().clone();
    std::thread::spawn(move || {
        let fmt = infer_format(&out_path, recipe.export.format);
        let mut rec = recipe.clone();
        rec.export.format = fmt;
        let res: anyhow::Result<()> = (|| -> anyhow::Result<()> {
            if rec.export.backend == ExportBackend::CpuF64 {
                if let Some(f64_bin) = locate_f64_cli() {
                    let tmp_ai_depth = if depth_path.is_none() {
                        if let Some(ref dm) = depth_buf {
                            let tp = std::env::temp_dir()
                                .join(format!("lm_ai_depth_{}.png", std::process::id()));
                            let u16_pixels: Vec<u16> = dm
                                .data
                                .iter()
                                .map(|&v| {
                                    let clamped = if v.is_finite() {
                                        v.clamp(0.0, 1.0)
                                    } else {
                                        0.0
                                    };
                                    (clamped * 65535.0).round() as u16
                                })
                                .collect();
                            let img_buf = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_raw(
                                dm.width,
                                dm.height,
                                u16_pixels,
                            )
                            .ok_or_else(|| anyhow::anyhow!("failed packing AI depth PNG"))?;
                            img_buf.save(&tp)?;
                            Some(tp)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let eff_depth_path = depth_path.as_deref().or(tmp_ai_depth.as_deref());
                    let sub_res = run_f64_subprocess(
                        &f64_bin,
                        &src_path,
                        &out_path,
                        &rec,
                        &data_dir,
                        store.root(),
                        eff_depth_path,
                        if rec.double_exposure.active {
                            exp2_path.as_deref()
                        } else {
                            None
                        },
                        &cancel,
                    );
                    if let Some(tp) = tmp_ai_depth {
                        let _ = std::fs::remove_file(tp);
                    }
                    sub_res
                } else {
                    let exp2 = if rec.double_exposure.active {
                        exp2_buf.as_ref().map(|l| &l.linear_rec2020)
                    } else {
                        None
                    };
                    let img = render_image_tiled_with_context(
                        &engine,
                        &loaded.linear_rec2020,
                        &rec,
                        &store,
                        2048,
                        0,
                        Some(ExportBackend::CpuF64),
                        depth_buf.as_deref(),
                        exp2,
                        Some(&cancel),
                        None,
                    )?;
                    save_image(&out_path, &img.linear_rec2020, &rec.export, &data_dir, Some(&loaded.metadata))?;
                    Ok(())
                }
            } else {
                let exp2 = if rec.double_exposure.active {
                    exp2_buf.as_ref().map(|l| &l.linear_rec2020)
                } else {
                    None
                };
                let img = render_image_tiled_with_context(
                    &engine,
                    &loaded.linear_rec2020,
                    &rec,
                    &store,
                    2048,
                    0,
                    Some(ExportBackend::GpuF32),
                    depth_buf.as_deref(),
                    exp2,
                    Some(&cancel),
                    None,
                )?;
                save_image(&out_path, &img.linear_rec2020, &rec.export, &data_dir, Some(&loaded.metadata))?;
                Ok(())
            }
        })();
        if let Ok(mut c) = b.core.lock() {
            c.exporting = false;
            c.export_progress = 0.0;
            match res {
                Ok(()) => {
                    if let Some(s) = c.active_session_mut() {
                        s.saved_snapshot = s.snapshot();
                    }
                    c.status_message = format!("Exportiert: {}", out_path.display());
                }
                Err(e) => c.error_message = Some(format!("{e:#}")),
            }
        }
        emit_state(&app, &b);
    });
    Ok(())
}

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
) -> anyhow::Result<()> {
    let tmp = std::env::temp_dir().join(format!("lm_tauri_f64_{}.sfrecipe.json", std::process::id()));
    std::fs::write(&tmp, recipe.to_json_pretty()?)?;
    let flag = |k: &str, p: &Path| {
        let mut s = OsString::from(k);
        s.push("=");
        s.push(p.as_os_str());
        s
    };
    let fmt_arg = recipe.export.format.cli_name();
    let mut cmd = Command::new(f64_bin);
    cmd.arg("render")
        .arg(flag("--input", input))
        .arg(flag("--output", output))
        .arg(flag("--recipe", &tmp))
        .args(["--format", fmt_arg, "--backend", "cpu-f64"])
        .arg(flag("--data-dir", data_dir))
        .arg(flag("--user-dir", user_dir))
        .args(["--overwrite", "--json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dp) = depth_map {
        cmd.arg(flag("--depth-map", dp));
    }
    if let Some(sp) = second_exposure {
        cmd.arg(flag("--second-exposure", sp));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn()?;
    let stderr_t = child.stderr.take().map(|mut s| {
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
            let _ = std::fs::remove_file(&tmp);
            anyhow::bail!("Export cancelled");
        }
        if let Some(status) = child.try_wait()? {
            let _ = std::fs::remove_file(&tmp);
            if status.success() {
                return Ok(());
            }
            let err = stderr_t.and_then(|h| h.join().ok()).unwrap_or_default();
            anyhow::bail!("spektrafilm-f64 failed ({status}): {}", err.trim());
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
}

#[tauri::command]
pub async fn export_video_dialog(
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    let (input, recipe, config, engine, store, cancel) = {
        let c = backend.core.lock().map_err(|e| e.to_string())?;
        c.cancel_playback.store(true, Ordering::Relaxed);
        let Some(s) = c.active_session() else {
            return Ok(());
        };
        if s.media_kind != MediaKind::Video {
            return Ok(());
        }
        c.cancel_export.store(false, Ordering::Relaxed);
        let mut cfg = s.video.export_config();
        if s.recipe.double_exposure.active {
            cfg.second_exposure = c
                .second_exposure_loaded
                .as_ref()
                .map(|l| Arc::new(l.linear_rec2020.clone()));
        }
        (
            s.path.clone(),
            s.recipe.clone(),
            cfg,
            c.engine.clone(),
            c.store.clone(),
            c.cancel_export.clone(),
        )
    };
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("clip").to_string();
    let ext = spektrafilm_video::VideoCodecPreset::from_codec_name(&config.encode.video_codec)
        .map(|p| p.extension())
        .unwrap_or("mp4");
    let Some(out) = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_directory(default_video_export_dir())
            .set_file_name(format!("{stem}_analog.{ext}"))
            .add_filter("Video", &[ext])
            .save_file()
    })
    .await
    .map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    if let Ok(mut c) = backend.core.lock() {
        c.exporting = true;
        c.export_progress = 0.0;
    }
    emit_state(&app, &backend);
    let b = backend.inner().clone();
    std::thread::spawn(move || {
        let mut cfg = config;
        cfg.overwrite = true;
        let b_p = b.clone();
        let app_p = app.clone();
        let res = render_video_file(&input, &out, &recipe, &cfg, &engine, &store, Some(&cancel), move |p| {
            if let Some(tot) = p.total_frames {
                if let Ok(mut c) = b_p.core.lock() {
                    c.export_progress = ((p.output_frame + 1) as f32 / tot.max(1) as f32).clamp(0.0, 1.0);
                }
                emit_state(&app_p, &b_p);
            }
        });
        if let Ok(mut c) = b.core.lock() {
            c.exporting = false;
            c.export_progress = 0.0;
            match res {
                Ok(_) => c.status_message = format!("Video exportiert: {}", out.display()),
                Err(e) => c.error_message = Some(format!("{e:#}")),
            }
        }
        emit_state(&app, &b);
    });
    Ok(())
}

#[tauri::command]
pub async fn export_selected_batch_dialog(
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    let (items, engine, store, cancel) = {
        let c = backend.core.lock().map_err(|e| e.to_string())?;
        let items: Vec<(PathBuf, StudioRecipe)> = c
            .sessions
            .iter()
            .filter(|s| s.batch_selected && s.media_kind == MediaKind::Photo)
            .map(|s| (s.path.clone(), s.recipe.clone()))
            .collect();
        c.cancel_export.store(false, Ordering::Relaxed);
        (items, c.engine.clone(), c.store.clone(), c.cancel_export.clone())
    };
    if items.is_empty() {
        return Ok(());
    }
    let Some(out_dir) = tauri::async_runtime::spawn_blocking(|| rfd::FileDialog::new().pick_folder())
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(());
    };
    if let Ok(mut c) = backend.core.lock() {
        c.exporting = true;
        c.export_progress = 0.0;
    }
    emit_state(&app, &backend);
    let b = backend.inner().clone();
    std::thread::spawn(move || {
        let total = items.len();
        let mut done = 0usize;
        for (i, (src, rec)) in items.into_iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("photo");
            let dst = out_dir.join(format!("{stem}_analog.{}", rec.export.format.extension()));
            let _ = engine.render_file_to_file(&src, &dst, &rec, &store, None, Some(rec.export.backend), true);
            done += 1;
            if let Ok(mut c) = b.core.lock() {
                c.export_progress = (i + 1) as f32 / total.max(1) as f32;
            }
            emit_state(&app, &b);
        }
        if let Ok(mut c) = b.core.lock() {
            c.exporting = false;
            c.export_progress = 0.0;
            c.status_message = format!("Batch fertig: {done}/{total}");
        }
        emit_state(&app, &b);
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_export(backend: State<'_, AppBackend>) -> Result<(), String> {
    if let Ok(c) = backend.core.lock() {
        c.cancel_export.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub fn check_app_update(app: AppHandle, backend: State<'_, AppBackend>) -> Result<(), String> {
    let b = backend.inner().clone();
    if let Ok(mut c) = b.core.lock() {
        c.app_update.phase = "checking".into();
        c.app_update.error = None;
    }
    emit_state(&app, &b);
    std::thread::spawn(move || {
        let res = check_latest_app_release(LATERNA_GITHUB_REPO, CURRENT_APP_VERSION);
        if let Ok(mut c) = b.core.lock() {
            match res {
                Ok(Some(rel)) => {
                    c.app_update.release = Some(rel);
                    c.app_update.phase = "available".into();
                }
                Ok(None) => {
                    c.app_update.release = None;
                    c.app_update.phase = "uptodate".into();
                }
                Err(e) => {
                    c.app_update.error = Some(format!("{e:#}"));
                    c.app_update.phase = "error".into();
                }
            }
        }
        emit_state(&app, &b);
    });
    Ok(())
}

#[tauri::command]
pub fn download_app_update(app: AppHandle, backend: State<'_, AppBackend>) -> Result<(), String> {
    let (rel_opt, user_dir, cancel) = {
        let c = backend.core.lock().map_err(|e| e.to_string())?;
        c.cancel_app_update.store(false, Ordering::Relaxed);
        (c.app_update.release.clone(), c.store.root().to_path_buf(), c.cancel_app_update.clone())
    };
    let Some(rel) = rel_opt else {
        return Ok(());
    };
    if let Ok(mut c) = backend.core.lock() {
        c.app_update.phase = "downloading".into();
        c.app_update.progress = 0.0;
    }
    emit_state(&app, &backend);
    let b = backend.inner().clone();
    std::thread::spawn(move || {
        let b_p = b.clone();
        let app_p = app.clone();
        let res = download_and_stage_windows_update(&rel, &user_dir, Some(&cancel), move |p| {
            if let Ok(mut c) = b_p.core.lock() {
                c.app_update.progress = p;
            }
            emit_state(&app_p, &b_p);
        });
        if let Ok(mut c) = b.core.lock() {
            match res {
                Ok(staged) => {
                    c.app_update.staged = Some(staged);
                    c.app_update.phase = "ready".into();
                }
                Err(e) => {
                    c.app_update.error = Some(format!("{e:#}"));
                    c.app_update.phase = "error".into();
                }
            }
        }
        emit_state(&app, &b);
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_app_update(backend: State<'_, AppBackend>) -> Result<(), String> {
    if let Ok(c) = backend.core.lock() {
        c.cancel_app_update.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub fn apply_app_update_and_restart(backend: State<'_, AppBackend>) -> Result<(), String> {
    let staged = backend
        .core
        .lock()
        .map_err(|e| e.to_string())?
        .app_update
        .staged
        .clone();
    if let (Some(staged), Some(install_dir)) = (staged, spektrafilm_studio::current_install_dir()) {
        launch_windows_update_and_exit(&staged, &install_dir, CURRENT_APP_VERSION)
            .map_err(|e| format!("{e:#}"))?;
        std::process::exit(0);
    }
    Ok(())
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    if is_allowed_github_url(&url, LATERNA_GITHUB_REPO) {
        #[cfg(windows)]
        let mut cmd = {
            use std::os::windows::process::CommandExt;
            let mut c = Command::new("cmd");
            c.args(["/C", "start", "", &url]);
            c.creation_flags(0x0800_0000);
            c
        };
        #[cfg(target_os = "macos")]
        let mut cmd = {
            let mut c = Command::new("open");
            c.arg(&url);
            c
        };
        #[cfg(not(any(windows, target_os = "macos")))]
        let mut cmd = {
            let mut c = Command::new("xdg-open");
            c.arg(&url);
            c
        };
        let _ = cmd.spawn();
    }
    Ok(())
}

#[tauri::command]
pub fn check_profile_update(app: AppHandle, backend: State<'_, AppBackend>) -> Result<(), String> {
    let (repo, b) = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        c.updater_busy = true;
        (c.updater_repo.clone(), backend.inner().clone())
    };
    emit_state(&app, &b);
    std::thread::spawn(move || {
        let res = check_github_latest_release(&repo);
        if let Ok(mut c) = b.core.lock() {
            c.updater_busy = false;
            match res {
                Ok(info) => {
                    c.updater_status = Some(format!("{} ({})", info.name, info.tag_name));
                    c.updater_remote = Some(info);
                }
                Err(e) => c.updater_status = Some(format!("{e:#}")),
            }
        }
        emit_state(&app, &b);
    });
    Ok(())
}

#[tauri::command]
pub fn install_profile_update(
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    let (_repo, remote, overlay, b) = {
        let mut c = backend.core.lock().map_err(|e| e.to_string())?;
        let Some(r) = c.updater_remote.clone() else {
            return Ok(());
        };
        c.updater_busy = true;
        (c.updater_repo.clone(), r, c.store.spektrafilm_overlay_dir(), backend.inner().clone())
    };
    emit_state(&app, &b);
    std::thread::spawn(move || {
        let res = download_and_install_release(&remote, &overlay);
        if let Ok(mut c) = b.core.lock() {
            c.updater_busy = false;
            match res {
                Ok(rep) => {
                    c.reload_catalogs();
                    c.updater_status = Some(format!(
                        "{} profiles, {} assets updated",
                        rep.profiles_imported, rep.assets_imported
                    ));
                }
                Err(e) => c.updater_status = Some(format!("{e:#}")),
            }
        }
        emit_state(&app, &b);
    });
    Ok(())
}

#[tauri::command]
pub fn rollback_profile_overlay(
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        let overlay = c.store.spektrafilm_overlay_dir();
        rollback_overlay(&overlay).map_err(|e| format!("{e:#}"))?;
        c.reload_catalogs();
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn reset_profile_overlay(
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        let overlay = c.store.spektrafilm_overlay_dir();
        reset_overlay(&overlay).map_err(|e| format!("{e:#}"))?;
        c.reload_catalogs();
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub async fn import_profile_dialog(
    kind: String,
    app: AppHandle,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    let kind_dlg = kind.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || match kind_dlg.as_str() {
        "json" => rfd::FileDialog::new().add_filter("Profile JSON", &["json"]).pick_file(),
        "zip" => rfd::FileDialog::new().add_filter("Archive ZIP", &["zip"]).pick_file(),
        "dir" => rfd::FileDialog::new().pick_folder(),
        _ => None,
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = picked else {
        return Ok(());
    };
    if let Ok(mut c) = backend.core.lock() {
        let overlay = c.store.spektrafilm_overlay_dir();
        let res = match kind.as_str() {
            "json" => import_profile_json(&path, &overlay).map(|s| s.display_name),
            "zip" => import_spektrafilm_archive(&path, &overlay, None)
                .map(|r| format!("{} profiles", r.profiles_imported)),
            _ => import_spektrafilm_directory(&path, &overlay)
                .map(|r| format!("{} profiles", r.profiles_imported)),
        };
        match res {
            Ok(msg) => {
                c.reload_catalogs();
                c.updater_status = Some(msg);
            }
            Err(e) => c.error_message = Some(format!("{e:#}")),
        }
    }
    emit_state(&app, &backend);
    Ok(())
}

#[tauri::command]
pub fn confirm_close_decision(
    decision: String,
    window: Window,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    match decision.as_str() {
        "save_and_quit" => {
            if let Ok(mut c) = backend.core.lock() {
                let rec = c.current_recipe().clone();
                let _ = c.store.save_preset(&rec);
                c.allow_close_now = true;
            }
            let _ = window.close();
        }
        "discard_and_quit" => {
            if let Ok(mut c) = backend.core.lock() {
                c.cancel_export.store(true, Ordering::Relaxed);
                c.cancel_playback.store(true, Ordering::Relaxed);
                c.allow_close_now = true;
            }
            let _ = window.close();
        }
        _ => {}
    }
    Ok(())
}

#[tauri::command]
pub fn set_film_category_priority(
    category: String,
    backend: State<'_, AppBackend>,
) -> Result<(), String> {
    if let Ok(mut c) = backend.core.lock() {
        c.film_category_priority = category;
    }
    Ok(())
}
