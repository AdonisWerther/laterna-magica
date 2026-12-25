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
use jni::sys::{jbyteArray, jint, jstring};
use once_cell::sync::Lazy;
use serde::Serialize;
use spektrafilm_lut::LutColorSpace;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    ExportBackend, LoadedImage, StudioEngine, StudioRecipe, UserStore, WorkingColorSpace,
    encode_linear_rec2020_to_space, film_format_presets, import_profile_json,
    import_spektrafilm_archive, load_image, read_overlay_manifest, render_image_tiled,
    reset_overlay, rollback_overlay, save_image, scanner_presets, starter_looks,
};

struct BridgeSession {
    engine: Arc<StudioEngine>,
    store: UserStore,
    loaded: Option<Arc<LoadedImage>>,
    preview_source: Option<ImageBuf>,
    preview_source_max_dim: u32,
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
        "starter_looks": starter_looks(),
        "presets": presets,
        "luts": luts,
        "overlay_manifest": manifest,
    }))
}

/// Pure-Rust core API (unit-testable on host without a JVM!).
pub fn init_session(data_dir: &Path, user_dir: &Path) -> Result<serde_json::Value> {
    let engine = Arc::new(StudioEngine::new(data_dir)?);
    let store = UserStore::new(user_dir);
    let payload = build_catalog_payload(&engine, &store)?;
    let mut guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
    *guard = Some(BridgeSession {
        engine,
        store,
        loaded: None,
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
    sess.preview_source = Some(preview_src);
    sess.preview_source_max_dim = max_preview_dim;
    Ok(meta)
}

/// Encode `[width_u32_le, height_u32_le, elapsed_ms_u32_le, RGBA8888...]` for fast zero-file Android Bitmap upload.
fn pack_rgba_packet(linear_rec2020: &ImageBuf, elapsed_ms: u32) -> Vec<u8> {
    let encoded = encode_linear_rec2020_to_space(linear_rec2020, WorkingColorSpace::Srgb);
    let mut out = Vec::with_capacity(12 + encoded.len() * 4);
    out.extend_from_slice(&linear_rec2020.width.to_le_bytes());
    out.extend_from_slice(&linear_rec2020.height.to_le_bytes());
    out.extend_from_slice(&elapsed_ms.to_le_bytes());
    for px in encoded {
        out.push((px[0] * 255.0).round().clamp(0.0, 255.0) as u8);
        out.push((px[1] * 255.0).round().clamp(0.0, 255.0) as u8);
        out.push((px[2] * 255.0).round().clamp(0.0, 255.0) as u8);
        out.push(255u8);
    }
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
    let (engine, store, preview_img) = {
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
            sess.engine.clone(),
            sess.store.clone(),
            sess.preview_source.clone().unwrap(),
        )
    };

    let res = engine.render_image(
        &preview_img,
        &recipe,
        &store,
        None,
        Some(ExportBackend::GpuF32),
    )?;
    Ok(pack_rgba_packet(&res.linear_rec2020, res.elapsed_ms as u32))
}

pub fn export_full_res(recipe_json: &str, output_path: &Path, tile_size: u32) -> Result<serde_json::Value> {
    let recipe = StudioRecipe::from_json_str(recipe_json)?;
    let (engine, store, loaded) = {
        let guard = SESSION.lock().map_err(|_| anyhow!("session lock poisoned"))?;
        let sess = guard.as_ref().ok_or_else(|| anyhow!("not initialized"))?;
        let loaded = sess
            .loaded
            .clone()
            .ok_or_else(|| anyhow!("no image loaded"))?;
        (sess.engine.clone(), sess.store.clone(), loaded)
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
    let rendered = render_image_tiled(
        &engine,
        &loaded.linear_rec2020,
        &recipe,
        &store,
        effective_tile,
        64,
        None,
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
    let json = StudioRecipe::default()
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
        let cs = if cs_str.eq_ignore_ascii_case("srgb") {
            WorkingColorSpace::Srgb
        } else {
            WorkingColorSpace::AdobeRgb
        };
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
        Ok(ok_json(&rec))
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
        Ok(ok_json(&serde_json::json!({ "reset": true })))
    })();
    match res {
        Ok(s) => to_jstring(&mut env, &s),
        Err(e) => to_jstring(&mut env, &err_json(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ffi_session_init_preview_and_full_res_export() {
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
}
