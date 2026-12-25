use std::path::{Path, PathBuf};

use anyhow::Result;
use spektrafilm_lut::LutColorSpace;
use spektrafilm_studio::{
    LutEntry, PresetSummary, StudioRecipe, UserStore, WorkingColorSpace, WorkflowMode,
    is_raw_extension,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DroppedFileKind {
    Image,
    Lut,
    Recipe,
    PresetBundle,
    Unsupported,
}

pub fn classify_dropped_file(path: &Path) -> DroppedFileKind {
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
        Some("jpg" | "jpeg" | "png" | "tif" | "tiff") => DroppedFileKind::Image,
        Some("cube" | "vlt") => DroppedFileKind::Lut,
        Some("json") => DroppedFileKind::Recipe,
        _ => DroppedFileKind::Unsupported,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareMode {
    Off,
    Split,
}

/// Core UI state testable without creating a native window.
pub struct StudioAppState {
    pub store: UserStore,
    pub recipe: StudioRecipe,
    pub film_profiles: Vec<String>,
    pub print_profiles: Vec<String>,
    pub presets: Vec<PresetSummary>,
    pub luts: Vec<LutEntry>,
    pub selected_preset_id: Option<String>,
    pub current_image_path: Option<PathBuf>,
    pub image_dims: Option<(u32, u32)>,
    pub detected_icc: Option<WorkingColorSpace>,
    pub preview_dirty: bool,
    pub preview_rendering: bool,
    pub last_render_ms: Option<u64>,
    pub last_backend: String,
    pub compare_mode: CompareMode,
    pub split_ratio: f32,
    pub zoom: f32,
    pub last_fit_scale: f32,
    pub pan: [f32; 2],
    pub show_export_dialog: bool,
    pub show_batch_dialog: bool,
    pub show_s9_lut_dialog: bool,
    pub show_about_dialog: bool,
    pub s9_export_space: LutColorSpace,
    pub s9_export_size: usize,
    pub batch_input_dir: Option<PathBuf>,
    pub batch_output_dir: Option<PathBuf>,
    pub status_message: String,
    pub error_message: Option<String>,
}

impl StudioAppState {
    pub fn new(
        store: UserStore,
        film_profiles: Vec<String>,
        print_profiles: Vec<String>,
    ) -> Self {
        let presets = store.list_presets().unwrap_or_default();
        let luts = store.list_luts().unwrap_or_default();
        Self {
            store,
            recipe: StudioRecipe::default(),
            film_profiles,
            print_profiles,
            presets,
            luts,
            selected_preset_id: None,
            current_image_path: None,
            image_dims: None,
            detected_icc: None,
            preview_dirty: false,
            preview_rendering: false,
            last_render_ms: None,
            last_backend: "GPU".to_string(),
            compare_mode: CompareMode::Off,
            split_ratio: 0.5,
            zoom: 1.0,
            last_fit_scale: 1.0,
            pan: [0.0, 0.0],
            show_export_dialog: false,
            show_batch_dialog: false,
            show_s9_lut_dialog: false,
            show_about_dialog: false,
            s9_export_space: LutColorSpace::VLog,
            s9_export_size: 33,
            batch_input_dir: None,
            batch_output_dir: None,
            status_message: "Bereit – Foto oder Lumix-LUT laden".to_string(),
            error_message: None,
        }
    }

    pub fn refresh_user_library(&mut self) {
        self.presets = self.store.list_presets().unwrap_or_default();
        self.luts = self.store.list_luts().unwrap_or_default();
    }

    pub fn mark_dirty(&mut self) {
        self.preview_dirty = true;
    }

    pub fn set_color_space(&mut self, space: WorkingColorSpace) {
        if self.recipe.export.output_color_space != space {
            self.recipe.export.output_color_space = space;
            self.mark_dirty();
        }
    }

    pub fn set_mode(&mut self, mode: WorkflowMode) {
        if self.recipe.mode != mode {
            self.recipe.mode = mode;
            self.mark_dirty();
        }
    }

    pub fn import_lut_file(&mut self, path: &Path) -> Result<LutEntry> {
        let entry = self.store.import_lut(path)?;
        self.recipe.lut.lut_id = Some(entry.id.clone());
        self.recipe.lut.lut_name = Some(entry.display_name.clone());
        self.recipe.lut.input_space = entry.detected_space;
        if self.recipe.mode == WorkflowMode::Spektrafilm {
            self.recipe.mode = WorkflowMode::SpektrafilmPlusLut;
        }
        self.refresh_user_library();
        self.mark_dirty();
        self.status_message = format!("Lumix LUT importiert: {}", entry.display_name);
        Ok(entry)
    }

    pub fn save_current_preset(&mut self) -> Result<()> {
        if self.recipe.name.trim().is_empty() {
            self.recipe.name = "Mein Analog-Look".to_string();
        }
        let path = self.store.save_preset(&self.recipe)?;
        self.refresh_user_library();
        if let Some(stem) = path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.trim_end_matches(".sfrecipe.json").to_string())
        {
            self.selected_preset_id = Some(stem);
        }
        self.status_message = format!("Preset gespeichert: {}", self.recipe.name);
        Ok(())
    }

    pub fn load_preset_by_id(&mut self, id: &str) -> Result<()> {
        let rec = self.store.load_preset(id)?;
        self.recipe = rec;
        self.selected_preset_id = Some(id.to_string());
        self.mark_dirty();
        self.status_message = format!("Preset geladen: {}", self.recipe.name);
        Ok(())
    }

    pub fn reset_view(&mut self) {
        self.zoom = 1.0;
        self.pan = [0.0, 0.0];
    }

    /// Set zoom factor to true 1:1 actual pixels based on the canvas's most recent `fit_scale`.
    pub fn zoom_to_actual_pixels(&mut self) {
        self.zoom = (1.0 / self.last_fit_scale.max(0.05)).clamp(0.2, 8.0);
        self.pan = [0.0, 0.0];
    }
}
