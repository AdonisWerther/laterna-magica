use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spektrafilm_core::pipeline::Pipeline;
use spektrafilm_core::profile;
use spektrafilm_gpu::ComputeBackend;
use spektrafilm_gpu::cpu_backend::CpuBackend;
use spektrafilm_lut::{Lut3D, LutColorSpace};
use spektrafilm_math::colorspace::{
    ADOBE_RGB_TO_XYZ_F64, REC2020_TO_XYZ_F64, SRGB_TO_XYZ_F64, XYZ_TO_ADOBE_RGB_F64,
    XYZ_TO_REC2020_F64, XYZ_TO_SRGB_F64, XYZ_TO_VGAMUT_F64, adobe_rgb_decode, adobe_rgb_encode,
    convert_rgb_linear, srgb_decode_f64, srgb_encode_f64, vlog_encode,
};
use spektrafilm_math::gaussian;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

use crate::analog_defects;
use crate::catalog::ProfileSummary;
use crate::chromatic_aberration;
use crate::io::{load_image, save_image};
use crate::lut_bake;
use crate::mode3;
use crate::paper_frame;
use crate::recipe::{
    ExportBackend, LutPlacement, PreConditioningParams, StudioRecipe, WorkingColorSpace,
    WorkflowMode,
};
use crate::reference_match;
use crate::scanner_fx;
use crate::store::UserStore;
use crate::vintage_bokeh::{self, DepthMapBuf};

/// Global full-frame pixel geometry for resolution-independent, tile-seamless spatial effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullFrameCoord {
    pub full_width: u32,
    pub full_height: u32,
    pub origin_x: u32,
    pub origin_y: u32,
}

impl FullFrameCoord {
    pub fn full(width: u32, height: u32) -> Self {
        Self {
            full_width: width.max(1),
            full_height: height.max(1),
            origin_x: 0,
            origin_y: 0,
        }
    }

    pub fn full_long(self) -> f32 {
        self.full_width.max(self.full_height).max(1) as f32
    }
}

#[derive(Debug, Clone)]
pub struct RenderResult {
    pub linear_rec2020: ImageBuf,
    pub elapsed_ms: u64,
    pub backend_used: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderSummary {
    pub input_path: String,
    pub output_path: String,
    pub input_width: u32,
    pub input_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub color_space: WorkingColorSpace,
    pub backend_used: String,
    pub elapsed_ms: u64,
}

/// Unified render engine shared by Windows GUI, CLI, MCP server, and Phase 2 Android FFI.
pub struct StudioEngine {
    data_dir: PathBuf,
    gpu_backend: Option<Arc<dyn ComputeBackend>>,
    cpu_backend: Arc<dyn ComputeBackend>,
}

impl StudioEngine {
    pub fn new(data_dir: impl Into<PathBuf>) -> Result<Self> {
        let data_dir = data_dir.into();
        if !data_dir.join("profiles").is_dir() {
            bail!(
                "Spektrafilm data directory missing 'profiles' folder: {}",
                data_dir.display()
            );
        }
        let cpu_backend: Arc<dyn ComputeBackend> = Arc::new(CpuBackend);
        let selected = spektrafilm_gpu::select_backend();
        let gpu_backend: Option<Arc<dyn ComputeBackend>> = if selected.name().contains("cpu") {
            None
        } else {
            Some(Arc::from(selected))
        };
        Ok(Self {
            data_dir,
            gpu_backend,
            cpu_backend,
        })
    }

    /// Construct a CPU-only engine without probing/initializing a GPU (`wgpu`) adapter.
    /// Ideal for `spektrafilm-f64` reference exports so the subprocess never contends with the
    /// GUI's active Vulkan/DX12 device.
    pub fn new_cpu_only(data_dir: impl Into<PathBuf>) -> Result<Self> {
        let data_dir = data_dir.into();
        if !data_dir.join("profiles").is_dir() {
            bail!(
                "Spektrafilm data directory missing 'profiles' folder: {}",
                data_dir.display()
            );
        }
        let cpu_backend: Arc<dyn ComputeBackend> = Arc::new(CpuBackend);
        Ok(Self {
            data_dir,
            gpu_backend: None,
            cpu_backend,
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn has_gpu(&self) -> bool {
        self.gpu_backend.is_some()
    }

    pub fn select_backend(&self, requested: ExportBackend) -> Arc<dyn ComputeBackend> {
        match requested {
            ExportBackend::GpuF32 => self
                .gpu_backend
                .clone()
                .unwrap_or_else(|| self.cpu_backend.clone()),
            ExportBackend::CpuF64 => self.cpu_backend.clone(),
        }
    }

    /// List all bundled film profiles (negative, positive, B&W) sorted alphabetically.
    pub fn list_film_profiles(&self) -> Result<Vec<String>> {
        Ok(self
            .list_film_profile_summaries(None)?
            .into_iter()
            .map(|s| s.id)
            .collect())
    }

    /// List all bundled print paper profiles sorted alphabetically.
    pub fn list_print_profiles(&self) -> Result<Vec<String>> {
        Ok(self
            .list_print_profile_summaries(None)?
            .into_iter()
            .map(|s| s.id)
            .collect())
    }

    /// Rich film profile catalog merging bundled `data/profiles/` with optional user overlay updates.
    pub fn list_film_profile_summaries(&self, overlay_dir: Option<&Path>) -> Result<Vec<ProfileSummary>> {
        self.list_profile_summaries_by_kind(true, overlay_dir)
    }

    /// Rich print paper & cinema print film catalog merging bundled + overlay profiles.
    pub fn list_print_profile_summaries(&self, overlay_dir: Option<&Path>) -> Result<Vec<ProfileSummary>> {
        self.list_profile_summaries_by_kind(false, overlay_dir)
    }

    fn list_profile_summaries_by_kind(
        &self,
        want_film: bool,
        overlay_dir: Option<&Path>,
    ) -> Result<Vec<ProfileSummary>> {
        let mut by_id: BTreeMap<String, ProfileSummary> = BTreeMap::new();

        // 1. Bundled profiles first
        let bundled = self.data_dir.join("profiles");
        Self::scan_profiles_dir(&bundled, want_film, false, &mut by_id)?;

        // 2. Overlay profiles override or extend bundled catalog
        if let Some(ov) = overlay_dir {
            let ov_profiles = ov.join("profiles");
            if ov_profiles.is_dir() {
                Self::scan_profiles_dir(&ov_profiles, want_film, true, &mut by_id)?;
            }
        }

        let mut list: Vec<ProfileSummary> = by_id.into_values().collect();
        list.sort_by(|a, b| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()));
        Ok(list)
    }

    fn scan_profiles_dir(
        dir: &Path,
        want_film: bool,
        is_user_override: bool,
        out: &mut BTreeMap<String, ProfileSummary>,
    ) -> Result<()> {
        if !dir.is_dir() {
            return Ok(());
        }
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(prof) = profile::load_profile(&path) else {
                continue;
            };
            let is_paper = prof.info.support.eq_ignore_ascii_case("paper")
                || prof.info.stage.eq_ignore_ascii_case("printing");
            if (want_film && !is_paper) || (!want_film && is_paper) {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    let summary = ProfileSummary::from_profile(stem.to_string(), &prof, is_user_override);
                    out.insert(stem.to_string(), summary);
                }
            }
        }
        Ok(())
    }

    /// Load a profile by stem name, preferring `overlay_dir/profiles/<name>.json` if present.
    pub fn load_profile_with_overlay(
        &self,
        name: &str,
        overlay_dir: Option<&Path>,
    ) -> Result<profile::Profile> {
        if let Some(ov) = overlay_dir {
            let candidate = ov.join("profiles").join(format!("{name}.json"));
            if candidate.is_file() {
                return profile::load_profile(&candidate).map_err(|e| {
                    anyhow::anyhow!("failed to load overlay profile '{}': {e}", candidate.display())
                });
            }
        }
        profile::load_profile_by_name(&self.data_dir, name)
            .map_err(|e| anyhow::anyhow!("failed to load profile '{name}': {e}"))
    }

    /// Render an in-memory linear `ITU-R BT.2020` image through the active workflow mode.
    /// When `max_dim` is `None`, output dimensions are guaranteed to equal input dimensions (100% original resolution).
    pub fn render_image(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
    ) -> Result<RenderResult> {
        self.render_image_with_context(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            None,
            None,
        )
    }

    /// Backwards-compatible tile-origin wrapper delegating to `render_image_with_context`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_image_with_origin(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        origin_x: u32,
        origin_y: u32,
    ) -> Result<RenderResult> {
        let coord = FullFrameCoord {
            full_width: input_linear_rec2020.width + origin_x,
            full_height: input_linear_rec2020.height + origin_y,
            origin_x,
            origin_y,
        };
        self.render_image_with_context(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            Some(coord),
            None,
        )
    }

    /// Full-context render supporting global `FullFrameCoord` (for seamless tiled exports) and
    /// an optional per-photo external `DepthMapBuf` for Vintage Bokeh & LoCA.
    #[allow(clippy::too_many_arguments)]
    pub fn render_image_with_context(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        coord: Option<FullFrameCoord>,
        depth_map: Option<&DepthMapBuf>,
    ) -> Result<RenderResult> {
        self.render_image_internal(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            coord,
            depth_map,
            None,
            None,
        )?
        .ok_or_else(|| anyhow::anyhow!("render unexpectedly cancelled"))
    }

    /// Cancellable render for interactive GUI previews: returns `Ok(None)` immediately when `cancel`
    /// is raised by a newer user interaction so stale bokeh renders never pile up.
    #[allow(clippy::too_many_arguments)]
    pub fn render_image_cancellable(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        coord: Option<FullFrameCoord>,
        depth_map: Option<&DepthMapBuf>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<RenderResult>> {
        self.render_image_internal(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            coord,
            depth_map,
            None,
            cancel,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_image_internal(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        coord: Option<FullFrameCoord>,
        depth_map: Option<&DepthMapBuf>,
        precomputed_ae_ev: Option<f32>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<RenderResult>> {
        recipe.validate()?;
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(None);
        }
        let start = Instant::now();
        let backend_choice = force_backend.unwrap_or(recipe.export.backend);
        let backend = self.select_backend(backend_choice);
        let backend_name = if backend.name().contains("cpu") {
            if cfg!(feature = "precision-f64") {
                "cpu-f64".to_string()
            } else {
                "cpu-f32".to_string()
            }
        } else {
            backend.name().to_string()
        };

        let working = match max_dim {
            Some(m) if m > 0 => resize_max_dim(input_linear_rec2020, m),
            _ => input_linear_rec2020.clone(),
        };
        if recipe.is_pure_passthrough() {
            return Ok(Some(RenderResult {
                linear_rec2020: working,
                elapsed_ms: start.elapsed().as_millis() as u64,
                backend_used: "original".to_string(),
            }));
        }
        let eff_coord = coord.unwrap_or_else(|| FullFrameCoord::full(working.width, working.height));

        // 1. Digital/AI pre-conditioning (softening + highlight headroom)
        let mut conditioned = apply_preconditioning(&working, &recipe.preconditioning);

        // Hoist physical camera auto-exposure BEFORE pre-film Light Leaks / Bokeh / CA by scaling
        // linear scene pixels directly by 2^ae_ev (matching `filming.rs`) WITHOUT touching
        // `exposure_compensation_ev`, which `enlarger.print_exposure_compensation` would otherwise
        // invert and cancel out! Skip AE completely when no film emulation is active.
        let mut effective_recipe = recipe.clone();
        let film_stage_active = effective_recipe.film_active
            && effective_recipe.mode != WorkflowMode::LutPlusAnalogOptics;
        let has_pre_film_fx = effective_recipe.vintage_bokeh.active
            || effective_recipe.chromatic_aberration.active
            || effective_recipe.analog_defects.light_leaks.active;
        let hoisted_ae_ev = if !film_stage_active {
            effective_recipe.runtime.camera.auto_exposure = false;
            None
        } else if let Some(ev) = precomputed_ae_ev {
            effective_recipe.runtime.camera.auto_exposure = false;
            Some(ev)
        } else if effective_recipe.runtime.camera.auto_exposure && has_pre_film_fx {
            let rgb_to_xyz =
                spektrafilm_core::stages::filming::input_colorspace_to_xyz("ITU-R BT.2020");
            let ae_ev = spektrafilm_core::stages::filming::measure_autoexposure_ev(
                &conditioned,
                &rgb_to_xyz,
                &effective_recipe.runtime.camera.auto_exposure_method,
            );
            effective_recipe.runtime.camera.auto_exposure = false;
            Some(ae_ev)
        } else {
            None
        };
        if let Some(ae_ev) = hoisted_ae_ev {
            if ae_ev.is_finite() && ae_ev.abs() > 1e-6 {
                let scale = 2.0_f64.powf(ae_ev as f64);
                conditioned.data.par_iter_mut().for_each(|v| {
                    let s = to_f64(*v);
                    *v = from_f64(if s.is_finite() { (s * scale).max(0.0) } else { 0.0 });
                });
            }
        }
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(None);
        }

        // 2. Pre-film Vintage & Swirly Bokeh (linear BT.2020)
        let Some(after_bokeh) = vintage_bokeh::apply_vintage_bokeh_cancellable(
            &conditioned,
            &effective_recipe.vintage_bokeh,
            depth_map,
            eff_coord,
            cancel,
        ) else {
            return Ok(None);
        };

        // 3. Pre-film Spectral Lateral + Longitudinal Chromatic Aberration (linear BT.2020)
        let after_ca = chromatic_aberration::apply_chromatic_aberration(
            &after_bokeh,
            &effective_recipe.chromatic_aberration,
            &effective_recipe.vintage_bokeh,
            depth_map,
            eff_coord,
        );
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(None);
        }

        // 4. Pre-film Spectral Camera Light Leaks (linear BT.2020 BEFORE film H&D shoulder & halation!)
        let pre_film_ready = analog_defects::apply_light_leaks(
            &after_ca,
            &effective_recipe.analog_defects.light_leaks,
            eff_coord,
        );

        let loaded_lut = match (&effective_recipe.mode, &effective_recipe.lut.lut_id) {
            (WorkflowMode::Spektrafilm, _) => None,
            (_, Some(lut_id)) => {
                let path = store.resolve_lut(lut_id)?;
                Some(Lut3D::from_file(&path)?)
            }
            (_, None) => None,
        };

        let overlay_dir = store.spektrafilm_overlay_dir();
        let overlay_opt = overlay_dir.is_dir().then_some(overlay_dir.as_path());

        // Resolve film positive/B&W traits for physically accurate post-film scratch polarity & color
        let (film_is_positive, film_is_bw) = if !film_stage_active {
            (false, false)
        } else if let Ok(f) = self.load_profile_with_overlay(&effective_recipe.film_profile, overlay_opt) {
            (f.is_positive(), f.is_bw())
        } else {
            (false, false)
        };

        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(None);
        }

        // 5. Core workflow branch
        let mut result_img = match effective_recipe.mode {
            WorkflowMode::Spektrafilm => {
                if effective_recipe.film_active {
                    self.run_spektrafilm_core(
                        &pre_film_ready,
                        &effective_recipe,
                        overlay_opt,
                        &*backend,
                    )?
                } else {
                    pre_film_ready
                }
            }
            WorkflowMode::SpektrafilmPlusLut => {
                let mut img = pre_film_ready;
                if let Some(ref lut) = loaded_lut {
                    if effective_recipe.lut.placement == LutPlacement::PreFilm {
                        img = apply_lut_to_linear_rec2020(
                            &img,
                            lut,
                            effective_recipe.lut.input_space,
                            effective_recipe.lut.strength,
                        );
                    }
                }
                if effective_recipe.film_active {
                    img = self.run_spektrafilm_core(&img, &effective_recipe, overlay_opt, &*backend)?;
                }
                if let Some(ref lut) = loaded_lut {
                    if effective_recipe.lut.placement == LutPlacement::PostFilm {
                        img = apply_lut_to_linear_rec2020(
                            &img,
                            lut,
                            effective_recipe.lut.input_space,
                            effective_recipe.lut.strength,
                        );
                    }
                }
                img
            }
            WorkflowMode::LutPlusAnalogOptics => mode3::render_lut_plus_analog_optics(
                &pre_film_ready,
                &effective_recipe,
                loaded_lut.as_ref(),
                &*backend,
            ),
        };

        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(None);
        }

        // 5b. Pointwise OKLab residual reference color grade (before scanner noise, scratches & paper border)
        result_img =
            reference_match::apply_reference_grade(&result_img, &effective_recipe.reference_grade);

        // 6. Post-scan photonic scanner light noise & shadow read noise (across all 3 modes)
        result_img = scanner_fx::apply_scanner_light_noise(
            &result_img,
            &effective_recipe.scanner_fx,
            eff_coord.origin_x,
            eff_coord.origin_y,
        );

        // 7. Post-film procedural emulsion scratches, dust specks & lint/hair fibers
        result_img = analog_defects::apply_scratches_and_dust(
            &result_img,
            &effective_recipe.analog_defects.scratches,
            film_is_positive,
            film_is_bw,
            eff_coord,
        );

        // 8. Final physical photo-paper frame/border (ONLY on full-frame renders; tiled export
        //    applies the frame once after stitching all full-resolution tiles!).
        if coord.is_none() && effective_recipe.paper_frame.active {
            let paper_base = self.resolve_paper_base_rec2020(&effective_recipe, overlay_opt);
            result_img = paper_frame::apply_paper_frame(
                &result_img,
                &effective_recipe.paper_frame,
                paper_base,
            );
        }

        Ok(Some(RenderResult {
            linear_rec2020: result_img,
            elapsed_ms: start.elapsed().as_millis() as u64,
            backend_used: backend_name,
        }))
    }

    /// Resolve the physical unexposed paper-white reflectance (linear BT.2020) from the active
    /// print paper profile (`recipe.print_profile` or film's `target_print` or default lab paper).
    pub fn resolve_paper_base_rec2020(
        &self,
        recipe: &StudioRecipe,
        overlay_dir: Option<&Path>,
    ) -> Option<[f64; 3]> {
        let paper_id = if let Some(ref explicit) = recipe.print_profile {
            explicit.clone()
        } else if let Ok(film) = self.load_profile_with_overlay(&recipe.film_profile, overlay_dir) {
            if let Some(ref target) = film.info.target_print {
                target.clone()
            } else if film.is_bw() {
                "ilford_mgrc_deluxe_grade2".to_string()
            } else {
                "kodak_portra_endura".to_string()
            }
        } else {
            "kodak_portra_endura".to_string()
        };
        let prof = self.load_profile_with_overlay(&paper_id, overlay_dir).ok()?;
        Some(paper_frame::compute_paper_base_rec2020(&prof))
    }

    /// Load an input file, render through `recipe`, and save with ICC profile (non-destructive by default).
    #[allow(clippy::too_many_arguments)]
    pub fn render_file_to_file(
        &self,
        input: &Path,
        output: &Path,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        overwrite: bool,
    ) -> Result<RenderSummary> {
        self.render_file_to_file_with_depth(
            input,
            output,
            recipe,
            store,
            max_dim,
            force_backend,
            overwrite,
            None,
        )
    }

    /// Load an input file, render through `recipe` with an optional external `DepthMapBuf`, and save with ICC.
    #[allow(clippy::too_many_arguments)]
    pub fn render_file_to_file_with_depth(
        &self,
        input: &Path,
        output: &Path,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        overwrite: bool,
        depth_map: Option<&DepthMapBuf>,
    ) -> Result<RenderSummary> {
        guard_non_destructive(input, output, overwrite)?;
        let fallback_space = recipe
            .input_color_space_override
            .unwrap_or(recipe.export.output_color_space);
        let loaded = load_image(input, fallback_space)?;
        let long_dim = loaded.linear_rec2020.width.max(loaded.linear_rec2020.height);
        let rendered = if max_dim.is_none() && long_dim > 2560 {
            crate::tiled::render_image_tiled_with_depth(
                self,
                &loaded.linear_rec2020,
                recipe,
                store,
                2048,
                64,
                force_backend,
                depth_map,
                None,
                None,
            )?
        } else {
            self.render_image_with_context(
                &loaded.linear_rec2020,
                recipe,
                store,
                max_dim,
                force_backend,
                None,
                depth_map,
            )?
        };

        save_image(
            output,
            &rendered.linear_rec2020,
            &recipe.export,
            &self.data_dir,
            Some(&loaded.metadata),
        )?;

        Ok(RenderSummary {
            input_path: input.display().to_string(),
            output_path: output.display().to_string(),
            input_width: loaded.metadata.original_width,
            input_height: loaded.metadata.original_height,
            output_width: rendered.linear_rec2020.width,
            output_height: rendered.linear_rec2020.height,
            color_space: recipe.export.output_color_space,
            backend_used: rendered.backend_used,
            elapsed_ms: rendered.elapsed_ms,
        })
    }

    /// Bake the color transform of `recipe` into a Lumix S9 / LUMIX Lab-compatible 3D `.cube` LUT.
    pub fn bake_lumix_lut(
        &self,
        recipe: &StudioRecipe,
        store: &UserStore,
        input_space: LutColorSpace,
        size: usize,
        output: &Path,
    ) -> Result<()> {
        lut_bake::bake_lumix_lut(self, recipe, store, input_space, size, output)
    }

    pub(crate) fn run_spektrafilm_core(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        overlay_dir: Option<&Path>,
        backend: &dyn ComputeBackend,
    ) -> Result<ImageBuf> {
        let film = self
            .load_profile_with_overlay(&recipe.film_profile, overlay_dir)
            .with_context(|| format!("failed to load film profile '{}'", recipe.film_profile))?;

        // CRITICAL FIX: Positive (slide / reversal) films such as Fujifilm Provia 100F,
        // Velvia 100, Kodak Ektachrome 100, Kodachrome 64, and Tri-X Reversal 7266 are positive
        // transparencies. Printing them onto a negative paper like `kodak_portra_endura` inverts
        // all colors! Always route positive films through direct slide scanning unless the user
        // explicitly enables `force_print_positive` (cross-process experiment).
        let effective_scan_film = if film.is_positive() && !recipe.force_print_positive {
            true
        } else {
            recipe.scan_film
        };

        let print_name = if effective_scan_film {
            recipe.film_profile.clone()
        } else if let Some(ref p) = recipe.print_profile {
            p.clone()
        } else if let Some(ref target) = film.info.target_print {
            target.clone()
        } else if film.is_bw() {
            "kodak_2302".to_string()
        } else {
            "kodak_portra_endura".to_string()
        };

        let print = if effective_scan_film {
            film.clone()
        } else {
            self.load_profile_with_overlay(&print_name, overlay_dir)
                .with_context(|| format!("failed to load print profile '{print_name}'"))?
        };

        let mut params = recipe.runtime.clone();
        params.io.input_color_space = "ITU-R BT.2020".to_string();
        params.io.input_cctf_decoding = false;
        params.io.output_color_space = "ITU-R BT.2020".to_string();
        params.io.output_cctf_encoding = false;
        // Upstream cam16ucs output gamut compression only supports sRGB output;
        // explicitly disable it in wide-gamut BT.2020 interchange to avoid error spam.
        params.io.output_gamut_compress.algorithm = "off".to_string();
        params.io.scan_film = effective_scan_film;
        params.io.crop = false;
        params.io.upscale_factor = 1.0;
        params.settings.preview_mode = false;

        // Honor film format mm down to 8mm (4.8mm)
        params.camera.film_format_mm = params.camera.film_format_mm.clamp(4.0, 300.0);

        // Support updated spectral LUTs / neutral_filters from overlay when complete
        let effective_data_dir = overlay_dir
            .filter(|ov| ov.join("luts").is_dir() && ov.join("filters").is_dir())
            .unwrap_or(&self.data_dir);

        let color_sat = recipe.grain_style.color_saturation.clamp(0.0, 1.5);
        let run_once = |mut p: spektrafilm_core::params::RuntimeParams, mono_override: bool| -> ImageBuf {
            if mono_override {
                p.film_render.grain.monochrome = true;
            }
            let pipeline =
                Pipeline::new_with_spectral(film.clone(), print.clone(), p.clone(), effective_data_dir)
                    .unwrap_or_else(|e| {
                        tracing::warn!("falling back to non-spectral pipeline: {e}");
                        Pipeline::new(film.clone(), print.clone(), p.clone())
                    });
            // Note: Pipeline::new_with_spectral resets grain.monochrome = film.is_bw(),
            // so re-apply monochrome override on the constructed pipeline when requested!
            let mut pipeline = pipeline;
            if mono_override {
                pipeline.params.film_render.grain.monochrome = true;
            }
            pipeline.process(input_linear_rec2020.clone(), backend)
        };

        if !params.film_render.grain.active || film.is_bw() || (color_sat - 1.0).abs() < 0.01 {
            Ok(run_once(params, false))
        } else if color_sat <= 0.01 {
            Ok(run_once(params, true))
        } else {
            // Fast 1-pass high-frequency chroma grain attenuation:
            // Compare with a slight chroma-smoothed reference to dial color grain saturation
            // without running the whole spectral pipeline twice!
            let mut out = run_once(params, false);
            apply_grain_chroma_saturation(&mut out, color_sat);
            Ok(out)
        }
    }
}

/// Adjust high-frequency chroma micro-fluctuation (color grain) relative to luminance grain
/// while preserving macro image colors. `sat = 0.0` removes micro chroma grain, `1.0` is identity,
/// `>1.0` boosts dye-cloud color grain slightly.
fn apply_grain_chroma_saturation(img: &mut ImageBuf, sat: f32) {
    let w = img.width as usize;
    let h = img.height as usize;
    if w < 3 || h < 3 {
        return;
    }
    let smooth = gaussian::gaussian_blur(img, 1.4);
    let sat_f = sat as f64;
    img.data
        .par_chunks_exact_mut(3)
        .zip(smooth.data.par_chunks_exact(3))
        .for_each(|(px, sm)| {
            let dr = to_f64(px[0]) - to_f64(sm[0]);
            let dg = to_f64(px[1]) - to_f64(sm[1]);
            let db = to_f64(px[2]) - to_f64(sm[2]);
            let dl = 0.2627 * dr + 0.6780 * dg + 0.0593 * db;
            let nr = to_f64(sm[0]) + dl + (dr - dl) * sat_f;
            let ng = to_f64(sm[1]) + dl + (dg - dl) * sat_f;
            let nb = to_f64(sm[2]) + dl + (db - dl) * sat_f;
            px[0] = from_f64(nr.clamp(0.0, 2.0));
            px[1] = from_f64(ng.clamp(0.0, 2.0));
            px[2] = from_f64(nb.clamp(0.0, 2.0));
        });
}

pub fn guard_non_destructive(input: &Path, output: &Path, overwrite: bool) -> Result<()> {
    if !overwrite {
        if output.exists() {
            bail!(
                "refusing to overwrite existing output '{}' (pass overwrite=true to allow)",
                output.display()
            );
        }
        if let (Ok(cin), Ok(cout)) = (input.canonicalize(), output.canonicalize()) {
            if cin == cout {
                bail!("refusing to overwrite input image '{}'", input.display());
            }
        }
    }
    Ok(())
}

/// Optional optical micro-softening and smooth highlight headroom compression for sharp digital/AI images.
pub fn apply_preconditioning(img: &ImageBuf, pre: &PreConditioningParams) -> ImageBuf {
    let mut work = if pre.softening_sigma > 0.05 {
        gaussian::gaussian_blur(img, pre.softening_sigma)
    } else {
        img.clone()
    };

    let h = pre.highlight_headroom.clamp(0.0, 1.0) as f64;
    if h > 0.001 {
        let knee = 0.65;
        let strength = h * 1.5;
        work.data.par_iter_mut().for_each(|v| {
            let x = to_f64(*v).max(0.0);
            let out = if x > knee {
                let excess = x - knee;
                knee + excess / (1.0 + strength * excess)
            } else {
                x
            };
            *v = from_f64(out);
        });
    }
    work
}

/// Convert linear `ITU-R BT.2020` -> LUT encoded input space -> apply tetrahedral LUT -> decode output back to linear `ITU-R BT.2020`.
///
/// For `LutColorSpace::VLog` (Panasonic V-Log `.cube` / `.vlt`), LUTs are camera-log-to-display-RGB look transforms:
/// input is encoded via V-Gamut + V-Log OETF, and output is decoded from display sRGB/Rec.709 into linear Rec.2020.
/// Strength blending is always performed in linear `ITU-R BT.2020` so partial strengths work cleanly across log/display LUTs.
pub fn apply_lut_to_linear_rec2020(
    img: &ImageBuf,
    lut: &Lut3D,
    space: LutColorSpace,
    strength: f32,
) -> ImageBuf {
    let s = strength.clamp(0.0, 1.0) as f64;
    if s <= 0.0 {
        return img.clone();
    }

    let (xyz_to_in, in_enc_fn, out_to_xyz, out_dec_fn): (
        &[[f64; 3]; 3],
        fn(f64) -> f64,
        &[[f64; 3]; 3],
        fn(f64) -> f64,
    ) = match space {
        LutColorSpace::Srgb => (
            &XYZ_TO_SRGB_F64,
            srgb_encode_f64,
            &SRGB_TO_XYZ_F64,
            srgb_decode_f64,
        ),
        LutColorSpace::AdobeRgb => (
            &XYZ_TO_ADOBE_RGB_F64,
            adobe_rgb_encode,
            &ADOBE_RGB_TO_XYZ_F64,
            adobe_rgb_decode,
        ),
        LutColorSpace::VLog => (
            &XYZ_TO_VGAMUT_F64,
            vlog_encode,
            &SRGB_TO_XYZ_F64,
            srgb_decode_f64,
        ),
    };

    let mut out = img.clone();
    out.par_pixels_mut().for_each(|px| {
        let lin_2020 = [to_f64(px[0]), to_f64(px[1]), to_f64(px[2])];
        let lin_in = convert_rgb_linear(lin_2020, &REC2020_TO_XYZ_F64, xyz_to_in);
        let enc = [
            in_enc_fn(lin_in[0]) as f32,
            in_enc_fn(lin_in[1]) as f32,
            in_enc_fn(lin_in[2]) as f32,
        ];
        let mapped_enc = lut.sample_tetrahedral(enc);
        let mapped_lin_out = [
            out_dec_fn(mapped_enc[0] as f64),
            out_dec_fn(mapped_enc[1] as f64),
            out_dec_fn(mapped_enc[2] as f64),
        ];
        let mapped_2020 = convert_rgb_linear(mapped_lin_out, out_to_xyz, &XYZ_TO_REC2020_F64);
        for c in 0..3 {
            let blended = lin_2020[c] * (1.0 - s) + mapped_2020[c].max(0.0) * s;
            px[c] = from_f64(blended.max(0.0));
        }
    });
    out
}

/// Infer `ExportFormat` from an output file extension if recognized (keeps `Png16` when `.png` and fallback is `Png16`).
pub fn infer_export_format(path: &Path, fallback: crate::recipe::ExportFormat) -> crate::recipe::ExportFormat {
    use crate::recipe::ExportFormat;
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => ExportFormat::Jpeg,
        Some("png") => {
            if fallback == ExportFormat::Png16 {
                ExportFormat::Png16
            } else {
                ExportFormat::Png8
            }
        }
        Some("tif" | "tiff") => ExportFormat::Tiff16,
        _ => fallback,
    }
}

/// Bilinear downscale keeping aspect ratio so `max(w, h) <= max_dim`. Never upscales.
pub fn resize_max_dim(img: &ImageBuf, max_dim: u32) -> ImageBuf {
    let long = img.width.max(img.height);
    if long <= max_dim || max_dim == 0 {
        return img.clone();
    }
    let scale = max_dim as f64 / long as f64;
    let dst_w = ((img.width as f64 * scale).round() as u32).max(1);
    let dst_h = ((img.height as f64 * scale).round() as u32).max(1);

    let mut out = ImageBuf::new(dst_w, dst_h);
    let sx_ratio = img.width as f64 / dst_w as f64;
    let sy_ratio = img.height as f64 / dst_h as f64;
    let max_x = (img.width - 1) as f64;
    let max_y = (img.height - 1) as f64;

    out.par_rows_mut().enumerate().for_each(|(y, row)| {
        let sy = ((y as f64 + 0.5) * sy_ratio - 0.5).clamp(0.0, max_y);
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(img.height - 1);
        let fy = sy - y0 as f64;
        for x in 0..dst_w {
            let sx = ((x as f64 + 0.5) * sx_ratio - 0.5).clamp(0.0, max_x);
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(img.width - 1);
            let fx = sx - x0 as f64;

            let p00 = img.get(x0, y0);
            let p10 = img.get(x1, y0);
            let p01 = img.get(x0, y1);
            let p11 = img.get(x1, y1);
            for c in 0..3 {
                let top = to_f64(p00[c]) * (1.0 - fx) + to_f64(p10[c]) * fx;
                let bot = to_f64(p01[c]) * (1.0 - fx) + to_f64(p11[c]) * fx;
                row[(x as usize) * 3 + c] = from_f64(top * (1.0 - fy) + bot * fy);
            }
        }
    });
    out
}
