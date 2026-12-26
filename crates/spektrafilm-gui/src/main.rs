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
use spektrafilm_gui::components::{ASCII_LOGO_COMPACT, accent_button, pill_button, pill_button_enabled};
use spektrafilm_gui::export_dialog::{self, DialogAction};
use spektrafilm_gui::histogram::PreviewHistogram;
use spektrafilm_gui::panels::{self, PanelAction};
use spektrafilm_gui::state::{CompareMode, DroppedFileKind, StudioAppState, classify_dropped_file};
use spektrafilm_gui::theme::{self, StudioThemeConfig};
use spektrafilm_lut::sanitize_lumix_filename;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    DepthMapBuf, DepthSource, ExportBackend, ExportFormat, LoadedImage, RemoteReleaseInfo,
    StudioEngine, StudioRecipe, UserStore, WorkingColorSpace, check_github_latest_release,
    download_and_install_release, encode_linear_rec2020_to_space, import_profile_json,
    import_spektrafilm_archive, import_spektrafilm_directory, is_raw_extension, load_image,
    render_image_tiled_with_depth, reset_overlay, rollback_overlay, save_image,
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
    JobFinished(String),
    GithubReleaseFound(RemoteReleaseInfo),
    SpektrafilmUpdated(String),
    Error(String),
}

struct PreviewRequest {
    generation: u64,
    input: Arc<ImageBuf>,
    recipe: StudioRecipe,
    store: UserStore,
    depth_map: Option<Arc<DepthMapBuf>>,
    cancel: Arc<AtomicBool>,
    ctx: egui::Context,
}

struct SpektrafilmStudioApp {
    engine: Arc<StudioEngine>,
    state: StudioAppState,
    loaded_image: Option<Arc<LoadedImage>>,
    preview_input: Option<Arc<ImageBuf>>,
    depth_map: Option<(PathBuf, Arc<DepthMapBuf>)>,
    original_tex: Option<TextureHandle>,
    processed_tex: Option<TextureHandle>,
    histogram: Option<PreviewHistogram>,
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
    preview_slot: Arc<(Mutex<Option<PreviewRequest>>, Condvar)>,
    active_preview_cancel: Arc<AtomicBool>,
    render_gen: u64,
    last_dirty_at: Option<Instant>,
    busy_export: bool,
    cancel_export: Arc<AtomicBool>,
}

impl SpektrafilmStudioApp {
    fn new(cc: &eframe::CreationContext<'_>, initial_file: Option<PathBuf>) -> Self {
        theme::install_studio_fonts(&cc.egui_ctx);

        let data_dir = locate_data_dir();
        let store = UserStore::default_portable_near_exe();
        let engine = Arc::new(StudioEngine::new(&data_dir).unwrap_or_else(|e| {
            panic!(
                "Spektrafilm data/ nicht gefunden ({}): {e:#}",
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

                        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
                            worker_engine.render_image_cancellable(
                                &req.input,
                                &req.recipe,
                                &req.store,
                                None,
                                Some(ExportBackend::GpuF32),
                                None,
                                req.depth_map.as_deref(),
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
                                let _ = worker_tx.send(WorkerMsg::Error(format!(
                                    "Vorschau-Fehler: {e:#}"
                                )));
                                req.ctx.request_repaint();
                            }
                            Err(_) => {
                                let _ = worker_tx.send(WorkerMsg::Error(
                                    "Unerwarteter Fehler im Vorschau-Renderer (Worker bleibt aktiv)."
                                        .to_string(),
                                ));
                                req.ctx.request_repaint();
                            }
                        }
                    }
                })
                .expect("failed to spawn preview worker thread");
        }

        let mut app = Self {
            engine,
            state,
            loaded_image: None,
            preview_input: None,
            depth_map: None,
            original_tex: None,
            processed_tex: None,
            histogram: None,
            tx,
            rx,
            preview_slot,
            active_preview_cancel: Arc::new(AtomicBool::new(false)),
            render_gen: 0,
            last_dirty_at: None,
            busy_export: false,
            cancel_export: Arc::new(AtomicBool::new(false)),
        };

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
    }

    fn handle_file_path(&mut self, path: &Path, ctx: &egui::Context) {
        self.state.error_message = None;
        match classify_dropped_file(path) {
            DroppedFileKind::Image => self.spawn_load_image(path.to_path_buf(), ctx.clone()),
            DroppedFileKind::Lut => {
                if let Err(e) = self.state.import_lut_file(path) {
                    self.state.error_message = Some(format!("LUT-Import fehlgeschlagen: {e:#}"));
                }
            }
            DroppedFileKind::Recipe => {
                // Support both StudioRecipe `.json` and raw Spektrafilm film/paper profile `.json`!
                if let Ok(raw) = std::fs::read_to_string(path) {
                    if let Ok(mut rec) = StudioRecipe::from_json_str(&raw) {
                        rec.randomize_defect_seeds();
                        self.state.recipe = rec;
                        self.state.mark_dirty();
                        self.state.status_message = format!("Rezept geladen: {}", path.display());
                        return;
                    }
                }
                let overlay = self.state.store.spektrafilm_overlay_dir();
                match import_profile_json(path, &overlay) {
                    Ok(summary) => {
                        self.reload_profile_catalogs();
                        self.state.status_message =
                            format!("Spektrafilm-Profil importiert: {}", summary.display_name);
                    }
                    Err(e) => {
                        self.state.error_message =
                            Some(format!("JSON weder Rezept noch Spektrafilm-Profil: {e:#}"));
                    }
                }
            }
            DroppedFileKind::PresetBundle => match self.state.store.import_preset_bundle(path) {
                Ok(mut rec) => {
                    rec.randomize_defect_seeds();
                    self.state.recipe = rec;
                    self.state.refresh_user_library();
                    self.state.mark_dirty();
                    self.state.status_message = "Preset-Bundle importiert".to_string();
                }
                Err(e) => {
                    self.state.error_message = Some(format!("Bundle-Import fehlgeschlagen: {e:#}"));
                }
            },
            DroppedFileKind::SpektrafilmArchive => {
                let overlay = self.state.store.spektrafilm_overlay_dir();
                match import_spektrafilm_archive(path, &overlay, None) {
                    Ok(rep) => {
                        self.reload_profile_catalogs();
                        self.state.status_message = format!(
                            "Spektrafilm-Update installiert: {} Profile, {} Assets ({})",
                            rep.profiles_imported, rep.assets_imported, rep.source_label
                        );
                        self.state.mark_dirty();
                    }
                    Err(e) => {
                        self.state.error_message =
                            Some(format!("Spektrafilm-Archiv konnte nicht importiert werden: {e:#}"));
                    }
                }
            }
            DroppedFileKind::Unsupported => {
                self.state.error_message =
                    Some(format!("Dateityp nicht unterstützt: {}", path.display()));
            }
        }
    }

    fn spawn_load_image(&mut self, path: PathBuf, ctx: egui::Context) {
        let tx = self.tx.clone();
        let fallback = self
            .state
            .recipe
            .input_color_space_override
            .unwrap_or(self.state.recipe.export.output_color_space);
        self.state.status_message = format!(
            "Lade {}…",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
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
                    let _ = tx.send(WorkerMsg::Error(format!(
                        "Bild konnte nicht geladen werden: {e:#}"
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
        let recipe = self.state.recipe.clone();
        let store = self.state.store.clone();
        let depth_map = self.depth_map.as_ref().map(|(_, dm)| dm.clone());
        self.state.preview_dirty = false;
        self.state.preview_rendering = true;

        let (lock, cvar) = &*self.preview_slot;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        *guard = Some(PreviewRequest {
            generation,
            input,
            recipe,
            store,
            depth_map,
            cancel,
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
        let engine = self.engine.clone();
        let recipe = self.state.recipe.clone();
        let store = self.state.store.clone();
        let tx = self.tx.clone();
        let cancel = self.cancel_export.clone();
        cancel.store(false, Ordering::Relaxed);
        self.busy_export = true;
        self.state.export_progress = Some(0.02);
        self.state.status_message = format!(
            "Exportiere 100% Originalauflösung nach {}…",
            out_path.display()
        );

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
                        &cancel,
                    ) {
                        Ok(msg) => {
                            let _ = tx.send(WorkerMsg::JobFinished(msg));
                            ctx.request_repaint();
                            return;
                        }
                        Err(e) => {
                            let _ = tx.send(WorkerMsg::Error(format!(
                                "f64 Referenz-Export fehlgeschlagen: {e:#}"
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
                render_image_tiled_with_depth(
                    &engine,
                    &loaded.linear_rec2020,
                    &recipe,
                    &store,
                    2048,
                    64,
                    None,
                    depth_buf.as_deref(),
                    Some(&cancel),
                    Some(&on_prog),
                )
            } else {
                engine.render_image_with_context(
                    &loaded.linear_rec2020,
                    &recipe,
                    &store,
                    None,
                    None,
                    None,
                    depth_buf.as_deref(),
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
                    let _ = tx.send(WorkerMsg::JobFinished(format!(
                        "Exportiert ({w}×{h} px, {}, {ms} ms): {}",
                        recipe.export.output_color_space.display_name(),
                        out_path.display()
                    )));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!("Export fehlgeschlagen: {e:#}")));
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
        self.busy_export = true;
        self.state.status_message = "Stapelverarbeitung läuft…".to_string();

        std::thread::spawn(move || {
            let res = run_batch(&engine, &store, &in_dir, &out_dir, &recipe, &cancel);
            match res {
                Ok((done, total, cancelled)) => {
                    let msg = if cancelled {
                        format!("Batch abgebrochen ({done}/{total} Bilder exportiert).")
                    } else {
                        format!("Batch fertig: {done} Bild(er) in 100% Originalauflösung exportiert.")
                    };
                    let _ = tx.send(WorkerMsg::JobFinished(msg));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!("Batch-Fehler: {e:#}")));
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
        let tx = self.tx.clone();
        self.busy_export = true;
        self.state.status_message = format!("Backe {size}³ Lumix S9 .cube…");

        std::thread::spawn(move || {
            match engine.bake_lumix_lut(&recipe, &store, space, size, &out_path) {
                Ok(()) => {
                    let _ = tx.send(WorkerMsg::JobFinished(format!(
                        "Lumix S9 LUT exportiert ({size}³): {}",
                        out_path.display()
                    )));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!(
                        "LUT-Export fehlgeschlagen: {e:#}"
                    )));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_github_check(&mut self, ctx: egui::Context) {
        let repo = self.state.updater_repo.clone();
        let tx = self.tx.clone();
        self.state.updater_busy = true;
        self.state.updater_status = Some(format!("Prüfe GitHub ({repo})…"));
        std::thread::spawn(move || {
            match check_github_latest_release(&repo) {
                Ok(info) => {
                    let _ = tx.send(WorkerMsg::GithubReleaseFound(info));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!(
                        "GitHub-Prüfung fehlgeschlagen: {e:#}"
                    )));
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
        let tx = self.tx.clone();
        self.state.updater_busy = true;
        self.state.updater_status = Some(format!(
            "Lade {} ({}) herunter…",
            release.repo, release.tag_name
        ));
        std::thread::spawn(move || {
            match download_and_install_release(&release, &overlay) {
                Ok(rep) => {
                    let _ = tx.send(WorkerMsg::SpektrafilmUpdated(format!(
                        "Update installiert: {} Profile, {} Assets aus {}",
                        rep.profiles_imported, rep.assets_imported, rep.source_label
                    )));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!(
                        "Spektrafilm-Update fehlgeschlagen: {e:#}"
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
                    self.state.current_image_path = Some(path.clone());
                    self.state.image_dims = Some((
                        loaded.metadata.original_width,
                        loaded.metadata.original_height,
                    ));
                    self.state.detected_icc = loaded.metadata.detected_icc;
                    // Start every imported image in clean neutral Original state (no film applied yet)
                    self.depth_map = None;
                    self.state.reset_to_original_for_import();
                    self.state.reset_view();
                    self.original_tex = Some(ctx.load_texture(
                        "original_preview",
                        original_display,
                        TextureOptions::LINEAR,
                    ));
                    self.loaded_image = Some(Arc::from(loaded));
                    self.preview_input = Some(preview_input);
                    self.state.status_message = format!(
                        "Original geladen: {} ({}×{}) — wähle rechts einen Film oder Look",
                        path.file_name().unwrap_or_default().to_string_lossy(),
                        self.state.image_dims.unwrap().0,
                        self.state.image_dims.unwrap().1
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
                        self.processed_tex = Some(ctx.load_texture(
                            "processed_preview",
                            image,
                            TextureOptions::LINEAR,
                        ));
                        self.histogram = Some(histogram);
                        self.state.last_render_ms = Some(elapsed_ms);
                        self.state.last_backend = backend;
                        self.state.preview_rendering = false;
                    }
                }
                WorkerMsg::ExportProgress(p) => {
                    self.state.export_progress = Some(p.clamp(0.0, 1.0));
                }
                WorkerMsg::JobFinished(msg) => {
                    self.busy_export = false;
                    self.state.export_progress = None;
                    self.state.status_message = msg;
                }
                WorkerMsg::GithubReleaseFound(info) => {
                    self.state.updater_busy = false;
                    self.state.updater_status = Some(format!(
                        "Gefunden: {} ({}) — bereit zum Installieren",
                        info.name, info.tag_name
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
                WorkerMsg::Error(err) => {
                    self.busy_export = false;
                    self.state.export_progress = None;
                    self.state.updater_busy = false;
                    self.state.preview_rendering = false;
                    self.state.error_message = Some(err);
                }
            }
        }
    }

    fn show_top_bar_contents(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, theme_cfg: &StudioThemeConfig) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            ui.label(
                RichText::new(ASCII_LOGO_COMPACT)
                    .monospace()
                    .strong()
                    .size(12.2)
                    .color(theme_cfg.c_accent()),
            );
            ui.label(
                RichText::new("LATERNA MAGICA")
                    .strong()
                    .size(13.5)
                    .color(theme_cfg.c_text()),
            );
            ui.add_space(4.0);

            if pill_button(ui, theme_cfg, "Öffnen…", false).clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        "Fotos & RAW",
                        &[
                            "jpg", "jpeg", "png", "tif", "tiff", "rw2", "dng", "arw",
                            "cr2", "cr3", "nef", "orf",
                        ],
                    )
                    .pick_file()
                {
                    self.handle_file_path(&path, ctx);
                }
            }
            if pill_button(ui, theme_cfg, "Batch…", false).clicked() {
                self.state.show_batch_dialog = true;
            }

            let tip_undo = format!(
                "Rückgängig (Strg+Z) · {} Schritt(e)",
                self.state.undo_count()
            );
            if pill_button_enabled(ui, theme_cfg, "↶", false, self.state.can_undo())
                .on_hover_text(tip_undo)
                .clicked()
            {
                self.state.undo();
            }
            let tip_redo = format!(
                "Wiederholen (Strg+Y) · {} Schritt(e)",
                self.state.redo_count()
            );
            if pill_button_enabled(ui, theme_cfg, "↷", false, self.state.can_redo())
                .on_hover_text(tip_redo)
                .clicked()
            {
                self.state.redo();
            }
            if pill_button(ui, theme_cfg, "↺", false)
                .on_hover_text("Alle Bearbeitungen auf Standard zurücksetzen (mit Strg+Z widerrufbar)")
                .clicked()
            {
                self.state.reset_recipe_keep_export();
            }

            let split_active = self.state.compare_mode == CompareMode::Split;
            if pill_button(ui, theme_cfg, "Split", split_active)
                .on_hover_text("Vorher/Nachher Split-Ansicht (oder Leertaste gedrückt halten)")
                .clicked()
            {
                self.state.compare_mode = if split_active {
                    CompareMode::Off
                } else {
                    CompareMode::Split
                };
            }
            if pill_button(ui, theme_cfg, "Fit", false).clicked() {
                self.state.reset_view();
            }
            if pill_button(ui, theme_cfg, "1:1", false).clicked() {
                self.state.zoom_to_actual_pixels();
            }
            if pill_button(ui, theme_cfg, "Hist", self.state.show_histogram)
                .on_hover_text("Live RGB/Luminanz-Histogramm ein-/ausblenden")
                .clicked()
            {
                self.state.show_histogram = !self.state.show_histogram;
            }
            if pill_button(ui, theme_cfg, "Glas", self.state.theme.glass_ui)
                .on_hover_text("Variante A: Schwebende semi-transparente Menüs über dem Vollbild-Foto (Deckkraft im Tab Setup)")
                .clicked()
            {
                self.state.theme.glass_ui = !self.state.theme.glass_ui;
                self.state.theme_dirty = true;
            }
            if pill_button(
                ui,
                theme_cfg,
                "Schatten",
                self.state.theme.tactile_shadows,
            )
            .on_hover_text("Plastische Karten- & Tasten-Schatten (inkl. Vorschau-Schatten) ein-/ausschalten")
            .clicked()
            {
                let next = !self.state.theme.tactile_shadows;
                self.state.theme.tactile_shadows = next;
                self.state.theme.canvas_card_shadow = next;
                self.state.theme_dirty = true;
            }

            ComboBox::from_id_salt("top_color_space")
                .selected_text(self.state.recipe.export.output_color_space.display_name())
                .truncate()
                .width(136.0)
                .show_ui(ui, |ui| {
                    let mut cs = self.state.recipe.export.output_color_space;
                    ui.selectable_value(
                        &mut cs,
                        WorkingColorSpace::AdobeRgb,
                        "Adobe RGB (1998)",
                    );
                    ui.selectable_value(&mut cs, WorkingColorSpace::Srgb, "sRGB");
                    self.state.set_color_space(cs);
                });

            if accent_button(
                ui,
                theme_cfg,
                "Export (100%)",
                self.loaded_image.is_some() && !self.busy_export,
            )
            .clicked()
            {
                self.state.show_export_dialog = true;
            }
            if theme_cfg.glass_ui {
                let panel_lbl = if self.state.inspector_collapsed { "‹ Panel" } else { "Panel ›" };
                if pill_button(ui, theme_cfg, panel_lbl, !self.state.inspector_collapsed)
                    .on_hover_text("Schwebenden Inspector ein-/ausklappen für freie Vollbild-Ansicht")
                    .clicked()
                {
                    self.state.inspector_collapsed = !self.state.inspector_collapsed;
                }
            }
            if pill_button(ui, theme_cfg, "?", false)
                .on_hover_text("Über Laterna Magica & Lizenzen")
                .clicked()
            {
                self.state.show_about_dialog = true;
            }
        });
    }

    fn show_status_bar_contents(&mut self, ui: &mut egui::Ui, theme_cfg: &StudioThemeConfig) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new("100% Originalauflösung")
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
                ui.separator();
                ui.label(
                    RichText::new(format!("{w}×{h} px"))
                        .small()
                        .monospace()
                        .color(theme_cfg.c_muted()),
                );
            }
            if self.busy_export {
                if ui.small_button("Abbrechen").clicked() {
                    self.cancel_export.store(true, Ordering::Relaxed);
                    self.state.status_message = "Abbruch angefordert…".to_string();
                }
                if let Some(p) = self.state.export_progress {
                    ui.add(
                        egui::ProgressBar::new(p)
                            .desired_width(110.0)
                            .show_percentage(),
                    );
                }
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(err) = &self.state.error_message {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("Fehler: {err}"))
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
        match action {
            PanelAction::None => {}
            PanelAction::ImportLutDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Lumix LUT (.cube, .vlt)", &["cube", "vlt"])
                    .pick_file()
                {
                    self.handle_file_path(&path, ctx);
                }
            }
            PanelAction::ImportPresetBundleDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Spektrafilm Preset Bundle", &["zip", "json"])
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
                    .add_filter("Preset Bundle (.sfpreset.zip)", &["zip"])
                    .save_file()
                {
                    match self.state.store.export_preset_bundle(&self.state.recipe, &out) {
                        Ok(()) => {
                            self.state.status_message =
                                format!("Bundle gespeichert: {}", out.display());
                        }
                        Err(e) => {
                            self.state.error_message =
                                Some(format!("Bundle-Export fehlgeschlagen: {e:#}"));
                        }
                    }
                }
            }
            PanelAction::OpenS9LutExportDialog => {
                self.state.show_s9_lut_dialog = true;
            }
            PanelAction::ImportSpektrafilmJsonDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Spektrafilm Profil (.json)", &["json"])
                    .pick_file()
                {
                    let overlay = self.state.store.spektrafilm_overlay_dir();
                    match import_profile_json(&path, &overlay) {
                        Ok(summary) => {
                            self.reload_profile_catalogs();
                            self.state.updater_status =
                                Some(format!("Profil importiert: {}", summary.display_name));
                            self.state.status_message =
                                format!("Neues Profil aktiv: {}", summary.display_name);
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
                    .add_filter("Spektrafilm Archiv (.zip)", &["zip"])
                    .pick_file()
                {
                    let overlay = self.state.store.spektrafilm_overlay_dir();
                    match import_spektrafilm_archive(&path, &overlay, None) {
                        Ok(rep) => {
                            self.reload_profile_catalogs();
                            let msg = format!(
                                "Archiv importiert: {} Profile, {} Assets ({})",
                                rep.profiles_imported, rep.assets_imported, rep.source_label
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
                            let msg = format!(
                                "Ordner importiert: {} Profile, {} Assets",
                                rep.profiles_imported, rep.assets_imported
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
                        self.state.updater_status = Some("Vorheriger Stand wiederhergestellt.".into());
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
                        self.state.updater_status = Some("Auf gebündelte Standard-Profile zurückgesetzt.".into());
                        self.state.mark_dirty();
                    }
                    Err(e) => self.state.error_message = Some(format!("{e:#}")),
                }
            }
            PanelAction::LoadDepthMapDialog => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Tiefenkarte (.png, .jpg, .tif)", &["png", "jpg", "jpeg", "tif", "tiff"])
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
                            self.state.status_message = format!("Tiefenkarte geladen: {name}");
                            self.state.mark_dirty();
                        }
                        Err(e) => {
                            self.state.error_message =
                                Some(format!("Tiefenkarte konnte nicht geladen werden: {e:#}"));
                        }
                    }
                }
            }
            PanelAction::ClearDepthMap => {
                self.depth_map = None;
                self.state.depth_map_name = None;
                self.state.recipe.vintage_bokeh.depth_source = DepthSource::RadialZone;
                self.state.status_message = "Tiefenkarte entfernt (Optische Fokus-Zone aktiv)".into();
                self.state.mark_dirty();
            }
        }
    }
}

impl eframe::App for SpektrafilmStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker(ctx);

        if self.state.theme_dirty {
            theme::apply_studio_theme(ctx, &self.state.theme);
            let _ = self.state.theme.save(&self.state.store.ui_theme_path());
            self.state.theme_dirty = false;
        }

        // Handle Drag & Drop anywhere on the window
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for p in dropped {
            self.handle_file_path(&p, ctx);
        }

        // Global Undo / Redo keyboard shortcuts (Ctrl+Z, Ctrl+Y, Ctrl+Shift+Z)
        if !ctx.wants_keyboard_input() {
            let (do_undo, do_redo) = ctx.input(|i| {
                let cmd = i.modifiers.command || i.modifiers.ctrl;
                let undo = cmd && !i.modifiers.shift && i.key_pressed(egui::Key::Z);
                let redo = cmd
                    && (i.key_pressed(egui::Key::Y)
                        || (i.modifiers.shift && i.key_pressed(egui::Key::Z)));
                (undo, redo)
            });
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

        if theme_cfg.glass_ui {
            // === VARIANTE A: Full-bleed Canvas + Floating Semi-Transparent Smoked-Glass UI ===
            let glass_shadow = if theme_cfg.tactile_shadows {
                egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 22,
                    spread: 0,
                    color: Color32::from_black_alpha(120),
                }
            } else {
                egui::epaint::Shadow::NONE
            };
            let glass_r = CornerRadius::same(theme_cfg.corner_radius.saturating_add(4));
            let top_bar_est_h = if win_w < 1180.0 { 76.0 } else { 44.0 };
            let bot_bar_h = 30.0_f32;
            let right_inset = if self.state.inspector_collapsed {
                12.0
            } else {
                panel_default + 18.0
            };

            // 1. Edge-to-edge full-window canvas underneath all floating smoked-glass overlays
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    canvas::show_canvas(
                        ui,
                        &mut self.state,
                        self.processed_tex.as_ref(),
                        self.original_tex.as_ref(),
                        self.histogram.as_ref(),
                        self.depth_map.as_ref().map(|(_, dm)| dm.as_ref()),
                        [8.0, top_bar_est_h + 12.0, right_inset, bot_bar_h + 14.0],
                    );
                });

            // 2. Floating semi-transparent top bar
            let top_area = egui::Area::new(egui::Id::new("glass_top_bar"))
                .fixed_pos(Pos2::new(8.0, 8.0))
                .order(egui::Order::Middle)
                .show(ctx, |ui| {
                    let bar_w = (win_w - 16.0).max(200.0);
                    Frame::new()
                        .fill(theme_cfg.c_topbar_surface())
                        .stroke(Stroke::new(1.0_f32, theme_cfg.c_glass_border()))
                        .corner_radius(glass_r)
                        .shadow(glass_shadow)
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            let inner_w = (bar_w - 22.0).max(160.0);
                            ui.set_max_width(inner_w);
                            ui.set_width(inner_w);
                            self.show_top_bar_contents(ui, ctx, &theme_cfg);
                        });
                });
            let actual_top_bottom = top_area.response.rect.bottom();

            // 3. Floating semi-transparent bottom telemetry bar
            let bot_y = (win_h - bot_bar_h - 8.0).max(actual_top_bottom + 8.0);
            egui::Area::new(egui::Id::new("glass_status_bar"))
                .fixed_pos(Pos2::new(8.0, bot_y))
                .order(egui::Order::Middle)
                .show(ctx, |ui| {
                    let bar_w = (win_w - 16.0).max(200.0);
                    Frame::new()
                        .fill(theme_cfg.c_topbar_surface())
                        .stroke(Stroke::new(1.0_f32, theme_cfg.c_glass_border()))
                        .corner_radius(CornerRadius::same(theme_cfg.corner_radius.saturating_add(2)))
                        .shadow(glass_shadow)
                        .inner_margin(Margin::symmetric(12, 5))
                        .show(ui, |ui| {
                            let inner_w = (bar_w - 26.0).max(160.0);
                            ui.set_max_width(inner_w);
                            ui.set_width(inner_w);
                            self.show_status_bar_contents(ui, &theme_cfg);
                        });
                });

            // 4. Floating semi-transparent right studio inspector (collapsible for unobstructed viewing)
            if !self.state.inspector_collapsed {
                let insp_top = actual_top_bottom + 8.0;
                let insp_h = (bot_y - insp_top - 8.0).max(120.0);
                let insp_w = panel_default;
                let insp_x = (win_w - insp_w - 8.0).max(8.0);
                let mut panel_action = PanelAction::None;

                egui::Area::new(egui::Id::new("glass_inspector"))
                    .fixed_pos(Pos2::new(insp_x, insp_top))
                    .order(egui::Order::Middle)
                    .show(ctx, |ui| {
                        Frame::new()
                            .fill(theme_cfg.c_panel_surface())
                            .stroke(Stroke::new(1.0_f32, theme_cfg.c_glass_border()))
                            .corner_radius(glass_r)
                            .shadow(glass_shadow)
                            .inner_margin(Margin::symmetric(10, 10))
                            .show(ui, |ui| {
                                let inner_w = (insp_w - 22.0).max(180.0);
                                let inner_h = (insp_h - 22.0).max(80.0);
                                ui.set_max_width(inner_w);
                                ui.set_width(inner_w);
                                ui.set_min_height(inner_h);
                                ui.set_max_height(inner_h);
                                panel_action = panels::show_right_panel(ui, &mut self.state);
                            });
                    });
                self.handle_panel_action(panel_action, ctx);
            } else {
                // Tiny unobtrusive floating glass expand pill at top-right
                egui::Area::new(egui::Id::new("glass_inspector_pill"))
                    .anchor(Align2::RIGHT_TOP, Vec2::new(-12.0, actual_top_bottom + 10.0))
                    .order(egui::Order::Middle)
                    .show(ctx, |ui| {
                        Frame::new()
                            .fill(theme_cfg.c_panel_surface())
                            .stroke(Stroke::new(1.0_f32, theme_cfg.c_glass_border()))
                            .corner_radius(glass_r)
                            .shadow(glass_shadow)
                            .inner_margin(Margin::symmetric(6, 5))
                            .show(ui, |ui| {
                                if pill_button(ui, &theme_cfg, "‹ Inspector", false).clicked() {
                                    self.state.inspector_collapsed = false;
                                }
                            });
                    });
            }
        } else {
            // === CLASSIC DOCKED DARKROOM LAYOUT ===
            egui::TopBottomPanel::top("top_bar")
                .frame(
                    Frame::new()
                        .fill(theme_cfg.c_topbar())
                        .stroke(Stroke::new(1.0_f32, theme_cfg.c_border()))
                        .inner_margin(Margin::symmetric(10, 7)),
                )
                .show(ctx, |ui| {
                    self.show_top_bar_contents(ui, ctx, &theme_cfg);
                });

            egui::TopBottomPanel::bottom("status_bar")
                .frame(
                    Frame::new()
                        .fill(theme_cfg.c_topbar())
                        .stroke(Stroke::new(1.0_f32, theme_cfg.c_border()))
                        .inner_margin(Margin::symmetric(12, 5)),
                )
                .show(ctx, |ui| {
                    self.show_status_bar_contents(ui, &theme_cfg);
                });

            let mut panel_action = PanelAction::None;
            egui::SidePanel::right("controls_panel")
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
                    panel_action = panels::show_right_panel(ui, &mut self.state);
                });
            self.handle_panel_action(panel_action, ctx);

            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    canvas::show_canvas(
                        ui,
                        &mut self.state,
                        self.processed_tex.as_ref(),
                        self.original_tex.as_ref(),
                        self.histogram.as_ref(),
                        self.depth_map.as_ref().map(|(_, dm)| dm.as_ref()),
                        [0.0; 4],
                    );
                });
        }

        // Modal dialogs
        match export_dialog::show_dialogs(ctx, &mut self.state, self.busy_export) {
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
        }

        // Commit coalesced Undo snapshot once pointer is released (1 step per click or slider drag)
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        self.state.commit_undo_if_pending(pointer_down);

        // Trigger debounced preview render AFTER all UI panels & canvas ran so every click
        // schedules a repaint in the exact same frame (never stalling until the next mouse move!).
        if self.state.preview_dirty && self.preview_input.is_some() {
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
fn run_f64_subprocess(
    f64_bin: &Path,
    input: &Path,
    output: &Path,
    recipe: &StudioRecipe,
    data_dir: &Path,
    user_dir: &Path,
    depth_map: Option<&Path>,
    cancel: &AtomicBool,
) -> anyhow::Result<String> {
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
            anyhow::bail!("Export vom Nutzer abgebrochen");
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
                return Ok(format!(
                    "f64 Referenz-Export abgeschlossen ({}): {}",
                    recipe.export.output_color_space.display_name(),
                    output.display()
                ));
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
                    anyhow::bail!("spektrafilm-f64 beendet mit Status {status}");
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
            .with_title("Laterna Magica")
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
