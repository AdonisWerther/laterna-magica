#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{ColorImage, ComboBox, RichText, TextureHandle, TextureOptions};
use spektrafilm_gui::canvas;
use spektrafilm_gui::export_dialog::{self, DialogAction};
use spektrafilm_gui::panels::{self, PanelAction};
use spektrafilm_gui::state::{CompareMode, DroppedFileKind, StudioAppState, classify_dropped_file};
use spektrafilm_gui::theme::{self, ACCENT_AMBER, TEXT_MUTED};
use spektrafilm_lut::sanitize_lumix_filename;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    ExportBackend, LoadedImage, StudioEngine, StudioRecipe, UserStore, WorkingColorSpace,
    encode_linear_rec2020_to_space, is_raw_extension, load_image, save_image,
};

const PREVIEW_MAX_DIM: u32 = 1600;

enum WorkerMsg {
    ImageLoaded {
        path: PathBuf,
        loaded: Box<LoadedImage>,
        original_display: ColorImage,
    },
    PreviewDone {
        generation: u64,
        image: ColorImage,
        elapsed_ms: u64,
        backend: String,
    },
    JobFinished(String),
    Error(String),
}

struct SpektrafilmStudioApp {
    engine: Arc<StudioEngine>,
    state: StudioAppState,
    loaded_image: Option<Arc<LoadedImage>>,
    original_tex: Option<TextureHandle>,
    processed_tex: Option<TextureHandle>,
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
    render_gen: u64,
    last_dirty_at: Option<Instant>,
    busy_export: bool,
    cancel_export: Arc<AtomicBool>,
}

impl SpektrafilmStudioApp {
    fn new(cc: &eframe::CreationContext<'_>, initial_file: Option<PathBuf>) -> Self {
        theme::apply_darkroom_theme(&cc.egui_ctx);

        let data_dir = locate_data_dir();
        let store = UserStore::default_portable_near_exe();
        let engine = Arc::new(
            StudioEngine::new(&data_dir)
                .unwrap_or_else(|e| panic!("Spektrafilm data/ nicht gefunden ({}): {e:#}", data_dir.display())),
        );
        let films = engine.list_film_profiles().unwrap_or_default();
        let papers = engine.list_print_profiles().unwrap_or_default();
        let state = StudioAppState::new(store, films, papers);
        let (tx, rx) = mpsc::channel();

        let mut app = Self {
            engine,
            state,
            loaded_image: None,
            original_tex: None,
            processed_tex: None,
            tx,
            rx,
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
                match std::fs::read_to_string(path).and_then(|s| {
                    StudioRecipe::from_json_str(&s)
                        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
                }) {
                    Ok(rec) => {
                        self.state.recipe = rec;
                        self.state.mark_dirty();
                        self.state.status_message = format!("Rezept geladen: {}", path.display());
                    }
                    Err(e) => {
                        self.state.error_message = Some(format!("Rezept konnte nicht geladen werden: {e}"));
                    }
                }
            }
            DroppedFileKind::PresetBundle => match self.state.store.import_preset_bundle(path) {
                Ok(rec) => {
                    self.state.recipe = rec;
                    self.state.refresh_user_library();
                    self.state.mark_dirty();
                    self.state.status_message = "Preset-Bundle importiert".to_string();
                }
                Err(e) => {
                    self.state.error_message = Some(format!("Bundle-Import fehlgeschlagen: {e:#}"));
                }
            },
            DroppedFileKind::Unsupported => {
                self.state.error_message = Some(format!("Dateityp nicht unterstützt: {}", path.display()));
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
        self.state.status_message = format!("Lade {}…", path.file_name().unwrap_or_default().to_string_lossy());
        self.state.preview_rendering = true;
        std::thread::spawn(move || {
            match load_image(&path, fallback) {
                Ok(loaded) => {
                    let preview_orig =
                        spektrafilm_studio::engine::resize_max_dim(&loaded.linear_rec2020, PREVIEW_MAX_DIM);
                    let display = imagebuf_to_egui_color_image(&preview_orig);
                    let _ = tx.send(WorkerMsg::ImageLoaded {
                        path,
                        loaded: Box::new(loaded),
                        original_display: display,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!("Bild konnte nicht geladen werden: {e:#}")));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_preview_render(&mut self, ctx: egui::Context) {
        let Some(loaded) = self.loaded_image.clone() else {
            return;
        };
        self.render_gen += 1;
        let generation = self.render_gen;
        let engine = self.engine.clone();
        let recipe = self.state.recipe.clone();
        let store = self.state.store.clone();
        let tx = self.tx.clone();
        self.state.preview_dirty = false;
        self.state.preview_rendering = true;

        std::thread::spawn(move || {
            match engine.render_image(
                &loaded.linear_rec2020,
                &recipe,
                &store,
                Some(PREVIEW_MAX_DIM),
                Some(ExportBackend::GpuF32),
            ) {
                Ok(res) => {
                    let display = imagebuf_to_egui_color_image(&res.linear_rec2020);
                    let _ = tx.send(WorkerMsg::PreviewDone {
                        generation,
                        image: display,
                        elapsed_ms: res.elapsed_ms,
                        backend: res.backend_used,
                    });
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::Error(format!("Vorschau-Fehler: {e:#}")));
                }
            }
            ctx.request_repaint();
        });
    }

    fn spawn_full_export(&mut self, out_path: PathBuf, ctx: egui::Context) {
        let Some(loaded) = self.loaded_image.clone() else {
            return;
        };
        let input_path = self.state.current_image_path.clone();
        let engine = self.engine.clone();
        let recipe = self.state.recipe.clone();
        let store = self.state.store.clone();
        let tx = self.tx.clone();
        let cancel = self.cancel_export.clone();
        cancel.store(false, Ordering::Relaxed);
        self.busy_export = true;
        self.state.status_message = format!("Exportiere 100% Originalauflösung nach {}…", out_path.display());

        std::thread::spawn(move || {
            // Delegate true f64 reference export to sibling `spektrafilm-f64.exe` when present
            if recipe.export.backend == ExportBackend::CpuF64 {
                if let (Some(src_path), Some(f64_bin)) = (input_path.as_deref(), locate_f64_cli()) {
                    match run_f64_subprocess(&f64_bin, src_path, &out_path, &recipe, engine.data_dir(), store.root(), &cancel) {
                        Ok(msg) => {
                            let _ = tx.send(WorkerMsg::JobFinished(msg));
                            ctx.request_repaint();
                            return;
                        }
                        Err(e) => {
                            let _ = tx.send(WorkerMsg::Error(format!("f64 Referenz-Export fehlgeschlagen: {e:#}")));
                            ctx.request_repaint();
                            return;
                        }
                    }
                }
            }

            let res = engine
                .render_image(&loaded.linear_rec2020, &recipe, &store, None, None)
                .and_then(|rendered| {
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
                    let _ = tx.send(WorkerMsg::Error(format!("LUT-Export fehlgeschlagen: {e:#}")));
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
                    original_display,
                } => {
                    self.state.current_image_path = Some(path.clone());
                    self.state.image_dims = Some((
                        loaded.metadata.original_width,
                        loaded.metadata.original_height,
                    ));
                    self.state.detected_icc = loaded.metadata.detected_icc;
                    self.state.reset_view();
                    self.original_tex = Some(ctx.load_texture(
                        "original_preview",
                        original_display,
                        TextureOptions::LINEAR,
                    ));
                    self.loaded_image = Some(Arc::from(loaded));
                    self.state.status_message = format!(
                        "Geladen: {} ({}×{})",
                        path.file_name().unwrap_or_default().to_string_lossy(),
                        self.state.image_dims.unwrap().0,
                        self.state.image_dims.unwrap().1
                    );
                    self.spawn_preview_render(ctx.clone());
                }
                WorkerMsg::PreviewDone {
                    generation,
                    image,
                    elapsed_ms,
                    backend,
                } => {
                    if generation == self.render_gen {
                        self.processed_tex = Some(ctx.load_texture(
                            "processed_preview",
                            image,
                            TextureOptions::LINEAR,
                        ));
                        self.state.last_render_ms = Some(elapsed_ms);
                        self.state.last_backend = backend;
                        self.state.preview_rendering = false;
                    }
                }
                WorkerMsg::JobFinished(msg) => {
                    self.busy_export = false;
                    self.state.status_message = msg;
                }
                WorkerMsg::Error(err) => {
                    self.busy_export = false;
                    self.state.preview_rendering = false;
                    self.state.error_message = Some(err);
                }
            }
        }
    }
}

impl eframe::App for SpektrafilmStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker(ctx);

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

        // Debounce rapid slider drags (~50 ms) before triggering preview render
        if self.state.preview_dirty && self.loaded_image.is_some() {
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

        // Top toolbar
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Öffnen…").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter(
                            "Fotos & RAW",
                            &["jpg", "jpeg", "png", "tif", "tiff", "rw2", "dng", "arw", "cr2", "cr3", "nef", "orf"],
                        )
                        .pick_file()
                    {
                        self.handle_file_path(&path, ctx);
                    }
                }
                if ui.button("Batch…").clicked() {
                    self.state.show_batch_dialog = true;
                }
                ui.separator();

                let split_active = self.state.compare_mode == CompareMode::Split;
                if ui
                    .selectable_label(split_active, "Split-Vergleich")
                    .on_hover_text("Oder jederzeit Leertaste gedrückt halten für Originalbild")
                    .clicked()
                {
                    self.state.compare_mode = if split_active {
                        CompareMode::Off
                    } else {
                        CompareMode::Split
                    };
                }
                if ui.button("Fit").clicked() {
                    self.state.reset_view();
                }
                if ui.button("100%").clicked() {
                    self.state.zoom_to_actual_pixels();
                }
                ui.separator();

                ComboBox::from_id_salt("top_color_space")
                    .selected_text(self.state.recipe.export.output_color_space.display_name())
                    .show_ui(ui, |ui| {
                        let mut cs = self.state.recipe.export.output_color_space;
                        ui.selectable_value(&mut cs, WorkingColorSpace::AdobeRgb, "Adobe RGB (1998)");
                        ui.selectable_value(&mut cs, WorkingColorSpace::Srgb, "sRGB");
                        self.state.set_color_space(cs);
                    });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("?").on_hover_text("Über Spektrafilm Studio & Lizenzen").clicked() {
                        self.state.show_about_dialog = true;
                    }
                    let export_btn = egui::Button::new(RichText::new("Export (100%)").strong().color(egui::Color32::BLACK))
                        .fill(ACCENT_AMBER);
                    if ui
                        .add_enabled(self.loaded_image.is_some() && !self.busy_export, export_btn)
                        .clicked()
                    {
                        self.state.show_export_dialog = true;
                    }
                });
            });
        });

        // Bottom status bar
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(err) = &self.state.error_message {
                    ui.label(RichText::new(format!("Fehler: {err}")).color(egui::Color32::from_rgb(240, 100, 100)));
                } else {
                    ui.label(RichText::new(&self.state.status_message).small());
                }
                if self.busy_export && ui.small_button("Abbrechen").clicked() {
                    self.cancel_export.store(true, Ordering::Relaxed);
                    self.state.status_message = "Abbruch angefordert…".to_string();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("Export: 100% Original")
                            .small()
                            .strong()
                            .color(ACCENT_AMBER),
                    );
                    if let Some(ms) = self.state.last_render_ms {
                        ui.separator();
                        ui.label(
                            RichText::new(format!("{}: {ms} ms", self.state.last_backend))
                                .small()
                                .color(TEXT_MUTED),
                        );
                    }
                    if let Some((w, h)) = self.state.image_dims {
                        ui.separator();
                        ui.label(RichText::new(format!("{w}×{h} px")).small().color(TEXT_MUTED));
                    }
                });
            });
        });

        // Right editing sidebar
        egui::SidePanel::right("controls_panel")
            .resizable(true)
            .default_width(330.0)
            .min_width(290.0)
            .show(ctx, |ui| {
                match panels::show_right_panel(ui, &mut self.state) {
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
                                    self.state.status_message = format!("Bundle gespeichert: {}", out.display());
                                }
                                Err(e) => {
                                    self.state.error_message = Some(format!("Bundle-Export fehlgeschlagen: {e:#}"));
                                }
                            }
                        }
                    }
                    PanelAction::OpenS9LutExportDialog => {
                        self.state.show_s9_lut_dialog = true;
                    }
                }
            });

        // Central preview canvas
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                canvas::show_canvas(
                    ui,
                    &mut self.state,
                    self.processed_tex.as_ref(),
                    self.original_tex.as_ref(),
                );
            });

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
    }
}

fn imagebuf_to_egui_color_image(linear_rec2020: &ImageBuf) -> ColorImage {
    // Always convert linear Rec.2020 cleanly to sRGB for egui window display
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

fn run_f64_subprocess(
    f64_bin: &Path,
    input: &Path,
    output: &Path,
    recipe: &StudioRecipe,
    data_dir: &Path,
    user_dir: &Path,
    cancel: &AtomicBool,
) -> anyhow::Result<String> {
    let tmp_recipe = std::env::temp_dir().join(format!(
        "sf_f64_recipe_{}.sfrecipe.json",
        std::process::id()
    ));
    std::fs::write(&tmp_recipe, recipe.to_json_pretty()?)?;

    let mut child = Command::new(f64_bin)
        .args([
            "render",
            "--input",
            input.to_str().unwrap_or_default(),
            "--output",
            output.to_str().unwrap_or_default(),
            "--recipe",
            tmp_recipe.to_str().unwrap_or_default(),
            "--backend",
            "cpu-f64",
            "--data-dir",
            data_dir.to_str().unwrap_or_default(),
            "--user-dir",
            user_dir.to_str().unwrap_or_default(),
            "--overwrite",
            "--json",
        ])
        .spawn()?;

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&tmp_recipe);
            anyhow::bail!("Export vom Nutzer abgebrochen");
        }
        if let Some(status) = child.try_wait()? {
            let _ = std::fs::remove_file(&tmp_recipe);
            if status.success() {
                return Ok(format!(
                    "f64 Referenz-Export abgeschlossen ({}): {}",
                    recipe.export.output_color_space.display_name(),
                    output.display()
                ));
            } else {
                anyhow::bail!("spektrafilm-f64 beendet mit Status {status}");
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
        let out_path = out_dir.join(format!("{stem}_analog.{ext}"));
        engine.render_file_to_file(file, &out_path, recipe, store, None, None, true)?;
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
    for candidate in [PathBuf::from("data"), PathBuf::from("../data"), PathBuf::from("../../data")] {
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
            .with_title("Spektrafilm Studio")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([900.0, 600.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "Spektrafilm Studio",
        options,
        Box::new(move |cc| Ok(Box::new(SpektrafilmStudioApp::new(cc, initial_file)))),
    )
}
