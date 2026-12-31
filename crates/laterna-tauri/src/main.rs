#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod state;
mod workers;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use spektrafilm_studio::{StudioEngine, UserStore};
use tauri::http::{Response, StatusCode};
use tauri::{DragDropEvent, Emitter, Manager, WindowEvent};

use crate::commands::open_media_paths_internal;
use crate::state::{APP_ICON_PNG, AppBackend, CoreState, MediaBlobCache, locate_data_dir};
use crate::workers::WorkerHub;

fn main() {
    let data_dir = locate_data_dir();
    let store = UserStore::default_portable_near_exe();
    let initial_prefs = crate::state::UiPrefs::load_or_default(&store.ui_theme_path());
    let gpu_pref = spektrafilm_studio::GpuBackendPreference::from_str_lossy(&initial_prefs.gpu_backend_pref);
    let engine = Arc::new(StudioEngine::new_with_gpu_pref(&data_dir, gpu_pref).unwrap_or_else(|e| {
        panic!(
            "Laterna Magica data/ directory not found ({}): {e:#}",
            data_dir.display()
        )
    }));

    let core = Arc::new(Mutex::new(CoreState::new(
        engine.clone(),
        store,
        data_dir.clone(),
    )));
    let blobs = Arc::new(RwLock::new(MediaBlobCache::default()));
    let backend = AppBackend {
        core,
        blobs: blobs.clone(),
    };

    let cli_files: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect();

    let proto_blobs = blobs.clone();
    let b_setup = backend.clone();
    let e_setup = engine.clone();
    let d_setup = data_dir.clone();

    tauri::Builder::default()
        .register_uri_scheme_protocol("laterna", move |_ctx, request| {
            let path = request.uri().path();
            let (mime, bytes): (&str, Vec<u8>) = if path == "/app-icon" {
                ("image/png", APP_ICON_PNG.to_vec())
            } else if path == "/ambient" {
                let data = proto_blobs
                    .read()
                    .ok()
                    .and_then(|b| b.ambient_bmp.as_ref().map(|(_, v)| v.clone()))
                    .unwrap_or_default();
                ("image/bmp", data)
            } else if path == "/ref-thumb" {
                let data = proto_blobs
                    .read()
                    .ok()
                    .and_then(|b| b.ref_thumb_bmp.as_ref().map(|(_, v)| v.clone()))
                    .unwrap_or_default();
                ("image/bmp", data)
            } else if path == "/exp2-thumb" {
                let data = proto_blobs
                    .read()
                    .ok()
                    .and_then(|b| b.exp2_thumb_bmp.as_ref().map(|(_, v)| v.clone()))
                    .unwrap_or_default();
                ("image/bmp", data)
            } else if path == "/film-thumb-orig" {
                let data = proto_blobs
                    .read()
                    .ok()
                    .and_then(|b| b.film_thumb_orig_bmp.as_ref().map(|(_, v)| v.clone()))
                    .unwrap_or_default();
                ("image/bmp", data)
            } else if let Some(id) = path.strip_prefix("/film-thumb/") {
                let data = proto_blobs
                    .read()
                    .ok()
                    .and_then(|b| b.film_thumbs_bmp.get(id).map(|(_, v)| v.clone()))
                    .unwrap_or_default();
                ("image/bmp", data)
            } else if path.starts_with("/depth/preview") {
                let data = proto_blobs
                    .read()
                    .ok()
                    .and_then(|b| b.depth_preview_bmp.as_ref().map(|(_, v)| v.clone()))
                    .unwrap_or_default();
                ("image/bmp", data)
            } else if let Some(rest) = path.strip_prefix("/thumb/preset/") {
                let mut parts = rest.split('/');
                let kind = parts.next().unwrap_or("");
                let id = parts.next().unwrap_or("");
                let data = proto_blobs
                    .read()
                    .ok()
                    .and_then(|b| {
                        b.preset_thumbs_bmp
                            .get(&(kind.to_string(), id.to_string()))
                            .map(|(_, v)| v.clone())
                    })
                    .unwrap_or_default();
                ("image/bmp", data)
            } else if let Some(id_str) = path.strip_prefix("/strip-thumb/") {
                let data = id_str
                    .parse::<u64>()
                    .ok()
                    .and_then(|id| {
                        proto_blobs
                            .read()
                            .ok()
                            .and_then(|b| b.strip_thumbs_bmp.get(&id).map(|(_, v)| v.clone()))
                    })
                    .unwrap_or_default();
                ("image/bmp", data)
            } else {
                ("text/plain", Vec::new())
            };

            if bytes.is_empty() {
                Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .header("Access-Control-Allow-Origin", "*")
                    .body(Vec::new())
                    .unwrap()
            } else {
                Response::builder()
                    .status(StatusCode::OK)
                    .header("Content-Type", mime)
                    .header("Cache-Control", "no-store")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(bytes)
                    .unwrap()
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let workers = WorkerHub::spawn(handle.clone(), b_setup.clone(), e_setup, d_setup);
            app.manage(b_setup.clone());
            app.manage(workers.clone());
            if !cli_files.is_empty() {
                open_media_paths_internal(cli_files, &handle, &b_setup, &workers);
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                let app = window.app_handle();
                if let Some(backend) = app.try_state::<AppBackend>() {
                    if let Ok(c) = backend.core.lock() {
                        if !c.allow_close_now && (c.exporting || c.has_unsaved_changes()) {
                            api.prevent_close();
                            let _ = app.emit("request-close-confirm", ());
                        }
                    }
                }
            }
            WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
                let app = window.app_handle();
                if let (Some(backend), Some(workers)) = (
                    app.try_state::<AppBackend>(),
                    app.try_state::<WorkerHub>(),
                ) {
                    open_media_paths_internal(paths.clone(), app, &backend, &workers);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap_state,
            commands::get_snapshot,
            commands::get_frame_rgba,
            commands::set_language,
            commands::update_ui_prefs,
            commands::open_media_dialog,
            commands::open_folder_dialog,
            commands::activate_session,
            commands::close_session,
            commands::set_session_meta,
            commands::toggle_batch_select,
            commands::select_all_sessions,
            commands::clear_batch_selection,
            commands::sync_active_look_to_batch,
            commands::update_recipe,
            commands::select_film_profile,
            commands::undo,
            commands::redo,
            commands::reset_module,
            commands::rotate_90,
            commands::set_crop_mode,
            commands::set_crop_preset,
            commands::apply_crop,
            commands::reset_crop,
            commands::apply_starter_look,
            commands::save_preset,
            commands::load_preset,
            commands::import_lut_dialog,
            commands::export_lut_dialog,
            commands::export_s9_lut_dialog,
            commands::load_depth_map_dialog,
            commands::estimate_auto_depth,
            commands::pick_focus_point,
            commands::request_preset_thumbs,
            commands::clear_depth_map,
            commands::load_reference_image_dialog,
            commands::rerun_reference_match,
            commands::apply_match_candidate,
            commands::update_reference_controls,
            commands::clear_reference_grade,
            commands::clear_reference_match,
            commands::load_second_exposure_dialog,
            commands::clear_second_exposure,
            commands::update_video_state,
            commands::video_toggle_playback,
            commands::export_photo_dialog,
            commands::export_video_dialog,
            commands::export_selected_batch_dialog,
            commands::cancel_export,
            commands::check_app_update,
            commands::download_app_update,
            commands::cancel_app_update,
            commands::apply_app_update_and_restart,
            commands::open_external_url,
            commands::check_profile_update,
            commands::install_profile_update,
            commands::rollback_profile_overlay,
            commands::reset_profile_overlay,
            commands::import_profile_dialog,
            commands::confirm_close_decision,
            commands::set_film_category_priority,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Laterna Magica");
}
