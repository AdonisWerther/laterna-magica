//! Android JNI bridge (`libspektrafilm_ffi.so`) exposing the full shared `spektrafilm-studio`
//! engine to the modular Kotlin / Jetpack Compose app (`de.spektrafilm.studio.NativeBridge`).
//!
//! Uses JSON envelopes for structured payloads so new analog controls and tabs never break ABI.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow};
use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jbyteArray, jfloat, jint, jlong, jstring};
use once_cell::sync::Lazy;
use serde::Serialize;
use spektrafilm_lut::{LutColorSpace, LutFileFormat};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    DepthMapBuf, DoubleExposureContext, ExportBackend, LoadedImage, PreparedStudioRender,
    ReferenceMatchCandidate, ReferenceMatchOptions, ReferenceTransferControls, StudioEngine,
    StudioRecipe, UserStore, WorkingColorSpace, analyze_reference_image, bokeh_presets, ca_presets,
    compose_matched_recipe, crop_aspect_presets, double_exposure_presets,
    encode_linear_rec2020_to_u8_rgba, film_format_presets, frame_presets, halation_presets,
    import_profile_json, import_spektrafilm_archive, light_leak_presets, load_image,
    lut_bake::bake_universal_lut, match_reference_look, read_overlay_manifest,
    render_image_tiled_with_context, reset_overlay, rollback_overlay, save_image, scanner_presets,
    scratch_presets, starter_looks, texture_presets, toning_presets,
};

struct BridgeSession {
    engine: Arc<StudioEngine>,
    prepared_render: Arc<Mutex<PreparedStudioRender>>,
    store: UserStore,
    loaded: Option<Arc<LoadedImage>>,
    depth_map: Option<Arc<DepthMapBuf>>,
    second_exposure: Option<Arc<LoadedImage>>,
    second_exposure_preview: Option<ImageBuf>,
    preview_source: Option<ImageBuf>,
    preview_source_max_dim: u32,
}

fn clear_prepared_render_cache() {
    let prepared = {
        let Ok(guard) = SESSION.lock() else {
            return;
        };
        guard.as_ref().map(|s| s.prepared_render.clone())
    };
    if let Some(p) = prepared {
        if let Ok(mut g) = p.lock() {
            g.clear_cache();
        }
    }
}

static SESSION: Lazy<Mutex<Option<BridgeSession>>> = Lazy::new(|| Mutex::new(None));
static EXPORT_PROGRESS_PER_MILLE: AtomicU32 = AtomicU32::new(0);
static EXPORT_CANCEL: AtomicBool = AtomicBool::new(false);

fn ok_json<T: Serialize>(value: &T) -> String {
    serde_json::json!({
        "ok": true,
        "data": value
    })
    .to_string()
}

fn err_json(err: impl std::fmt::Display) -> String {
    serde_json::json!({
        "ok": false,
        "error": format!("{err:#}")
    })
    .to_string()
}

fn build_catalog_payload(engine: &StudioEngine, store: &UserStore) -> Result<serde_json::Value> {
    let overlay = store.spektrafilm_overlay_dir();
    let overlay_opt = overlay.is_dir().then_some(overlay.as_path());
    let films = engine.list_film_profile_summaries(overlay_opt)?;
    let prints = engine.list_print_profile_summaries(overlay_opt)?;
    let presets = store.list_presets().unwrap_or_default();
    let luts = store.list_luts().unwrap_or_default();
    let manifest = read_overlay_manifest(&overlay);

    Ok(serde_json::json!({
        "has_gpu": engine.has_gpu(),
        "films": films,
        "prints": prints,
        "formats": film_format_presets(),
        "scanner_presets": scanner_presets(),
        "halation_presets": halation_presets(),
        "bokeh_presets": bokeh_presets(),
        "ca_presets": ca_presets(),
        "light_leak_presets": light_leak_presets(),
        "scratch_presets": scratch_presets(),
        "texture_presets": texture_presets(),
        "toning_presets": toning_presets(),
        "frame_presets": frame_presets(),
        "crop_aspect_presets": crop_aspect_presets(),
        "double_exposure_presets": double_exposure_presets(),
        "starter_looks": starter_looks(),
        "presets": presets,
        "luts": luts,
        "overlay_manifest": manifest,
    }))
}

/// Pure-Rust core API (unit-testable on host without a JVM!).
pub fn init_session(data_dir: &Path, user_dir: &Path) -> Result<serde_json::Value> {
    let engine = Arc::new(StudioEngine::new(data_dir)?);
    let prepared_render = Arc::new(Mutex::new(engine.prepare_render_with_stage_cache()));
    let store = UserStore::new(user_dir);
    let payload = build_catalog_payload(&engine, &store)?;
    let mut guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
    *guard = Some(BridgeSession {
        engine,
        prepared_render,
        store,
        loaded: None,
        depth_map: None,
        second_exposure: None,
        second_exposure_preview: None,
        preview_source: None,
        preview_source_max_dim: 0,
    });
    Ok(payload)
}

pub fn get_catalog() -> Result<serde_json::Value> {
    let guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
    let sess = guard.as_ref().ok_or_else(|| anyhow!("Spektrafilm engine not initialized"))?;
    build_catalog_payload(&sess.engine, &sess.store)
}

pub fn load_image_into_session(
    image_path: &Path,
    max_preview_dim: u32,
    fallback_cs: WorkingColorSpace,
) -> Result<serde_json::Value> {
    let loaded = load_image(image_path, fallback_cs)?;
    let preview_src = if max_preview_dim > 0 {
        spektrafilm_studio::engine::resize_max_dim(&loaded.linear_rec2020, max_preview_dim)
    } else {
        loaded.linear_rec2020.clone()
    };
    let meta = serde_json::json!({
        "width": loaded.metadata.original_width,
        "height": loaded.metadata.original_height,
        "preview_width": preview_src.width,
        "preview_height": preview_src.height,
        "detected_icc": loaded.metadata.detected_icc,
    });

    let mut guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
    let sess = guard.as_mut().ok_or_else(|| anyhow!("Spektrafilm engine not initialized"))?;
    sess.loaded = Some(Arc::new(loaded));
    sess.depth_map = None; // Always clear stale per-photo depth map when opening a new image
    sess.preview_source = Some(preview_src);
    sess.preview_source_max_dim = max_preview_dim;
    Ok(meta)
}

pub fn load_depth_map_into_session(path: &Path) -> Result<serde_json::Value> {
    let dm = DepthMapBuf::from_image_file(path)?;
    let meta = serde_json::json!({
        "width": dm.width,
        "height": dm.height,
    });
    let mut guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
    let sess = guard.as_mut().ok_or_else(|| anyhow!("Spektrafilm engine not initialized"))?;
    sess.depth_map = Some(Arc::new(dm));
    Ok(meta)
}

pub fn clear_depth_map_in_session() -> Result<serde_json::Value> {
    let mut guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
    let sess = guard.as_mut().ok_or_else(|| anyhow!("Spektrafilm engine not initialized"))?;
    sess.depth_map = None;
    Ok(serde_json::json!({ "cleared": true }))
}

pub fn load_second_exposure_into_session(
    image_path: &Path,
    max_preview_dim: u32,
    fallback_cs: WorkingColorSpace,
) -> Result<serde_json::Value> {
    let loaded = load_image(image_path, fallback_cs)?;
    let preview_src = if max_preview_dim > 0 {
        spektrafilm_studio::engine::resize_max_dim(&loaded.linear_rec2020, max_preview_dim)
    } else {
        loaded.linear_rec2020.clone()
    };
    let meta = serde_json::json!({
        "width": loaded.metadata.original_width,
        "height": loaded.metadata.original_height,
        "preview_width": preview_src.width,
        "preview_height": preview_src.height,
    });
    let mut guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
    let sess = guard.as_mut().ok_or_else(|| anyhow!("Spektrafilm engine not initialized"))?;
    sess.second_exposure = Some(Arc::new(loaded));
    sess.second_exposure_preview = Some(preview_src);
    Ok(meta)
}

pub fn clear_second_exposure_in_session() -> Result<serde_json::Value> {
    let mut guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
    let sess = guard.as_mut().ok_or_else(|| anyhow!("Spektrafilm engine not initialized"))?;
    sess.second_exposure = None;
    sess.second_exposure_preview = None;
    Ok(serde_json::json!({ "cleared": true }))
}

pub fn analyze_reference_in_session(
    reference_path: &Path,
    use_loaded_target: bool,
) -> Result<serde_json::Value> {
    let (engine, store, target_preview) = {
        let guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
        let sess = guard
            .as_ref()
            .ok_or_else(|| anyhow!("Spektrafilm engine not initialized"))?;
        let tgt = if use_loaded_target {
            sess.preview_source.clone()
        } else {
            None
        };
        (sess.engine.clone(), sess.store.clone(), tgt)
    };

    let ref_loaded = load_image(reference_path, WorkingColorSpace::Srgb)
        .with_context(|| format!("failed to load reference '{}'", reference_path.display()))?;
    let ref_name = reference_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("reference")
        .to_string();
    let sig = analyze_reference_image(&ref_loaded.linear_rec2020, &ref_name);
    drop(ref_loaded);

    let report = match_reference_look(
        &engine,
        &store,
        &sig,
        target_preview.as_ref(),
        &ReferenceMatchOptions::default(),
    )?;
    Ok(serde_json::to_value(report)?)
}

pub fn compose_matched_recipe_json(
    candidate_json: &str,
    controls_json: &str,
    current_recipe_json: &str,
) -> Result<String> {
    let candidate: ReferenceMatchCandidate = serde_json::from_str(candidate_json)
        .context("failed to parse ReferenceMatchCandidate JSON")?;
    let controls: ReferenceTransferControls = serde_json::from_str(controls_json)
        .context("failed to parse ReferenceTransferControls JSON")?;
    let current = StudioRecipe::from_json_str(current_recipe_json)
        .unwrap_or_else(|_| StudioRecipe::neutral_original());
    let composed = compose_matched_recipe(&candidate, &controls, &current);
    composed.to_json_pretty()
}

pub fn sample_depth_map_in_session(u: f32, v: f32) -> f32 {
    let Ok(guard) = SESSION.lock() else {
        return -1.0;
    };
    let Some(sess) = guard.as_ref() else {
        return -1.0;
    };
    match sess.depth_map.as_ref() {
        Some(dm) => dm.sample_bilinear(u, v),
        None => -1.0,
    }
}

/// Encode `[width_u32_le, height_u32_le, elapsed_ms_u32_le, RGBA8888...]` for fast zero-file Android Bitmap upload.
fn pack_rgba_packet(linear_rec2020: &ImageBuf, elapsed_ms: u32) -> Vec<u8> {
    let rgba = encode_linear_rec2020_to_u8_rgba(linear_rec2020, WorkingColorSpace::Srgb);
    let mut out = Vec::with_capacity(12 + rgba.len());
    out.extend_from_slice(&linear_rec2020.width.to_le_bytes());
    out.extend_from_slice(&linear_rec2020.height.to_le_bytes());
    out.extend_from_slice(&elapsed_ms.to_le_bytes());
    out.extend_from_slice(&rgba);
    out
}

pub fn get_original_preview_packet() -> Result<Vec<u8>> {
    let guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
    let sess = guard.as_ref().ok_or_else(|| anyhow!("not initialized"))?;
    let preview = sess
        .preview_source
        .as_ref()
        .ok_or_else(|| anyhow!("no image loaded"))?;
    Ok(pack_rgba_packet(preview, 0))
}

pub fn render_preview_packet(recipe_json: &str, max_preview_dim: u32) -> Result<Vec<u8>> {
    let recipe = StudioRecipe::from_json_str(recipe_json)?;
    let (prepared_render, store, preview_img, depth_map, second_exp) = {
        let mut guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
        let sess = guard.as_mut().ok_or_else(|| anyhow!("not initialized"))?;
        if sess.preview_source.is_none() || (max_preview_dim > 0 && sess.preview_source_max_dim != max_preview_dim) {
            let loaded = sess
                .loaded
                .as_ref()
                .ok_or_else(|| anyhow!("no image loaded"))?;
            let resized = if max_preview_dim > 0 {
                spektrafilm_studio::engine::resize_max_dim(&loaded.linear_rec2020, max_preview_dim)
            } else {
                loaded.linear_rec2020.clone()
            };
            sess.preview_source = Some(resized);
            sess.preview_source_max_dim = max_preview_dim;
        }
        (
            sess.prepared_render.clone(),
            sess.store.clone(),
            sess.preview_source.clone().unwrap(),
            sess.depth_map.clone(),
            sess.second_exposure_preview.clone(),
        )
    };

    let de_ctx = second_exp.as_ref().map(DoubleExposureContext::new);
    let mut prepared = prepared_render
        .lock()
        .map_err(|_| anyhow!("prepared render lock poisoned"))?;
    let res = prepared
        .render_image_with_context(
            &preview_img,
            &recipe,
            &store,
            None,
            Some(ExportBackend::GpuF32),
            depth_map.as_deref(),
            de_ctx.as_ref(),
            None,
            None,
        )?
        .ok_or_else(|| anyhow!("render unexpectedly cancelled"))?;
    Ok(pack_rgba_packet(&res.linear_rec2020, res.elapsed_ms as u32))
}

pub fn export_full_res(recipe_json: &str, output_path: &Path, tile_size: u32) -> Result<serde_json::Value> {
    let recipe = StudioRecipe::from_json_str(recipe_json)?;
    let (engine, store, loaded, depth_map, second_exp) = {
        let guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
        let sess = guard.as_ref().ok_or_else(|| anyhow!("not initialized"))?;
        let loaded = sess
            .loaded
            .clone()
            .ok_or_else(|| anyhow!("no image loaded"))?;
        (
            sess.engine.clone(),
            sess.store.clone(),
            loaded,
            sess.depth_map.clone(),
            sess.second_exposure.clone(),
        )
    };

    EXPORT_CANCEL.store(false, Ordering::Relaxed);
    EXPORT_PROGRESS_PER_MILLE.store(0, Ordering::Relaxed);

    let on_progress = |p: f32| {
        let permille = (p.clamp(0.0, 1.0) * 1000.0).round() as u32;
        EXPORT_PROGRESS_PER_MILLE.store(permille, Ordering::Relaxed);
    };

    // Tiled full-resolution render keeps Android peak GPU/CPU memory safe while guaranteeing
    // 100% original pixel dimensions!
    let effective_tile = if tile_size == 0 { 1536 } else { tile_size };
    let rendered = render_image_tiled_with_context(
        &engine,
        &loaded.linear_rec2020,
        &recipe,
        &store,
        effective_tile,
        64,
        None,
        depth_map.as_deref(),
        second_exp.as_ref().map(|l| &l.linear_rec2020),
        Some(&EXPORT_CANCEL),
        Some(&on_progress),
    )?;

    save_image(
        output_path,
        &rendered.linear_rec2020,
        &recipe.export,
        engine.data_dir(),
        Some(&loaded.metadata),
    )?;
    EXPORT_PROGRESS_PER_MILLE.store(1000, Ordering::Relaxed);

    Ok(serde_json::json!({
        "width": rendered.linear_rec2020.width,
        "height": rendered.linear_rec2020.height,
        "elapsed_ms": rendered.elapsed_ms,
        "backend_used": rendered.backend_used,
        "color_space": recipe.export.output_color_space.display_name(),
        "output_path": output_path.display().to_string(),
    }))
}

fn jstr(env: &mut JNIEnv, s: JString) -> Result<String> {
    env.get_string(&s)
        .map(|js| js.into())
        .context("failed to read Java string")
}

fn to_jstring(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s)
        .map(|js| js.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

// ============================================================================
// JNI Exports for `de.spektrafilm.studio.NativeBridge`
// ============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeInit(
    mut env: JNIEnv,
    _cls: JClass,
    data_dir: JString,
    user_dir: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let d = PathBuf::from(jstr(&mut env, data_dir)?);
        let u = PathBuf::from(jstr(&mut env, user_dir)?);
        let payload = init_session(&d, &u)?;
        Ok(ok_json(&payload))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeDefaultRecipeJson(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let json = StudioRecipe::neutral_original()
        .to_json_pretty()
        .unwrap_or_else(|_| "{}".to_string());
    to_jstring(&mut env, &json)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeGetCatalogJson(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let s = match get_catalog() {
        Ok(v) => ok_json(&v),
        Err(e) => err_json(e),
    };
    to_jstring(&mut env, &s)
}

fn parse_working_color_space(s: &str) -> WorkingColorSpace {
    match s.trim().to_ascii_lowercase().as_str() {
        "srgb" => WorkingColorSpace::Srgb,
        "display_p3" | "displayp3" | "p3" => WorkingColorSpace::DisplayP3,
        _ => WorkingColorSpace::AdobeRgb,
    }
}

fn parse_lut_color_space(s: &str) -> LutColorSpace {
    match s.trim().to_ascii_lowercase().as_str() {
        "vlog" | "v-log" | "v_log" => LutColorSpace::VLog,
        "slog3" | "s-log3" | "s_log3" => LutColorSpace::SLog3,
        "clog3" | "c-log3" | "c_log3" => LutColorSpace::CLog3,
        "nlog" | "n-log" | "n_log" => LutColorSpace::NLog,
        "flog2" | "f-log2" | "f_log2" => LutColorSpace::FLog2,
        "applelog" | "apple-log" | "apple_log" => LutColorSpace::AppleLog,
        "display_p3" | "displayp3" | "p3" => LutColorSpace::DisplayP3,
        "adobergb" | "adobe_rgb" | "adobe-rgb" => LutColorSpace::AdobeRgb,
        _ => LutColorSpace::Srgb,
    }
}

fn parse_lut_file_format(s: &str) -> LutFileFormat {
    match s.trim().to_ascii_lowercase().as_str() {
        "vlt" => LutFileFormat::Vlt,
        "3dl" | "dl3" => LutFileFormat::Dl3,
        "csp" => LutFileFormat::Csp,
        "look" => LutFileFormat::Look,
        "clf" => LutFileFormat::Clf,
        _ => LutFileFormat::Cube,
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeLoadImage(
    mut env: JNIEnv,
    _cls: JClass,
    image_path: JString,
    max_preview_dim: jint,
    fallback_color_space: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let p = PathBuf::from(jstr(&mut env, image_path)?);
        let cs_str = jstr(&mut env, fallback_color_space)?;
        let cs = parse_working_color_space(&cs_str);
        let meta = load_image_into_session(&p, max_preview_dim.max(0) as u32, cs)?;
        Ok(ok_json(&meta))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeGetOriginalPreviewRgba(
    env: JNIEnv,
    _cls: JClass,
) -> jbyteArray {
    match get_original_preview_packet() {
        Ok(bytes) => env
            .byte_array_from_slice(&bytes)
            .map(|a| a.into_raw())
            .unwrap_or(std::ptr::null_mut()),
        Err(_) => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeRenderPreviewRgba(
    mut env: JNIEnv,
    _cls: JClass,
    recipe_json: JString,
    max_preview_dim: jint,
) -> jbyteArray {
    let Ok(rjson) = jstr(&mut env, recipe_json) else {
        return std::ptr::null_mut();
    };
    match render_preview_packet(&rjson, max_preview_dim.max(0) as u32) {
        Ok(bytes) => env
            .byte_array_from_slice(&bytes)
            .map(|a| a.into_raw())
            .unwrap_or(std::ptr::null_mut()),
        Err(_) => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeExportFullRes(
    mut env: JNIEnv,
    _cls: JClass,
    recipe_json: JString,
    output_path: JString,
    tile_size: jint,
) -> jstring {
    let res = (|| -> Result<String> {
        let rjson = jstr(&mut env, recipe_json)?;
        let out = PathBuf::from(jstr(&mut env, output_path)?);
        let summary = export_full_res(&rjson, &out, tile_size.max(0) as u32)?;
        Ok(ok_json(&summary))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeGetExportProgress(
    _env: JNIEnv,
    _cls: JClass,
) -> jint {
    EXPORT_PROGRESS_PER_MILLE.load(Ordering::Relaxed) as jint
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeCancelExport(
    _env: JNIEnv,
    _cls: JClass,
) {
    EXPORT_CANCEL.store(true, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeImportLut(
    mut env: JNIEnv,
    _cls: JClass,
    src_path: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let p = PathBuf::from(jstr(&mut env, src_path)?);
        let guard = SESSION.lock().map_err(|_| anyhow!("lock poisoned"))?;
        let sess = guard.as_ref().ok_or_else(|| anyhow!("not initialized"))?;
        let entry = sess.store.import_lut(&p)?;
        drop(guard);
        clear_prepared_render_cache();
        Ok(ok_json(&entry))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeSavePreset(
    mut env: JNIEnv,
    _cls: JClass,
    recipe_json: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let rec = StudioRecipe::from_json_str(&jstr(&mut env, recipe_json)?)?;
        let guard = SESSION.lock().map_err(|_| anyhow!("lock poisoned"))?;
        let sess = guard.as_ref().ok_or_else(|| anyhow!("not initialized"))?;
        let path = sess.store.save_preset(&rec)?;
        Ok(ok_json(&serde_json::json!({ "path": path.display().to_string() })))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeLoadPreset(
    mut env: JNIEnv,
    _cls: JClass,
    preset_id: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let id = jstr(&mut env, preset_id)?;
        let guard = SESSION.lock().map_err(|_| anyhow!("lock poisoned"))?;
        let sess = guard.as_ref().ok_or_else(|| anyhow!("not initialized"))?;
        let rec = sess.store.load_preset(&id)?;
        Ok(ok_json(&rec))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeExportPresetBundle(
    mut env: JNIEnv,
    _cls: JClass,
    recipe_json: JString,
    out_zip_path: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let rec = StudioRecipe::from_json_str(&jstr(&mut env, recipe_json)?)?;
        let out = PathBuf::from(jstr(&mut env, out_zip_path)?);
        let guard = SESSION.lock().map_err(|_| anyhow!("lock poisoned"))?;
        let sess = guard.as_ref().ok_or_else(|| anyhow!("not initialized"))?;
        sess.store.export_preset_bundle(&rec, &out)?;
        Ok(ok_json(&serde_json::json!({ "path": out.display().to_string() })))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeImportPresetBundle(
    mut env: JNIEnv,
    _cls: JClass,
    zip_path: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let p = PathBuf::from(jstr(&mut env, zip_path)?);
        let guard = SESSION.lock().map_err(|_| anyhow!("lock poisoned"))?;
        let sess = guard.as_ref().ok_or_else(|| anyhow!("not initialized"))?;
        let rec = sess.store.import_preset_bundle(&p)?;
        drop(guard);
        clear_prepared_render_cache();
        Ok(ok_json(&rec))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeExportUniversalLut(
    mut env: JNIEnv,
    _cls: JClass,
    recipe_json: JString,
    input_space: JString,
    output_space: JString,
    size: jint,
    format: JString,
    out_path: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let rec = StudioRecipe::from_json_str(&jstr(&mut env, recipe_json)?)?;
        let in_space = parse_lut_color_space(&jstr(&mut env, input_space)?);
        let out_space = parse_working_color_space(&jstr(&mut env, output_space)?);
        let fmt = parse_lut_file_format(&jstr(&mut env, format)?);
        let out = PathBuf::from(jstr(&mut env, out_path)?);
        let (engine, store) = {
            let guard = SESSION.lock().map_err(|_| anyhow!("lock poisoned"))?;
            let sess = guard.as_ref().ok_or_else(|| anyhow!("not initialized"))?;
            (sess.engine.clone(), sess.store.clone())
        };
        bake_universal_lut(&engine, &rec, &store, in_space, out_space, size.clamp(9, 65) as usize, fmt, &out)?;
        Ok(ok_json(&serde_json::json!({ "path": out.display().to_string() })))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeExportLumixS9Lut(
    mut env: JNIEnv,
    _cls: JClass,
    recipe_json: JString,
    input_space: JString,
    size: jint,
    out_cube_path: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let rec = StudioRecipe::from_json_str(&jstr(&mut env, recipe_json)?)?;
        let space_str = jstr(&mut env, input_space)?;
        let space = match space_str.to_ascii_lowercase().as_str() {
            "vlog" | "v-log" => LutColorSpace::VLog,
            "adobergb" | "adobe_rgb" => LutColorSpace::AdobeRgb,
            _ => LutColorSpace::Srgb,
        };
        let out = PathBuf::from(jstr(&mut env, out_cube_path)?);
        let (engine, store) = {
            let guard = SESSION.lock().map_err(|_| anyhow!("lock poisoned"))?;
            let sess = guard.as_ref().ok_or_else(|| anyhow!("not initialized"))?;
            (sess.engine.clone(), sess.store.clone())
        };
        engine.bake_lumix_lut(&rec, &store, space, size.clamp(9, 65) as usize, &out)?;
        Ok(ok_json(&serde_json::json!({ "path": out.display().to_string() })))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeImportSpektrafilmProfile(
    mut env: JNIEnv,
    _cls: JClass,
    json_path: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let p = PathBuf::from(jstr(&mut env, json_path)?);
        let overlay = {
            let guard = SESSION.lock().map_err(|_| anyhow!("lock poisoned"))?;
            guard
                .as_ref()
                .ok_or_else(|| anyhow!("not initialized"))?
                .store
                .spektrafilm_overlay_dir()
        };
        let summary = import_profile_json(&p, &overlay)?;
        clear_prepared_render_cache();
        Ok(ok_json(&summary))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeImportSpektrafilmArchive(
    mut env: JNIEnv,
    _cls: JClass,
    zip_path: JString,
    source_label: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let p = PathBuf::from(jstr(&mut env, zip_path)?);
        let label = jstr(&mut env, source_label)?;
        let label_opt = (!label.trim().is_empty()).then_some(label.as_str());
        let overlay = {
            let guard = SESSION.lock().map_err(|_| anyhow!("lock poisoned"))?;
            guard
                .as_ref()
                .ok_or_else(|| anyhow!("not initialized"))?
                .store
                .spektrafilm_overlay_dir()
        };
        let report = import_spektrafilm_archive(&p, &overlay, label_opt)?;
        clear_prepared_render_cache();
        Ok(ok_json(&report))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeRollbackSpektrafilmOverlay(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let res = (|| -> Result<String> {
        let overlay = {
            let guard = SESSION.lock().map_err(|_| anyhow!("lock poisoned"))?;
            guard
                .as_ref()
                .ok_or_else(|| anyhow!("not initialized"))?
                .store
                .spektrafilm_overlay_dir()
        };
        rollback_overlay(&overlay)?;
        clear_prepared_render_cache();
        Ok(ok_json(&serde_json::json!({ "rolled_back": true })))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeResetSpektrafilmOverlay(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let res = (|| -> Result<String> {
        let overlay = {
            let guard = SESSION.lock().map_err(|_| anyhow!("lock poisoned"))?;
            guard
                .as_ref()
                .ok_or_else(|| anyhow!("not initialized"))?
                .store
                .spektrafilm_overlay_dir()
        };
        reset_overlay(&overlay)?;
        clear_prepared_render_cache();
        Ok(ok_json(&serde_json::json!({ "reset": true })))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeLoadSecondExposure(
    mut env: JNIEnv,
    _cls: JClass,
    image_path: JString,
    max_preview_dim: jint,
    fallback_color_space: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let p = PathBuf::from(jstr(&mut env, image_path)?);
        let cs_str = jstr(&mut env, fallback_color_space)?;
        let cs = parse_working_color_space(&cs_str);
        let meta = load_second_exposure_into_session(&p, max_preview_dim.max(0) as u32, cs)?;
        Ok(ok_json(&meta))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeClearSecondExposure(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let s = match clear_second_exposure_in_session() {
        Ok(v) => ok_json(&v),
        Err(e) => err_json(e),
    };
    to_jstring(&mut env, &s)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeLoadDepthMap(
    mut env: JNIEnv,
    _cls: JClass,
    path: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let p = PathBuf::from(jstr(&mut env, path)?);
        let meta = load_depth_map_into_session(&p)?;
        Ok(ok_json(&meta))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeClearDepthMap(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let s = match clear_depth_map_in_session() {
        Ok(v) => ok_json(&v),
        Err(e) => err_json(e),
    };
    to_jstring(&mut env, &s)
}

/// Return a guaranteed positive, non-zero 63-bit seed safe for signed JNI `jlong` -> JSON `u64`.
pub fn fresh_positive_jlong_seed() -> i64 {
    let s = spektrafilm_studio::fresh_random_seed() & (i64::MAX as u64);
    if s == 0 { 1 } else { s as i64 }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeFreshRandomSeed(
    _env: JNIEnv,
    _cls: JClass,
) -> jlong {
    fresh_positive_jlong_seed() as jlong
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeSampleDepthMap(
    _env: JNIEnv,
    _cls: JClass,
    u: jfloat,
    v: jfloat,
) -> jfloat {
    sample_depth_map_in_session(u, v)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeAnalyzeReference(
    mut env: JNIEnv,
    _cls: JClass,
    reference_path: JString,
    use_loaded_target: jboolean,
) -> jstring {
    let res = (|| -> Result<String> {
        let path = PathBuf::from(jstr(&mut env, reference_path)?);
        let payload = analyze_reference_in_session(&path, use_loaded_target != 0)?;
        Ok(ok_json(&payload))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_de_spektrafilm_studio_NativeBridge_nativeComposeMatchedRecipe(
    mut env: JNIEnv,
    _cls: JClass,
    candidate_json: JString,
    controls_json: JString,
    current_recipe_json: JString,
) -> jstring {
    let res = (|| -> Result<String> {
        let c_str = jstr(&mut env, candidate_json)?;
        let ctrl_str = jstr(&mut env, controls_json)?;
        let cur_str = jstr(&mut env, current_recipe_json)?;
        let recipe_json = compose_matched_recipe_json(&c_str, &ctrl_str, &cur_str)?;
        Ok(ok_json(&serde_json::json!({ "recipe_json": recipe_json })))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

    #[test]
    fn test_ffi_session_init_preview_and_full_res_export() {
        let _guard = TEST_LOCK.lock().unwrap();
        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let data_dir = repo_root.join("data");
        let tmp = std::env::temp_dir().join(format!("sf_ffi_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        // Create a tiny 48x32 synthetic PNG
        let src_png = tmp.join("s24_sample.png");
        let mut rgb = image::RgbImage::new(48, 32);
        for (x, y, px) in rgb.enumerate_pixels_mut() {
            *px = image::Rgb([(x * 5) as u8, (y * 7) as u8, 128]);
        }
        rgb.save(&src_png).unwrap();

        let cat = init_session(&data_dir, &tmp.join("user")).expect("init ffi session");
        assert!(cat["films"].as_array().unwrap().len() >= 20);
        assert_eq!(cat["formats"].as_array().unwrap().len(), 12);

        let meta = load_image_into_session(&src_png, 32, WorkingColorSpace::AdobeRgb)
            .expect("load image");
        assert_eq!(meta["width"], 48);
        assert_eq!(meta["height"], 32);

        let mut recipe = StudioRecipe::default();
        recipe.film_profile = "fujifilm_provia_100f".into();
        recipe.runtime.film_render.grain.active = false;
        recipe.runtime.film_render.halation.active = false;
        let rjson = recipe.to_json_pretty().unwrap();

        let packet = render_preview_packet(&rjson, 32).expect("preview packet");
        let pw = u32::from_le_bytes(packet[0..4].try_into().unwrap());
        let ph = u32::from_le_bytes(packet[4..8].try_into().unwrap());
        assert_eq!(pw, 32);
        assert_eq!(packet.len(), 12 + (pw * ph * 4) as usize);

        let out_jpg = tmp.join("exported_full.jpg");
        let exp = export_full_res(&rjson, &out_jpg, 32).expect("full res tiled export");
        assert_eq!(exp["width"], 48);
        assert_eq!(exp["height"], 32);
        assert!(out_jpg.is_file());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_ffi_v03_depth_map_and_analog_defects_full_res_export() {
        let _guard = TEST_LOCK.lock().unwrap();
        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let data_dir = repo_root.join("data");
        let tmp = std::env::temp_dir().join(format!("sf_ffi_v03_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let src_png = tmp.join("photo.png");
        let mut rgb = image::RgbImage::new(64, 48);
        for (x, y, px) in rgb.enumerate_pixels_mut() {
            *px = image::Rgb([(x * 3) as u8, (y * 4) as u8, 120]);
        }
        rgb.save(&src_png).unwrap();

        // Synthetic grayscale depth map: left dark (0.2), right bright (0.9)
        let depth_png = tmp.join("depth.png");
        let mut depth_img = image::GrayImage::new(32, 24);
        for (x, _y, px) in depth_img.enumerate_pixels_mut() {
            *px = image::Luma([if x < 16 { 51u8 } else { 230u8 }]);
        }
        depth_img.save(&depth_png).unwrap();

        let cat = init_session(&data_dir, &tmp.join("user")).expect("init");
        assert_eq!(cat["bokeh_presets"].as_array().unwrap().len(), 6);
        assert_eq!(cat["bokeh_presets"][0]["id"], "off");
        assert_eq!(cat["ca_presets"].as_array().unwrap().len(), 5);
        assert_eq!(cat["light_leak_presets"].as_array().unwrap().len(), 14);
        assert_eq!(cat["scratch_presets"].as_array().unwrap().len(), 5);

        load_image_into_session(&src_png, 48, WorkingColorSpace::AdobeRgb).expect("load photo");
        let dm_meta = load_depth_map_into_session(&depth_png).expect("load depth map");
        assert_eq!(dm_meta["width"], 32);

        let left_z = sample_depth_map_in_session(0.2, 0.5);
        let right_z = sample_depth_map_in_session(0.8, 0.5);
        assert!(left_z >= 0.15 && left_z <= 0.25, "left_z={left_z}");
        assert!(right_z >= 0.85 && right_z <= 0.95, "right_z={right_z}");

        let mut recipe = StudioRecipe::default();
        recipe.runtime.film_render.grain.active = false;
        recipe.runtime.film_render.halation.active = false;
        recipe.vintage_bokeh.active = true;
        recipe.vintage_bokeh.depth_source = spektrafilm_studio::DepthSource::ExternalMap;
        recipe.vintage_bokeh.focus_depth = left_z;
        recipe.chromatic_aberration.active = true;
        recipe.analog_defects.light_leaks.active = true;
        recipe.analog_defects.scratches.active = true;
        let rjson = recipe.to_json_pretty().unwrap();

        let packet = render_preview_packet(&rjson, 48).expect("v03 preview");
        assert!(packet.len() > 12);

        let out_jpg = tmp.join("v03_full.jpg");
        let exp = export_full_res(&rjson, &out_jpg, 32).expect("v03 tiled full export");
        assert_eq!(exp["width"], 64);
        assert_eq!(exp["height"], 48);
        assert!(out_jpg.is_file());

        // Loading a new photo MUST clear the stale depth map automatically
        load_image_into_session(&src_png, 48, WorkingColorSpace::AdobeRgb).expect("reload photo");
        assert!(sample_depth_map_in_session(0.5, 0.5) < 0.0);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_ffi_fresh_positive_jlong_seed_always_non_negative_and_parses_as_u64() {
        for _ in 0..256 {
            let s = fresh_positive_jlong_seed();
            assert!(s > 0, "JNI jlong seed must be strictly positive, got {s}");
            let json = format!(
                r#"{{"schema_version":1,"analog_defects":{{"scratches":{{"seed":{s}}},"light_leaks":{{"seed":{s}}}}},"scanner_fx":{{"seed":{s}}}}}"#
            );
            let rec = StudioRecipe::from_json_str(&json)
                .expect("positive jlong seed must deserialize cleanly into u64 StudioRecipe");
            assert_eq!(rec.analog_defects.scratches.seed, s as u64);
        }
    }

    #[test]
    fn test_ffi_analyze_reference_and_compose_recipe() {
        let _guard = TEST_LOCK.lock().unwrap();
        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let data_dir = repo_root.join("data");
        let tmp = std::env::temp_dir().join(format!("sf_ffi_match_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let ref_png = tmp.join("ref.png");
        let mut rgb = image::RgbImage::new(64, 48);
        for (x, y, px) in rgb.enumerate_pixels_mut() {
            *px = image::Rgb([(x * 3 + 40) as u8, (y * 4 + 30) as u8, 95]);
        }
        rgb.save(&ref_png).unwrap();

        init_session(&data_dir, &tmp.join("user")).expect("init ffi");
        let report = analyze_reference_in_session(&ref_png, false).expect("analyze reference");
        let cands = report["candidates"].as_array().expect("candidates array");
        assert_eq!(cands.len(), 3);
        assert!(cands[0]["film_id"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(cands[0]["score_pct"].as_f64().is_some_and(|s| s > 0.0));

        let cand_json = serde_json::to_string(&cands[0]).unwrap();
        let controls_json = serde_json::to_string(&ReferenceTransferControls::default()).unwrap();
        let current_json = StudioRecipe::neutral_original().to_json_pretty().unwrap();
        let composed_json =
            compose_matched_recipe_json(&cand_json, &controls_json, &current_json)
                .expect("compose matched recipe");
        let composed = StudioRecipe::from_json_str(&composed_json).expect("valid StudioRecipe");
        assert!(composed.film_active);
        assert!(composed.reference_grade.active);

        // Verify Lumix S9 LUT baking works on the FFI-composed matched recipe
        let lut_path = tmp.join("ffi_match_17.cube");
        let (engine, store) = {
            let guard = SESSION.lock().unwrap();
            let sess = guard.as_ref().unwrap();
            (sess.engine.clone(), sess.store.clone())
        };
        engine
            .bake_lumix_lut(&composed, &store, LutColorSpace::Srgb, 17, &lut_path)
            .expect("bake lut");
        assert!(lut_path.is_file());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_ffi_double_exposure_all_three_modes() {
        let _guard = TEST_LOCK.lock().unwrap();
        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let data_dir = repo_root.join("data");
        let tmp = std::env::temp_dir().join(format!("sf_ffi_de_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let img1 = tmp.join("exp1.png");
        let img2 = tmp.join("exp2.png");
        let mut r1 = image::RgbImage::new(48, 32);
        let mut r2 = image::RgbImage::new(48, 32);
        for (x, y, px) in r1.enumerate_pixels_mut() {
            *px = image::Rgb([(x * 5) as u8, 40, (y * 7) as u8]);
        }
        for (x, y, px) in r2.enumerate_pixels_mut() {
            *px = image::Rgb([190, (y * 6) as u8, ((47 - x) * 4) as u8]);
        }
        r1.save(&img1).unwrap();
        r2.save(&img2).unwrap();

        let cat = init_session(&data_dir, &tmp.join("user")).expect("init ffi");
        assert_eq!(cat["double_exposure_presets"].as_array().unwrap().len(), 8);
        load_image_into_session(&img1, 48, WorkingColorSpace::AdobeRgb).expect("load exp1");
        load_second_exposure_into_session(&img2, 48, WorkingColorSpace::AdobeRgb)
            .expect("load exp2");

        for mode in [
            spektrafilm_studio::DoubleExposureMode::InCameraEmulsion,
            spektrafilm_studio::DoubleExposureMode::NegativeSandwich,
            spektrafilm_studio::DoubleExposureMode::PaperSplitPrint,
        ] {
            let mut rec = StudioRecipe::default();
            rec.film_profile = "kodak_portra_400".into();
            rec.runtime.film_render.grain.active = false;
            rec.runtime.film_render.halation.active = false;
            rec.double_exposure.active = true;
            rec.double_exposure.mode = mode;
            rec.double_exposure.exp1_filter = spektrafilm_studio::OpticalColorFilter::Red25;
            rec.double_exposure.exp2_filter = spektrafilm_studio::OpticalColorFilter::Cyan;
            let rjson = rec.to_json_pretty().unwrap();
            let packet = render_preview_packet(&rjson, 48).expect("render double mode");
            assert!(packet.len() > 12);
        }

        clear_second_exposure_in_session().expect("clear exp2");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_ffi_v120_textures_tonings_display_p3_and_universal_lut() {
        let _guard = TEST_LOCK.lock().unwrap();
        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let data_dir = repo_root.join("data");
        let tmp = std::env::temp_dir().join(format!("sf_ffi_v120_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let src_png = tmp.join("src.png");
        let mut rgb = image::RgbImage::new(32, 24);
        for (x, y, px) in rgb.enumerate_pixels_mut() {
            *px = image::Rgb([(x * 7) as u8, (y * 10) as u8, 128]);
        }
        rgb.save(&src_png).unwrap();

        let cat = init_session(&data_dir, &tmp.join("user")).expect("init ffi");
        assert_eq!(cat["texture_presets"].as_array().unwrap().len(), 8);
        assert_eq!(cat["toning_presets"].as_array().unwrap().len(), 7);

        load_image_into_session(&src_png, 32, WorkingColorSpace::DisplayP3).expect("load p3");
        let mut rec = StudioRecipe::default();
        rec.film_profile = "kodak_portra_400".into();
        rec.runtime.film_render.grain.active = false;
        rec.runtime.film_render.halation.active = false;
        rec.export.output_color_space = WorkingColorSpace::DisplayP3;
        rec.export.format = spektrafilm_studio::ExportFormat::Png8;
        let out_p3 = tmp.join("out_p3.png");
        let exp = export_full_res(&rec.to_json_pretty().unwrap(), &out_p3, 32).expect("export p3");
        assert_eq!(exp["width"], 32);
        assert!(out_p3.is_file());

        let (engine, store) = {
            let guard = SESSION.lock().unwrap();
            let sess = guard.as_ref().unwrap();
            (sess.engine.clone(), sess.store.clone())
        };
        let cube_path = tmp.join("test.cube");
        let vlt_path = tmp.join("test.vlt");
        bake_universal_lut(
            &engine,
            &rec,
            &store,
            LutColorSpace::SLog3,
            WorkingColorSpace::DisplayP3,
            9,
            LutFileFormat::Cube,
            &cube_path,
        )
        .expect("bake cube");
        bake_universal_lut(
            &engine,
            &rec,
            &store,
            LutColorSpace::VLog,
            WorkingColorSpace::Srgb,
            9,
            LutFileFormat::Vlt,
            &vlt_path,
        )
        .expect("bake vlt");
        assert!(cube_path.is_file());
        assert!(vlt_path.is_file());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
