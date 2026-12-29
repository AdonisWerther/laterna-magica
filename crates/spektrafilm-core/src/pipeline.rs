/// 3-stage simulation pipeline: Filming → Printing → Scanning.
///
/// Full calibration chain:
///   1. Load spectra LUT → compute TC LUT for film sensitivity
///   2. Process virtual gray card through filming to get midgray spectral density
///   3. Compute print exposure normalization factor from midgray spectral density
///   4. Pass all calibration data to the pipeline stages
use std::path::Path;
use std::time::Instant;

use spektrafilm_gpu::ComputeBackend;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::spectral::TcLut;

/// Diagnostic helper: when env var `$var` is set, dump the image's f64
/// pixel data to that path as a raw little-endian f64 blob. Used to
/// bisect the Python ↔ Rust drift one stage at a time without
/// modifying call sites. Silent no-op when the env var is unset.
fn dump_if_env(var: &str, image: &ImageBuf) {
    let Ok(path) = std::env::var(var) else {
        return;
    };
    let bytes: Vec<u8> = image
        .data
        .iter()
        .flat_map(|&v| (v as f64).to_le_bytes())
        .collect();
    match std::fs::write(&path, &bytes) {
        Ok(()) => tracing::info!(
            path = %path,
            count = image.data.len(),
            "dumped f64 buffer for {}",
            var
        ),
        Err(e) => tracing::error!("dump {var} → {path}: {e}"),
    }
}

fn stage_timings_enabled() -> bool {
    std::env::var_os("SPEKTRAFILM_STAGE_TIMINGS").is_some()
}

fn print_stage_timing(enabled: bool, stage: &str, start: Instant) {
    if enabled {
        eprintln!("stage {stage}: {} ms", start.elapsed().as_millis());
    }
}

use crate::enlarger;
use crate::params::RuntimeParams;
use crate::profile::Profile;
use crate::spectral_service;
use crate::stages;

fn apply_film_specific_params(film: &Profile, params: &mut RuntimeParams) {
    if film.is_positive() {
        params.film_render.dir_couplers.gamma_samelayer_rgb = [0.12, 0.08, 0.06];
        params.film_render.dir_couplers.gamma_interlayer_r_to_gb = [0.12, 0.06];
        params.film_render.dir_couplers.gamma_interlayer_g_to_rb = [0.08, 0.06];
        params.film_render.dir_couplers.gamma_interlayer_b_to_rg = [0.06, 0.06];
    } else if film.is_negative() {
        params.film_render.dir_couplers.gamma_samelayer_rgb = [0.336, 0.319, 0.273];
        params.film_render.dir_couplers.gamma_interlayer_r_to_gb = [0.353, 0.302];
        params.film_render.dir_couplers.gamma_interlayer_g_to_rb = [0.154, 0.353];
        params.film_render.dir_couplers.gamma_interlayer_b_to_rg = [0.168, 0.226];
    }

    // Monochrome grain is derived from the film, never user-set — clear it
    // for colour so a stray params file can't correlate the colour channels'
    // noise.
    params.film_render.grain.monochrome = film.is_bw();
    if film.is_bw() {
        // Upstream n_channels==1 semantics (`match_channels` keeps channel 0
        // of every per-channel tuple; the DIR matrix is 1×1 self-inhibition
        // with no interlayer terms). Forcing the arrays to channel-0 keeps the
        // broadcast 3-channel engine numerically identical to the upstream
        // single-channel run.
        let dir = &mut params.film_render.dir_couplers;
        dir.gamma_samelayer_rgb = [dir.gamma_samelayer_rgb[0]; 3];
        dir.gamma_interlayer_r_to_gb = [0.0, 0.0];
        dir.gamma_interlayer_g_to_rb = [0.0, 0.0];
        dir.gamma_interlayer_b_to_rg = [0.0, 0.0];
        let g = &mut params.film_render.grain;
        g.agx_particle_scale = [g.agx_particle_scale[0]; 3];
        g.density_min = [g.density_min[0]; 3];
        g.uniformity = [g.uniformity[0]; 3];
        let h = &mut params.film_render.halation;
        h.halation_strength = [h.halation_strength[0]; 3];
        h.scatter_core_um = [h.scatter_core_um[0]; 3];
        h.scatter_tail_um = [h.scatter_tail_um[0]; 3];
        h.scatter_tail_weight = [h.scatter_tail_weight[0]; 3];
        h.halation_first_sigma_um = [h.halation_first_sigma_um[0]; 3];
    }
}

#[derive(Clone)]
pub struct Pipeline {
    pub film: Profile,
    pub print: Profile,
    pub params: RuntimeParams,
    tc_lut: Option<TcLut>,
    /// Mallett2019 reflectance-basis core matrix (linear-sRGB → raw), when that
    /// upsampler is selected instead of the hanatos2025 tc LUT. Mutually
    /// exclusive with `tc_lut`.
    mallett_core: Option<[[f64; 3]; 3]>,
    /// Illuminant used by the RGB→tc projection before TC LUT lookup.
    /// Most methods use the film reference illuminant; arctic2026alpha02
    /// recovers reflectance in D65 coordinates and relights separately.
    front_illuminant: String,
    /// Print exposure normalization factor (1/geomean of midgray raw through enlarger).
    print_exposure_factor: f64,
    /// Filtered enlarger illuminant for printing stage (f64 for Python parity).
    print_illuminant: Vec<f64>,
    /// Constant preflash raw 3-vector added to the print exposure before the
    /// inner log10. `[0; 3]` unless the enlarger preflash is active.
    preflash_raw: [f64; 3],
    /// Output gamut compressor (built once; identity unless oklch is enabled).
    output_gamut: crate::gamut_compression::OutputGamutCompress,
}

/// Pre-computed CPU tables and resolution-dependent parameters for the
/// GPU-resident film chain. Built once from a calibrated [`Pipeline`] for one
/// working resolution; per-frame calls only fold the exposure scale and apply
/// the grain seed/monochrome flag before calling the backend.
pub struct PreparedResidentChain {
    width: u32,
    height: u32,
    front: PreparedFront,
    auto_exposure: Option<AutoExposureMetering>,
    exposure_compensation_ev: f64,
    filming_exposure_correction: f64,
    film_log_exp: Vec<f64>,
    film_curves_norm: Vec<[f64; 3]>,
    film_gamma: f64,
    film_channel_density: Vec<[f64; 3]>,
    film_base_density: Vec<f64>,
    print_illuminant: Vec<f64>,
    print_sens: Vec<[f64; 3]>,
    print_norm_factor: f64,
    print_log_exp: Vec<f64>,
    print_density_curves: Vec<[f64; 3]>,
    print_gamma: f64,
    print_channel_density: Vec<[f64; 3]>,
    print_base_density: Vec<f64>,
    preflash: [f64; 3],
    viewing_illuminant: Vec<f64>,
    scan_norm: f64,
    scan_xyz_to_rgb: [[f64; 3]; 3],
    bw_xyz_remap: Option<(f64, f64)>,
    scan_film: bool,
    halation: Option<spektrafilm_gpu::HalationGpuParams>,
    dir: Option<PreparedDirCouplers>,
    grain: Option<spektrafilm_gpu::GrainGpuParams>,
    glare: Option<spektrafilm_gpu::GlareGpuParams>,
    gamut: Option<PreparedGamut>,
    unsharp: Option<spektrafilm_gpu::UnsharpGpuParams>,
    camera_lens_blur_px: Option<f32>,
    scanner_lens_blur_px: Option<f32>,
    highlight_boost: Option<spektrafilm_gpu::HighlightBoostGpuParams>,
    diffusion: Option<spektrafilm_gpu::DiffusionGpuPlan>,
    enlarger_diffusion: Option<spektrafilm_gpu::DiffusionGpuPlan>,
    print_exposure_scale: f64,
    output_cctf_encoding: bool,
}

enum PreparedFront {
    Hanatos2025 {
        tc_lut: TcLut,
        rgb_to_adapted_base: [[f64; 3]; 3],
    },
    Mallett2019 {
        matrix_base: [[f64; 3]; 3],
    },
}

struct AutoExposureMetering {
    rgb_to_xyz_f32: [[f32; 3]; 3],
    method: String,
}

struct PreparedDirCouplers {
    density_curves_0: Vec<[f64; 3]>,
    matrix_scaled: [[f32; 3]; 3],
    density_max: [f32; 3],
    is_positive: bool,
    diffusion_size_px: f32,
    diffusion_tail_px: f32,
    diffusion_tail_weight: f32,
    gamma_factor: f64,
}

struct PreparedGamut {
    mode: u32,
    knee: [f32; 3],
    lightness: Option<[f32; 3]>,
    l_white: f32,
    l_min: f32,
    l_max: f32,
    cmax: Vec<f64>,
    n_l: u32,
    n_h: u32,
}

impl PreparedResidentChain {
    /// Run the resident chain for one frame and return the raw backend output.
    /// `None` when the image dimensions do not match the prepared resolution or
    /// the backend does not implement the resident chain.
    pub fn render_raw(
        &self,
        image: &ImageBuf,
        backend: &dyn ComputeBackend,
        grain_seed: u32,
        grain_monochrome: bool,
    ) -> Option<ImageBuf> {
        if image.width != self.width || image.height != self.height {
            return None;
        }
        // Bake the exposure scale (auto-exposure × manual EV compensation)
        // into the front-pass matrix. Both upsamplers (hanatos and mallett)
        // are homogeneous in the input RGB, so scaling the matrix is
        // equivalent to scaling the input — saves a separate "scale" compute
        // pass at the head of the chain.
        let mut exposure_scale_f64 = 1.0f64;
        if let Some(ae) = self.auto_exposure.as_ref() {
            let ae_ev = stages::filming::measure_autoexposure_ev(
                image,
                &ae.rgb_to_xyz_f32,
                &ae.method,
            );
            exposure_scale_f64 *= 2.0f64.powf(ae_ev as f64);
        }
        if self.exposure_compensation_ev != 0.0 {
            exposure_scale_f64 *= 2.0f64.powf(self.exposure_compensation_ev);
        }
        // B&W/slide filming exposure correction is a linear scale on the raw
        // film exposure (CPU: `raw *= factor` before log10). Since both
        // upsamplers are homogeneous in the input RGB, folding it into the
        // exposure scale is equivalent. 1.0 (no-op) on every path except a
        // corrected slide scan.
        exposure_scale_f64 *= self.filming_exposure_correction;
        let fold_exposure = |m: &mut [[f64; 3]; 3]| {
            if (exposure_scale_f64 - 1.0).abs() > 1e-9 {
                for row in m.iter_mut() {
                    for v in row.iter_mut() {
                        *v *= exposure_scale_f64;
                    }
                }
            }
        };
        let front = match &self.front {
            PreparedFront::Hanatos2025 {
                tc_lut,
                rgb_to_adapted_base,
            } => {
                let mut m = *rgb_to_adapted_base;
                fold_exposure(&mut m);
                spektrafilm_gpu::FrontPass::Hanatos2025 {
                    tc_lut,
                    rgb_to_adapted_xyz: m,
                }
            }
            PreparedFront::Mallett2019 { matrix_base } => {
                let mut m = *matrix_base;
                fold_exposure(&mut m);
                spektrafilm_gpu::FrontPass::Mallett2019 { matrix: m }
            }
        };
        let dir_couplers = self
            .dir
            .as_ref()
            .map(|d| spektrafilm_gpu::DirCouplersGpuParams {
                couplers_matrix_scaled: d.matrix_scaled,
                density_max: d.density_max,
                is_positive: d.is_positive,
                diffusion_size_px: d.diffusion_size_px,
                diffusion_tail_px: d.diffusion_tail_px,
                diffusion_tail_weight: d.diffusion_tail_weight,
                density_curves_0: &d.density_curves_0,
                log_exposure: &self.film_log_exp,
                gamma_factor: d.gamma_factor,
            });
        let grain = self.grain.map(|mut g| {
            g.base_seed = grain_seed;
            g.monochrome = grain_monochrome;
            g
        });
        let gamut_params = self.gamut.as_ref().map(|g| spektrafilm_gpu::GamutGpuParams {
            mode: g.mode,
            knee: g.knee,
            lightness: g.lightness,
            l_white: g.l_white,
            l_min: g.l_min,
            l_max: g.l_max,
            cmax: &g.cmax,
            n_l: g.n_l,
            n_h: g.n_h,
        });
        let params = spektrafilm_gpu::FilmChainParams {
            image,
            front,
            film_log_exposure: &self.film_log_exp,
            film_density_curves_normalized: &self.film_curves_norm,
            film_gamma: self.film_gamma,
            film_channel_density: &self.film_channel_density,
            film_base_density: &self.film_base_density,
            print_illuminant: &self.print_illuminant,
            print_sensitivity: &self.print_sens,
            print_normalization_factor: self.print_norm_factor,
            print_log_exposure: &self.print_log_exp,
            print_density_curves: &self.print_density_curves,
            print_gamma: self.print_gamma,
            print_channel_density: &self.print_channel_density,
            print_base_density: &self.print_base_density,
            preflash: self.preflash,
            viewing_illuminant: &self.viewing_illuminant,
            scan_normalization: self.scan_norm,
            scan_xyz_to_rgb: &self.scan_xyz_to_rgb,
            bw_xyz_remap: self.bw_xyz_remap,
            scan_film: self.scan_film,
            halation: self.halation,
            dir_couplers,
            grain,
            glare: self.glare,
            gamut: gamut_params,
            unsharp: self.unsharp,
            camera_lens_blur_px: self.camera_lens_blur_px,
            scanner_lens_blur_px: self.scanner_lens_blur_px,
            highlight_boost: self.highlight_boost,
            diffusion: self.diffusion.clone(),
            enlarger_diffusion: self.enlarger_diffusion.clone(),
            print_exposure_scale: self.print_exposure_scale,
            output_cctf_encoding: self.output_cctf_encoding,
        };
        backend.try_run_film_chain(&params)
    }

    /// Match [`Pipeline::process_resident_borrowed`]: apply the final post-scan
    /// encoding only when the backend does not already do it in the chain.
    pub fn render_resident_borrowed(
        &self,
        image: &ImageBuf,
        backend: &dyn ComputeBackend,
        grain_seed: u32,
        grain_monochrome: bool,
    ) -> Option<ImageBuf> {
        let out = self.render_raw(image, backend, grain_seed, grain_monochrome)?;
        if backend.resident_chain_applies_post_scan() {
            Some(out)
        } else {
            Some(apply_post_scan_encoding(out, self.output_cctf_encoding))
        }
    }
}

impl Pipeline {
    /// Accessor for the pre-computed TC LUT (used by parity tests).
    pub fn tc_lut(&self) -> Option<&TcLut> {
        self.tc_lut.as_ref()
    }
    /// Accessor for the print exposure factor (parity tests).
    pub fn print_exposure_factor(&self) -> f64 {
        self.print_exposure_factor
    }
    /// Accessor for the filtered print illuminant (parity tests).
    pub fn print_illuminant_slice(&self) -> &[f64] {
        &self.print_illuminant
    }
    /// Accessor for the constant preflash raw vector (parity tests / debug).
    pub fn preflash_raw(&self) -> [f64; 3] {
        self.preflash_raw
    }

    /// Return a copy of this calibrated pipeline with updated runtime params.
    /// Callers must only use this when the calibration-affecting inputs match
    /// the pipeline that was originally built.
    pub fn with_params(mut self, params: RuntimeParams) -> Self {
        let mut params = params;
        apply_film_specific_params(&self.film, &mut params);
        self.output_gamut = crate::gamut_compression::OutputGamutCompress::build(
            &params.io.output_gamut_compress,
            &params.io.output_color_space,
        );
        self.params = params;
        self
    }
}

impl Pipeline {
    /// Create pipeline without spectral LUT (simplified path).
    pub fn new(film: Profile, print: Profile, params: RuntimeParams) -> Self {
        // B&W profiles must be resolved on every construction path —
        // an unresolved family would read development-time columns as
        // R/G/B channels.
        let film = crate::profile::resolve_for_render(film, params.film_render.development_time);
        let print = crate::profile::resolve_for_render(print, params.print_render.development_time);
        let print_illuminant = enlarger::enlarger_filtered_illuminant_f64(
            &params.enlarger.illuminant,
            params.enlarger.c_filter_neutral as f64,
            (params.enlarger.m_filter_neutral + params.enlarger.m_filter_shift) as f64,
            (params.enlarger.y_filter_neutral + params.enlarger.y_filter_shift) as f64,
        );
        let output_gamut = crate::gamut_compression::OutputGamutCompress::build(
            &params.io.output_gamut_compress,
            &params.io.output_color_space,
        );
        let front_illuminant = film.info.reference_illuminant.clone();
        Self {
            film,
            print,
            params,
            tc_lut: None,
            mallett_core: None,
            front_illuminant,
            print_exposure_factor: 1.0,
            print_illuminant,
            preflash_raw: [0.0; 3],
            output_gamut,
        }
    }

    /// Create pipeline with full Hanatos2025 spectral upsampling and calibration.
    pub fn new_with_spectral(
        film: Profile,
        print: Profile,
        mut params: RuntimeParams,
        data_dir: &Path,
    ) -> Result<Self, String> {
        // B&W profiles: collapse the development-time family to the selected
        // time and broadcast the single channel onto the 3-channel engine
        // layout. Must happen before anything reads the profile data.
        let film = crate::profile::resolve_for_render(film, params.film_render.development_time);
        let print = crate::profile::resolve_for_render(print, params.print_render.development_time);

        // Python parity: mirror `_apply_film_specifics` in
        // `spektrafilm/runtime/params_builder.py`. Python applies these
        // overrides inside `digest_params()` before the pipeline runs,
        // so a fresh `RuntimeParams::default()` does NOT match what
        // Python uses. The DIR-coupler gammas in particular differ
        // between positive and negative films.
        apply_film_specific_params(&film, &mut params);

        // Python parity: look up per-(print, illuminant, film) neutral filter values from
        // the JSON database — matches `apply_database_neutral_print_filters`. Defaults to
        // params.enlarger.{c,m,y}_filter_neutral when the combo isn't in the database.
        // Keep the f64 lookup values around (params is f32) — narrowing to
        // f32 here costs ~4e-8 precision through the `10^(-cc/100)` step.
        let mut neutral_cmy_f64: Option<[f64; 3]> = None;
        if params.settings.neutral_print_filters_from_database {
            let db = crate::neutral_filters::NeutralFilters::load(data_dir);
            let print_stock = print.info.stock.as_deref().unwrap_or("");
            let film_stock = film.info.stock.as_deref().unwrap_or("");
            if let Some([c, m, y]) = db.lookup(print_stock, &params.enlarger.illuminant, film_stock)
            {
                params.enlarger.c_filter_neutral = c as f32;
                params.enlarger.m_filter_neutral = m as f32;
                params.enlarger.y_filter_neutral = y as f32;
                neutral_cmy_f64 = Some([c, m, y]);
            }
        }
        let cmy_f64 = neutral_cmy_f64.unwrap_or([
            params.enlarger.c_filter_neutral as f64,
            params.enlarger.m_filter_neutral as f64,
            params.enlarger.y_filter_neutral as f64,
        ]);
        let (c_neutral_f64, m_neutral_f64, y_neutral_f64) = (cmy_f64[0], cmy_f64[1], cmy_f64[2]);

        // Film sensitivity: Python `sensitivity = np.nan_to_num(10 ** log_sensitivity)` — f64.
        let log_sens = film.log_sensitivity_f64();
        let sensitivity: Vec<[f64; 3]> = log_sens
            .iter()
            .map(|row| {
                let mut out = [0.0f64; 3];
                for c in 0..3 {
                    let v = 10.0f64.powf(row[c]);
                    out[c] = if v.is_nan() { 0.0 } else { v };
                }
                out
            })
            .collect();

        let ref_illuminant = crate::illuminants::select_illuminant_f32(&film.info.reference_illuminant, false);
        let ref_illuminant_f64 = crate::illuminants::select_illuminant_f64(&film.info.reference_illuminant, false);
        let mut front_illuminant = film.info.reference_illuminant.clone();

        // RGB → film raw upsampler. Default `hanatos2025` builds the spectral tc
        // LUT; `mallett2019` builds a 3×3 reflectance-basis matrix instead (no
        // LUT). Dispatch mirrors Python `_rgb_to_film_raw`.
        let (tc_lut, mallett_core): (Option<TcLut>, Option<[[f64; 3]; 3]>) =
            match params.settings.rgb_to_raw_method.as_str() {
                "hanatos2025" => {
                    let spectra_lut = spectral_service::load_spectra_lut(data_dir)?;
                    let window_params: Vec<f64> =
                        film.data.hanatos2025_adaptation_window_params.clone();
                    let tc_lut = if params.settings.apply_hanatos2025_adaptation_window
                        && window_params.len() >= 4
                    {
                        spectral_service::compute_tc_lut_with_window(
                            &spectra_lut,
                            &sensitivity,
                            &window_params,
                            &ref_illuminant_f64,
                        )
                    } else {
                        spectral_service::compute_tc_lut(&spectra_lut, &sensitivity)
                    };

                    // Bake input gamut compression into the LUT at build time, around
                    // the film reference illuminant (the runtime's achromatic axis).
                    // The per-pixel path then stays compression-agnostic.
                    let input_gamut = crate::input_gamut::InputGamutCompress::build(
                        &params.io.input_gamut_compress.algorithm,
                        params.io.input_gamut_compress.knee,
                    )?;
                    let tc_lut = if input_gamut.is_active() {
                        let (rx, ry) = spektrafilm_math::spectral::illuminant_to_xy(&ref_illuminant);
                        input_gamut.remap(&tc_lut, [rx, ry])
                    } else {
                        tc_lut
                    };
                    (Some(tc_lut), None)
                }
                "arctic2026alpha02" => {
                    front_illuminant = "D65".into();
                    let reflectance_lut = spectral_service::load_arctic2026alpha02_lut(data_dir)?;
                    let tc_lut = spectral_service::compute_reflectance_tc_lut(
                        &reflectance_lut,
                        &sensitivity,
                        &ref_illuminant_f64,
                    );
                    let input_gamut = crate::input_gamut::InputGamutCompress::build(
                        &params.io.input_gamut_compress.algorithm,
                        params.io.input_gamut_compress.knee,
                    )?;
                    let tc_lut = if input_gamut.is_active() {
                        let front_illu = crate::illuminants::select_illuminant_f32(&front_illuminant, false);
                        let (rx, ry) = spektrafilm_math::spectral::illuminant_to_xy(&front_illu);
                        input_gamut.remap(&tc_lut, [rx, ry])
                    } else {
                        tc_lut
                    };
                    (Some(tc_lut), None)
                }
                "mallett2019" => (
                    None,
                    Some(crate::mallett::compute_core_matrix(
                        &sensitivity,
                        &ref_illuminant_f64,
                    )),
                ),
                other => {
                    return Err(format!("unsupported rgb_to_raw_method: {other:?}"));
                }
            };

        // Python parity: sensitivities are pre-balanced in the profile so midgray ≈ 1.0.
        // The TC LUT is used unnormalized — Python's `rgb_to_raw_hanatos2025` does NOT scale it.
        // See `spektrafilm/utils/spectral_upsampling.py:rgb_to_raw_hanatos2025` (comment line 373).

        // Compute enlarger illuminant with dichroic filters — f64 for Python parity.
        // c/m/y come from the f64 lookup, shift values are f32 in params.
        let print_illuminant = enlarger::enlarger_filtered_illuminant_f64(
            &params.enlarger.illuminant,
            c_neutral_f64,
            m_neutral_f64 + params.enlarger.m_filter_shift as f64,
            y_neutral_f64 + params.enlarger.y_filter_shift as f64,
        );

        // Midgray sensor raw for the print-exposure normalization — always in
        // sRGB (Python `_rgb_to_film_raw` default), through whichever upsampler
        // is active. `scale` folds the EV compensation for the `_comp` branch.
        let midgray_raw = |scale: f64| -> [f64; 3] {
            if let Some(lut) = &tc_lut {
                let front_illu = crate::illuminants::select_illuminant_f32(&front_illuminant, false);
                enlarger::midgray_raw_hanatos(
                    lut,
                    &front_illu,
                    params.settings.use_cat16,
                    scale,
                )
            } else {
                let core = mallett_core
                    .as_ref()
                    .expect("one upsampler is always built");
                let m = crate::mallett::film_matrix(core, "sRGB");
                let g = 0.184 * scale;
                crate::mallett::apply(&m, [g, g, g])
            }
        };

        // Compute midgray spectral density (gray card through full filming path)
        let density_spectral_midgray =
            enlarger::midgray_density_spectral_from_raw(midgray_raw(1.0), &film, &params);

        // Print sensitivity: Python `sensitivity = np.nan_to_num(10 ** log_sensitivity)` — f64 with NaN→0.
        let print_log_sens = print.log_sensitivity_f64();
        let print_sensitivity: Vec<[f64; 3]> = print_log_sens
            .iter()
            .map(|row| {
                let mut out = [0.0f64; 3];
                for c in 0..3 {
                    let v = 10.0f64.powf(row[c]);
                    out[c] = if v.is_nan() { 0.0 } else { v };
                }
                out
            })
            .collect();

        // Constant enlarger preflash exposure (Python `_compute_raw_preflash`):
        // film base density lit by the preflash-filtered illuminant, integrated
        // against the print sensitivity. Off (→ [0; 3]) unless preflash_exposure > 0.
        let preflash_raw = enlarger::compute_preflash_raw(
            &params.enlarger,
            c_neutral_f64,
            m_neutral_f64,
            y_neutral_f64,
            &film.data.base_density,
            &print_sensitivity,
        );

        // Print exposure normalization — mirror Python's
        // `_compute_exposure_factor_midgray` in
        // `spektrafilm/runtime/stages/printing.py`. There are two
        // candidate factors:
        //   * `factor_midgray`     = 1 / geomean(raw_midgray)
        //   * `factor_midgray_comp`= 1 / geomean(raw_midgray_with_neg_EV)
        // and four flag combinations of
        // `enlarger.normalize_print_exposure` × `enlarger.print_exposure_compensation`.
        //
        // With both flags ON (defaults) and no EV compensation,
        // Python returns `factor_midgray_comp == 1.0`. Rust used to
        // unconditionally apply `factor_midgray` here, which biased
        // the print exposure by ~3% on every render and was the root
        // cause of the residual Python-parity drift in the print stage.
        let factor_midgray = enlarger::compute_exposure_factor(
            &density_spectral_midgray,
            &print_illuminant,
            &print_sensitivity,
        );
        // Python builds `density_spectral_midgray_comp` whenever
        // `print_exposure_compensation` is on — even when EV == 0, in
        // which case `rgb_midgray_comp = rgb_midgray * 2^0` and so
        // `factor_midgray_comp == factor_midgray`. We have to mirror
        // that (NOT short-circuit to 1.0) because the
        // `factor_midgray_comp` branch is what gets returned by default.
        let factor_midgray_comp = if !params.enlarger.print_exposure_compensation {
            1.0
        } else if params.camera.exposure_compensation_ev == 0.0 {
            factor_midgray
        } else {
            // Python: `rgb_midgray_comp = rgb_midgray * 2 ** exposure_compensation_ev`.
            let scale = 2.0f64.powf(params.camera.exposure_compensation_ev as f64);
            let density_spectral_midgray_comp =
                enlarger::midgray_density_spectral_from_raw(midgray_raw(scale), &film, &params);
            enlarger::compute_exposure_factor(
                &density_spectral_midgray_comp,
                &print_illuminant,
                &print_sensitivity,
            )
        };
        let print_exposure_factor = match (
            params.enlarger.normalize_print_exposure,
            params.enlarger.print_exposure_compensation,
        ) {
            (true, true) => factor_midgray_comp,
            (true, false) => factor_midgray,
            (false, true) => factor_midgray_comp / factor_midgray,
            (false, false) => 1.0,
        };

        tracing::info!(
            method = params.settings.rgb_to_raw_method,
            lut_size = tc_lut.as_ref().map_or(0, |l| l.size),
            film = film.info.stock.as_deref().unwrap_or("unknown"),
            print_exposure_factor = print_exposure_factor,
            "pipeline calibrated"
        );

        let output_gamut = crate::gamut_compression::OutputGamutCompress::build(
            &params.io.output_gamut_compress,
            &params.io.output_color_space,
        );
        Ok(Self {
            film,
            print,
            params,
            tc_lut,
            mallett_core,
            front_illuminant,
            print_exposure_factor,
            print_illuminant,
            preflash_raw,
            output_gamut,
        })
    }

    pub fn process(&self, image: ImageBuf, backend: &dyn ComputeBackend) -> ImageBuf {
        let stage_timings = stage_timings_enabled();
        // Working-resolution rescale (io.upscale_factor) — mirrors Python's
        // ResizingService.crop_and_rescale. Done first so the whole pipeline
        // (and the diffusion-filter kernel size, which scales with the image)
        // runs at the chosen resolution. pixel_size_um is derived per-stage
        // from the image dims, so it follows automatically.
        let t = Instant::now();
        let image = self.rescale_working(image);
        print_stage_timing(stage_timings, "rescale", t);
        tracing::info!(backend = backend.name(), "pipeline: start");

        // Scanner B&W/slide exposure correction (no-op unless scanner
        // white/black correction is on for a slide or print scan). Computed
        // up front so both the GPU-resident and per-stage paths share it.
        let t = Instant::now();
        let color_ref = crate::color_reference::ColorReference::compute(
            &self.film,
            &self.print,
            &self.params,
            &self.print_illuminant,
            self.print_exposure_factor,
        );
        print_stage_timing(stage_timings, "color_reference", t);

        // GPU fast path: dispatch the whole filming→printing→scanning chain
        // (or filming→scanning when scan_film) as a single GPU command
        // buffer — one upload + one readback total. CUDA and WGSL run the
        // extended resident chain, including camera/scanner lens blur,
        // highlight boost, and enlarger diffusion. Backends that do not
        // implement the resident chain return `None` and fall through.
        if (self.tc_lut.is_some() || self.mallett_core.is_some())
            && !self.params.io.scan_negative_invert
        {
            if let Some(out) = self.try_gpu_resident(&image, backend, &color_ref) {
                tracing::info!("pipeline: gpu-resident fast path complete");
                if backend.resident_chain_applies_post_scan() {
                    return out;
                }
                return self.apply_post_scan(out);
            }
        }

        let t = Instant::now();
        let front_illu = crate::illuminants::select_illuminant_f32(&self.front_illuminant, false);
        let log_raw = stages::filming::expose(
            &image,
            &self.film,
            &self.params,
            backend,
            self.tc_lut.as_ref(),
            self.mallett_core.as_ref(),
            &front_illu,
            color_ref.filming_exposure_correction,
        );
        print_stage_timing(stage_timings, "filming_expose", t);
        dump_if_env("SPEKTRAFILM_DUMP_FILM_LOG_RAW", &log_raw);
        let t = Instant::now();
        let filmed = stages::filming::develop(&log_raw, &self.film, &self.params, backend);
        print_stage_timing(stage_timings, "filming_develop", t);
        tracing::info!("pipeline: filming complete");
        dump_if_env("SPEKTRAFILM_DUMP_FILM_DENSITY", &filmed);

        if self.params.io.scan_film {
            let t = Instant::now();
            let result = if self.params.io.scan_negative_invert {
                let (inverted, scan_profile) =
                    stages::scanning::invert_negative_density_for_scan(&filmed, &self.film);
                stages::scanning::process(
                    &inverted,
                    &scan_profile,
                    &self.params,
                    backend,
                    &color_ref,
                    &self.output_gamut,
                )
            } else {
                stages::scanning::process(
                    &filmed,
                    &self.film,
                    &self.params,
                    backend,
                    &color_ref,
                    &self.output_gamut,
                )
            };
            print_stage_timing(stage_timings, "scanning", t);
            tracing::info!("pipeline: scanning complete (film scan)");
            result
        } else {
            let t = Instant::now();
            let printed = stages::printing::process_with_calibration(
                &filmed,
                &self.film,
                &self.print,
                &self.params,
                backend,
                &self.print_illuminant,
                self.print_exposure_factor,
                self.preflash_raw,
                color_ref.printing_exposure_correction,
            );
            print_stage_timing(stage_timings, "printing", t);
            tracing::info!("pipeline: printing complete");
            dump_if_env("SPEKTRAFILM_DUMP_PRINT_DENSITY", &printed);
            let t = Instant::now();
            let result = stages::scanning::process(
                &printed,
                &self.print,
                &self.params,
                backend,
                &color_ref,
                &self.output_gamut,
            );
            print_stage_timing(stage_timings, "scanning", t);
            tracing::info!("pipeline: scanning complete");
            result
        }
    }

    /// Run only the filming stage (expose + develop) and return developed CMY emulsion density.
    /// Used by Beer-Lambert negative sandwiching and darkroom split-printing double exposures.
    pub fn film_to_density(&self, image: &ImageBuf, backend: &dyn ComputeBackend) -> ImageBuf {
        let color_ref = crate::color_reference::ColorReference::compute(
            &self.film,
            &self.print,
            &self.params,
            &self.print_illuminant,
            self.print_exposure_factor,
        );
        let front_illu = crate::illuminants::select_illuminant_f32(&self.front_illuminant, false);
        let log_raw = stages::filming::expose(
            image,
            &self.film,
            &self.params,
            backend,
            self.tc_lut.as_ref(),
            self.mallett_core.as_ref(),
            &front_illu,
            color_ref.filming_exposure_correction,
        );
        stages::filming::develop(&log_raw, &self.film, &self.params, backend)
    }

    /// Print and scan an arbitrary (possibly Beer-Lambert stacked) CMY film density buffer.
    /// `extra_base_layers` applies wavelength-accurate `10^(-extra_base_layers * base_density[wl])`
    /// attenuation to the enlarger illuminant (e.g. `0.5..1.0` when two negatives are sandwiched).
    /// `enlarger_ev_comp` scales enlarger exposure by `2^enlarger_ev_comp` (in stops).
    pub fn print_and_scan_from_density(
        &self,
        density_cmy: &ImageBuf,
        extra_base_layers: f64,
        enlarger_ev_comp: f64,
        backend: &dyn ComputeBackend,
    ) -> ImageBuf {
        let color_ref = crate::color_reference::ColorReference::compute(
            &self.film,
            &self.print,
            &self.params,
            &self.print_illuminant,
            self.print_exposure_factor,
        );
        if self.params.io.scan_film {
            return stages::scanning::process(
                density_cmy,
                &self.film,
                &self.params,
                backend,
                &color_ref,
                &self.output_gamut,
            );
        }
        let extra = if extra_base_layers.is_finite() {
            extra_base_layers.max(0.0)
        } else {
            0.0
        };
        let ev_comp = if enlarger_ev_comp.is_finite() {
            enlarger_ev_comp
        } else {
            0.0
        };
        let base_density = &self.film.data.base_density;
        let effective_illuminant: Vec<f64> = if extra > 1e-6 && !base_density.is_empty() {
            self.print_illuminant
                .iter()
                .enumerate()
                .map(|(wl, &ill)| {
                    let bd = base_density.get(wl).copied().unwrap_or(0.0);
                    // Guard out-of-datasheet NaN wavelengths so GPU spectral sums never poison to NaN!
                    if bd.is_finite() && ill.is_finite() {
                        ill * 10.0_f64.powf(-extra * bd)
                    } else {
                        0.0
                    }
                })
                .collect()
        } else {
            self.print_illuminant
                .iter()
                .map(|&ill| if ill.is_finite() { ill } else { 0.0 })
                .collect()
        };
        let exposure_factor = self.print_exposure_factor * 2.0_f64.powf(ev_comp);
        let bounds =
            stages::printing::enlarger_lut_bounds_for_image(density_cmy, &self.film, &self.params);
        let log_raw_print = stages::printing::expose_calibrated_with_bounds(
            density_cmy,
            &self.film,
            &self.print,
            &self.params,
            backend,
            &effective_illuminant,
            exposure_factor,
            self.preflash_raw,
            color_ref.printing_exposure_correction,
            Some(bounds),
        );
        let printed = stages::printing::develop(&log_raw_print, &self.print, &self.params, backend);
        stages::scanning::process(
            &printed,
            &self.print,
            &self.params,
            backend,
            &color_ref,
            &self.output_gamut,
        )
    }

    /// Expose a developed film negative onto paper and return linear paper irradiance (`10^log_raw_print`).
    /// Used by darkroom split-printing double exposures where two enlarger exposures accumulate linearly
    /// before the photographic paper's H&D curve.
    pub fn expose_paper_linear_raw(
        &self,
        density_cmy: &ImageBuf,
        backend: &dyn ComputeBackend,
    ) -> ImageBuf {
        use rayon::prelude::*;
        use spektrafilm_math::precision::from_f64;

        let color_ref = crate::color_reference::ColorReference::compute(
            &self.film,
            &self.print,
            &self.params,
            &self.print_illuminant,
            self.print_exposure_factor,
        );
        let mut log_raw = stages::printing::expose_calibrated(
            density_cmy,
            &self.film,
            &self.print,
            &self.params,
            backend,
            &self.print_illuminant,
            self.print_exposure_factor,
            self.preflash_raw,
            color_ref.printing_exposure_correction,
        );
        log_raw.data.par_iter_mut().for_each(|v| {
            let x = (*v as f64).clamp(-10.0, 10.0);
            *v = from_f64(10.0_f64.powf(x).max(0.0));
        });
        log_raw
    }

    /// Develop a combined linear paper irradiance buffer through the paper H&D curve and scan.
    pub fn develop_paper_and_scan(
        &self,
        linear_paper_raw: &ImageBuf,
        backend: &dyn ComputeBackend,
    ) -> ImageBuf {
        use rayon::prelude::*;
        use spektrafilm_math::precision::from_f64;

        let color_ref = crate::color_reference::ColorReference::compute(
            &self.film,
            &self.print,
            &self.params,
            &self.print_illuminant,
            self.print_exposure_factor,
        );
        let mut log_raw = linear_paper_raw.clone();
        log_raw.data.par_iter_mut().for_each(|v| {
            let x = *v as f64;
            let clean = if x.is_finite() { x.max(0.0) } else { 0.0 };
            *v = from_f64((clean + 1e-10).log10());
        });
        let printed = stages::printing::develop(&log_raw, &self.print, &self.params, backend);
        stages::scanning::process(
            &printed,
            &self.print,
            &self.params,
            backend,
            &color_ref,
            &self.output_gamut,
        )
    }

    /// Run only the GPU-resident path from a borrowed image. This is used by
    /// the live GUI when it has already decided the working resolution, so a
    /// full-resolution preview does not need to deep-clone the loaded image
    /// just to satisfy `process(ImageBuf)`.
    pub fn process_resident_borrowed(
        &self,
        image: &ImageBuf,
        backend: &dyn ComputeBackend,
    ) -> Option<ImageBuf> {
        if self.params.io.scan_negative_invert {
            return None;
        }
        if self.tc_lut.is_none() && self.mallett_core.is_none() {
            return None;
        }
        tracing::info!(backend = backend.name(), "pipeline: borrowed resident start");
        let chain = self.prepare_resident_chain(image.width, image.height)?;
        chain.render_resident_borrowed(
            image,
            backend,
            self.params.film_render.grain.seed,
            self.params.film_render.grain.monochrome,
        )
    }

    /// Resize the working image by `io.upscale_factor` (bicubic), mirroring
    /// Python's `ResizingService.crop_and_rescale`. No-op at factor 1.0.
    /// Lets callers trade resolution for speed (the whole pipeline, and the
    /// diffusion-filter kernel, scale with the image).
    fn rescale_working(&self, image: ImageBuf) -> ImageBuf {
        use spektrafilm_math::precision::{Scalar, from_f32, to_f32};
        let uf = self.params.io.upscale_factor;
        if uf <= 0.0 || (uf - 1.0).abs() < 1e-6 {
            return image;
        }
        let new_w = (((image.width as f32) * uf).round() as u32).max(1);
        let new_h = (((image.height as f32) * uf).round() as u32).max(1);
        if new_w == image.width && new_h == image.height {
            return image;
        }
        let f32buf: Vec<f32> = image.data.iter().map(|&v| to_f32(v)).collect();
        let src =
            image::ImageBuffer::<image::Rgb<f32>, _>::from_raw(image.width, image.height, f32buf)
                .expect("ImageBuf dims match its data length");
        let dst =
            image::imageops::resize(&src, new_w, new_h, image::imageops::FilterType::CatmullRom);
        let data: Vec<Scalar> = dst.into_raw().into_iter().map(from_f32).collect();
        tracing::info!(
            from = format!("{}x{}", image.width, image.height),
            to = format!("{new_w}x{new_h}"),
            "pipeline: rescaled working image"
        );
        ImageBuf::from_data(new_w, new_h, data)
    }

    /// Build the pre-computed CPU inputs for the GPU-resident film chain at
    /// `width × height`. Callers can reuse the returned value across frames as
    /// long as the pipeline parameters, resolution and backend output mode stay
    /// the same; grain seed/monochrome and auto-exposure metering are applied
    /// per frame by [`PreparedResidentChain::render_raw`].
    pub fn prepare_resident_chain(
        &self,
        width: u32,
        height: u32,
    ) -> Option<PreparedResidentChain> {
        if self.params.io.scan_negative_invert {
            return None;
        }
        if self.tc_lut.is_none() && self.mallett_core.is_none() {
            return None;
        }
        let color_ref = crate::color_reference::ColorReference::compute(
            &self.film,
            &self.print,
            &self.params,
            &self.print_illuminant,
            self.print_exposure_factor,
        );
        self.prepare_resident_chain_with_color_ref(width, height, &color_ref)
    }

    /// Try the GPU-resident fast path. Builds all the per-stage data and
    /// hands it to the backend's `try_run_film_chain`. The output is linear RGB
    /// (clipped to [0,1]) — sRGB encoding is applied by `apply_post_scan`.
    fn try_gpu_resident(
        &self,
        image: &ImageBuf,
        backend: &dyn ComputeBackend,
        color_ref: &crate::color_reference::ColorReference,
    ) -> Option<ImageBuf> {
        let chain = self.prepare_resident_chain_with_color_ref(
            image.width,
            image.height,
            color_ref,
        )?;
        chain.render_raw(
            image,
            backend,
            self.params.film_render.grain.seed,
            self.params.film_render.grain.monochrome,
        )
    }

    fn prepare_resident_chain_with_color_ref(
        &self,
        width: u32,
        height: u32,
        color_ref: &crate::color_reference::ColorReference,
    ) -> Option<PreparedResidentChain> {
        // Auto-exposure metering depends on the per-frame image content, so
        // its static inputs are cached here and the measurement itself runs
        // in `PreparedResidentChain::render_raw`.
        let auto_exposure = if self.params.camera.auto_exposure {
            let rgb_to_xyz_f32 =
                stages::filming::input_colorspace_to_xyz(&self.params.io.input_color_space);
            Some(AutoExposureMetering {
                rgb_to_xyz_f32,
                method: self.params.camera.auto_exposure_method.clone(),
            })
        } else {
            None
        };
        // Front pass: hanatos TC LUT lookup, or the mallett 3×3 matmul
        // (`core · M_cs`, same fold as the CPU `expose` dispatch).
        let front = if let Some(tc_lut) = self.tc_lut.as_ref() {
            let ref_illuminant = crate::illuminants::select_illuminant_f32(&self.front_illuminant, false);
            let rgb_to_adapted = spektrafilm_math::spectral::build_rgb_to_adapted_xyz(
                &self.params.io.input_color_space,
                &ref_illuminant,
                self.params.settings.use_cat16,
            );
            PreparedFront::Hanatos2025 {
                tc_lut: tc_lut.clone(),
                rgb_to_adapted_base: rgb_to_adapted,
            }
        } else {
            let core = self.mallett_core.as_ref()?;
            let matrix = crate::mallett::film_matrix(core, &self.params.io.input_color_space);
            PreparedFront::Mallett2019 {
                matrix_base: matrix,
            }
        };

        // Film density curves: normalized (filming.develop subtracts nanmin).
        let film_log_exp = self.film.log_exposure_f64();
        let film_curves = self.film.density_curves_f64();
        let film_curves_norm =
            spektrafilm_model::density_curves::normalize_density_curves_f64(&film_curves);
        let film_channel_density: Vec<[f64; 3]> = self
            .film
            .data
            .channel_density
            .iter()
            .map(|r| {
                [
                    r.first().copied().unwrap_or(0.0),
                    r.get(1).copied().unwrap_or(0.0),
                    r.get(2).copied().unwrap_or(0.0),
                ]
            })
            .collect();
        let film_base_density = self.film.data.base_density.clone();

        // Print sensitivity (10**log_sensitivity, NaN→0).
        let print_sens: Vec<[f64; 3]> = self
            .print
            .log_sensitivity_f64()
            .iter()
            .map(|row| {
                let mut o = [0.0; 3];
                for c in 0..3 {
                    let v = 10f64.powf(row[c]);
                    o[c] = if v.is_nan() { 0.0 } else { v };
                }
                o
            })
            .collect();
        let print_log_exp = self.print.log_exposure_f64();
        // Print density curves: model-evaluated at gamma 1 whenever the
        // profile carries a fitted `density_curves_model` (identity when the
        // morph is inactive, morphed when active — matching the CPU
        // `develop_print_morph` path); stored RAW curves at the configured
        // gamma only for model-less profiles. Computed once on CPU here so
        // the resident print density pass needs no shader change.
        let morph = &self.params.print_render.density_curves_morph;
        let (print_curves, print_gamma_eff) = match self.print.data.density_curves_model.as_ref() {
            Some(model) => match crate::print_morph::morph_density_curves(
                &print_log_exp,
                model,
                morph,
                self.print.is_positive(),
            ) {
                Ok(curves) => (curves, 1.0),
                Err(e) => {
                    tracing::error!(error = %e, "print-curve model eval failed; using stored curves");
                    (
                        self.print.density_curves_f64(),
                        self.params.print_render.density_curve_gamma as f64,
                    )
                }
            },
            None => (
                self.print.density_curves_f64(),
                self.params.print_render.density_curve_gamma as f64,
            ),
        };
        let print_channel_density: Vec<[f64; 3]> = self
            .print
            .data
            .channel_density
            .iter()
            .map(|r| {
                [
                    r.first().copied().unwrap_or(0.0),
                    r.get(1).copied().unwrap_or(0.0),
                    r.get(2).copied().unwrap_or(0.0),
                ]
            })
            .collect();
        let print_base_density = self.print.data.base_density.clone();

        // Scanning: viewing illuminant + normalization + combined XYZ→RGB
        // matrix. For scan_film we scan the developed film directly, so the
        // viewing illuminant and dye-density wavelength count come from the
        // film, not the print (mirrors the CPU scanning stage, which is
        // handed `self.film` as its profile when scan_film).
        let scan_profile = if self.params.io.scan_film {
            &self.film
        } else {
            &self.print
        };
        let viewing_illu_f32 =
            crate::illuminants::select_illuminant_f32(&scan_profile.info.viewing_illuminant, true);
        let viewing_illu: Vec<f64> =
            crate::illuminants::select_illuminant_f64(&scan_profile.info.viewing_illuminant, true)
                .into_owned();
        let n_wl = if self.params.io.scan_film {
            film_channel_density.len()
        } else {
            print_channel_density.len()
        };
        let scan_norm: f64 = (0..n_wl)
            .map(|i| viewing_illu[i] * spektrafilm_math::spectral::CMF_Y[i] as f64)
            .sum();
        let viewing_white = spektrafilm_math::spectral::illuminant_xyz_f64(&viewing_illu_f32);
        let output_white = spektrafilm_math::spectral::colorspace_white_xyz_f64(
            &self.params.io.output_color_space,
        );
        let adapt = spektrafilm_math::colorspace::chromatic_adaptation_matrix_f64(
            viewing_white,
            output_white,
        );
        let base_xyz_to_rgb = match self.params.io.output_color_space.as_str() {
            "sRGB" => spektrafilm_math::colorspace::XYZ_TO_SRGB_F64,
            "ProPhoto RGB" => spektrafilm_math::colorspace::XYZ_TO_PROPHOTO_F64,
            "Rec. 2020" | "Rec2020" | "ITU-R BT.2020" => {
                spektrafilm_math::colorspace::XYZ_TO_REC2020_F64
            }
            "ACES2065-1" => spektrafilm_math::colorspace::XYZ_TO_ACES_F64,
            _ => spektrafilm_math::colorspace::XYZ_TO_SRGB_F64,
        };
        let mut scan_xyz_to_rgb = [[0.0f64; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                scan_xyz_to_rgb[i][j] = base_xyz_to_rgb[i][0] * adapt[0][j]
                    + base_xyz_to_rgb[i][1] * adapt[1][j]
                    + base_xyz_to_rgb[i][2] * adapt[2][j];
            }
        }

        let pix_um = stages::filming::pixel_size_um(
            self.params.camera.film_format_mm,
            width,
            height,
        );

        // print_exposure_factor × print_exposure, with the B&W printing
        // exposure correction folded in (CPU applies it as a further raw
        // multiply; print_spectral applies the whole product as one
        // normalization). 1.0 except on a corrected print scan.
        let print_exposure_scale =
            self.params.enlarger.print_exposure as f64 * color_ref.printing_exposure_correction;
        let print_norm_factor = self.print_exposure_factor * print_exposure_scale;

        // Halation in the resident chain — only built when the halation
        // stage is active. Mirrors `apply_halation_um`: averages the
        // per-channel µm sigmas, converts to pixel space, and passes the
        // resulting scalars to the shaders.
        let halation = if self.params.film_render.halation.active {
            let pix_um = stages::filming::pixel_size_um(
                self.params.camera.film_format_mm,
                width,
                height,
            );
            let h = &self.params.film_render.halation;
            // GPU shaders take f32 — narrow at the boundary.
            let avg_f64 = |a: [f64; 3]| (a[0] + a[1] + a[2]) / 3.0;
            let strength_avg = (avg_f64(h.halation_strength) * h.halation_amount) as f32;
            let a_tot = [
                (h.halation_strength[0] * h.halation_amount) as f32,
                (h.halation_strength[1] * h.halation_amount) as f32,
                (h.halation_strength[2] * h.halation_amount) as f32,
            ];
            Some(spektrafilm_gpu::HalationGpuParams {
                scatter_amount: h.scatter_amount as f32,
                scatter_core_px: (avg_f64(h.scatter_core_um) * h.scatter_spatial_scale
                    / pix_um as f64) as f32,
                scatter_tail_px: (avg_f64(h.scatter_tail_um) * h.scatter_spatial_scale
                    / pix_um as f64) as f32,
                scatter_tail_weight: [
                    h.scatter_tail_weight[0] as f32,
                    h.scatter_tail_weight[1] as f32,
                    h.scatter_tail_weight[2] as f32,
                ],
                halation_amount: h.halation_amount as f32,
                halation_strength_avg: strength_avg,
                halation_a_tot: a_tot,
                halation_first_sigma_px: (avg_f64(h.halation_first_sigma_um)
                    * h.halation_spatial_scale
                    / pix_um as f64) as f32,
                halation_n_bounces: h.halation_n_bounces,
                halation_bounce_decay: h.halation_bounce_decay as f32,
                halation_renormalize: h.halation_renormalize,
            })
        } else {
            None
        };

        // DIR couplers in the resident chain. Mirrors CPU
        // `apply_density_correction`: build the scaled couplers matrix and
        // pre-compute the "density curves before DIR" once. The shader
        // re-interpolates these against `log_raw - correction`.
        // Held in this binding so `&density_curves_0_f64` outlives the
        // backend call.
        let dir_inputs = if self.params.film_render.dir_couplers.active {
            let pix_um = stages::filming::pixel_size_um(
                self.params.camera.film_format_mm,
                width,
                height,
            );
            let dir = &self.params.film_render.dir_couplers;
            let matrix = spektrafilm_model::couplers::compute_dir_couplers_matrix(
                dir.gamma_samelayer_rgb,
                dir.gamma_interlayer_r_to_gb,
                dir.gamma_interlayer_g_to_rb,
                dir.gamma_interlayer_b_to_rg,
                dir.inhibition_samelayer,
                dir.inhibition_interlayer,
            );
            let mut matrix_scaled = matrix;
            for row in &mut matrix_scaled {
                for v in row.iter_mut() {
                    *v *= dir.amount;
                }
            }
            let film_curves_f32 = self.film.density_curves_f32();
            let film_log_exp_f32 = self.film.log_exposure_f32();
            let norm_curves_f32 =
                spektrafilm_model::density_curves::normalize_density_curves(&film_curves_f32);
            // Narrow matrix to f32 just for the compute_curves_before_dir helper
            // (which still operates on f32 density curves from the profile).
            let matrix_scaled_f32: [[f32; 3]; 3] = [
                [
                    matrix_scaled[0][0] as f32,
                    matrix_scaled[0][1] as f32,
                    matrix_scaled[0][2] as f32,
                ],
                [
                    matrix_scaled[1][0] as f32,
                    matrix_scaled[1][1] as f32,
                    matrix_scaled[1][2] as f32,
                ],
                [
                    matrix_scaled[2][0] as f32,
                    matrix_scaled[2][1] as f32,
                    matrix_scaled[2][2] as f32,
                ],
            ];
            let density_curves_0_f32 = spektrafilm_model::couplers::compute_curves_before_dir(
                &norm_curves_f32,
                &film_log_exp_f32,
                &matrix_scaled_f32,
                self.film.is_positive(),
            );
            let density_curves_0_f64: Vec<[f64; 3]> = density_curves_0_f32
                .iter()
                .map(|row| [row[0] as f64, row[1] as f64, row[2] as f64])
                .collect();
            let density_max_f32 = spektrafilm_model::density_curves::max_density(&norm_curves_f32);
            Some((
                density_curves_0_f64,
                matrix_scaled,
                density_max_f32,
                pix_um,
                dir.diffusion_size_um,
                dir.diffusion_tail_um,
                dir.diffusion_tail_weight,
                self.film.is_positive(),
                self.params.film_render.density_curve_gamma as f64,
            ))
        } else {
            None
        };
        let dir = dir_inputs.map(|d| {
            // GPU shader path is f32 — narrow at the boundary.
            let matrix_f32: [[f32; 3]; 3] = [
                [d.1[0][0] as f32, d.1[0][1] as f32, d.1[0][2] as f32],
                [d.1[1][0] as f32, d.1[1][1] as f32, d.1[1][2] as f32],
                [d.1[2][0] as f32, d.1[2][1] as f32, d.1[2][2] as f32],
            ];
            PreparedDirCouplers {
                density_curves_0: d.0,
                matrix_scaled: matrix_f32,
                density_max: d.2,
                is_positive: d.7,
                diffusion_size_px: (d.4 / d.3 as f64) as f32,
                diffusion_tail_px: (d.5 / d.3 as f64) as f32,
                diffusion_tail_weight: d.6 as f32,
                gamma_factor: d.8,
            }
        });

        // Grain in the resident chain — same per-channel particle math as
        // `apply_grain_to_density`. The GPU uses normal-approximation
        // sampling; CPU does the same whenever λ > 30 / var > 9, which is
        // the typical regime for ≥ 1 MP images.
        let grain = if self.params.film_render.grain.active {
            let pix_um = stages::filming::pixel_size_um(
                self.params.camera.film_format_mm,
                width,
                height,
            )
            .max(1e-3);
            let g = &self.params.film_render.grain;
            let pixel_area = pix_um * pix_um;
            let n_sub = g.n_sub_layers.clamp(1, 3);
            let sl_scales_f64 = spektrafilm_model::grain::normalized_sublayer_scales(
                g.sublayers_active,
                g.agx_particle_scale_layers,
                n_sub,
            );
            let sublayer_scales = [
                sl_scales_f64[0] as f32,
                sl_scales_f64[1] as f32,
                sl_scales_f64[2] as f32,
            ];
            let mut npp = [0.0f32; 3];
            for c in 0..3 {
                let particle_area = (g.agx_particle_area_um2 * g.agx_particle_scale[c]).max(1e-6);
                npp[c] = (((pixel_area as f64 / particle_area) / n_sub as f64) as f32).max(0.5);
            }
            let film_curves_f32 = self.film.density_curves_f32();
            let norm_curves_f32 =
                spektrafilm_model::density_curves::normalize_density_curves(&film_curves_f32);
            let dmax_curves = spektrafilm_model::density_curves::max_density(&norm_curves_f32);
            let mut density_max = [0.0f32; 3];
            let mut dye_sigma_sum = 0.0f32;
            for c in 0..3 {
                density_max[c] = dmax_curves[c] + g.density_min[c] as f32;
                let od_particle = density_max[c] / npp[c].max(0.5);
                dye_sigma_sum += g.blur_dye_clouds_um.max(0.0) * od_particle.max(0.0).sqrt();
            }
            let dye_cloud_blur_px = dye_sigma_sum / 3.0;
            let micro_cell_px = if g.micro_structure[1] > 0.0 {
                g.micro_structure[1] / pix_um
            } else {
                0.0
            };
            Some(spektrafilm_gpu::GrainGpuParams {
                density_min: [
                    g.density_min[0] as f32,
                    g.density_min[1] as f32,
                    g.density_min[2] as f32,
                ],
                density_max,
                n_particles_per_pixel: npp,
                grain_uniformity: [
                    g.uniformity[0] as f32,
                    g.uniformity[1] as f32,
                    g.uniformity[2] as f32,
                ],
                n_sub_layers: n_sub,
                base_seed: g.seed,
                grain_blur: g.blur,
                sublayer_scales,
                dye_cloud_blur_px,
                micro_structure: [g.micro_structure[0].clamp(0.0, 1.0), micro_cell_px],
                mult_usm: g.mult_usm,
                monochrome: g.monochrome,
            })
        } else {
            None
        };

        // Glare in the resident chain — applied after scan_spectral on the
        // final RGB buffer. Mirrors the CPU lognormal + blur + add. The CPU
        // scanning stage reads `film_render.glare` on the scan_film path and
        // `print_render.glare` on the print path — follow the same choice.
        let glare_params = if self.params.io.scan_film {
            &self.params.film_render.glare
        } else {
            &self.params.print_render.glare
        };
        let glare = if glare_params.active && glare_params.percent > 0.0 {
            let g = glare_params;
            // LogNormal parameters (same derivation as `compute_random_glare_amount`).
            let m = g.percent as f64;
            let s = (g.roughness * g.percent) as f64;
            let sigma2 = (1.0 + (s * s) / (m * m)).ln();
            let sigma = sigma2.sqrt();
            let mu = m.ln() - sigma2 / 2.0;
            // glare_rgb_offset = (XYZ→RGB) · illuminant_xyz / 100.
            let mut illu_xyz = [0.0f64; 3];
            for i in 0..n_wl {
                illu_xyz[0] += viewing_illu[i] * spektrafilm_math::spectral::CMF_X[i] as f64;
                illu_xyz[1] += viewing_illu[i] * spektrafilm_math::spectral::CMF_Y[i] as f64;
                illu_xyz[2] += viewing_illu[i] * spektrafilm_math::spectral::CMF_Z[i] as f64;
            }
            for c in 0..3 {
                illu_xyz[c] /= scan_norm;
            }
            let mut offset_rgb = [0.0f32; 3];
            for i in 0..3 {
                let v = scan_xyz_to_rgb[i][0] * illu_xyz[0]
                    + scan_xyz_to_rgb[i][1] * illu_xyz[1]
                    + scan_xyz_to_rgb[i][2] * illu_xyz[2];
                offset_rgb[i] = (v / 100.0) as f32;
            }
            Some(spektrafilm_gpu::GlareGpuParams {
                mu: mu as f32,
                sigma: sigma as f32,
                blur_px: g.blur,
                base_seed: 42,
                rgb_offset: offset_rgb,
            })
        } else {
            None
        };

        // Unsharp mask: scanner.unsharp_mask = [sigma, amount].
        let [usm_sigma, usm_amount] = self.params.scanner.unsharp_mask;
        let unsharp = if usm_sigma > 0.0 && usm_amount > 0.0 {
            Some(spektrafilm_gpu::UnsharpGpuParams {
                sigma_px: usm_sigma,
                amount: usm_amount,
            })
        } else {
            None
        };

        let camera_lens_blur_px = if self.params.camera.lens_blur_um > 0.0 {
            Some(self.params.camera.lens_blur_um / pix_um)
        } else {
            None
        };

        let scanner_lens_blur_px = if self.params.scanner.lens_blur > 0.0 {
            Some(self.params.scanner.lens_blur)
        } else {
            None
        };

        let hboost = &self.params.film_render.halation;
        let highlight_boost = if hboost.boost_ev != 0.0 {
            Some(spektrafilm_gpu::HighlightBoostGpuParams {
                boost_ev: hboost.boost_ev as f32,
                boost_range: hboost.boost_range as f32,
                protect_ev: hboost.protect_ev as f32,
            })
        } else {
            None
        };

        // Camera diffusion filter plan (downsampled sum-of-Gaussians) for the
        // resident chain. `None` when the filter is a no-op.
        let diffusion = if self.params.camera.diffusion_filter.active {
            spektrafilm_model::diffusion::diffusion_gpu_plan(
                &self.params.camera.diffusion_filter.to_model(),
                pix_um as f64,
                width,
                height,
            )
        } else {
            None
        };

        let enlarger_diffusion =
            if !self.params.io.scan_film && self.params.enlarger.diffusion_filter.active {
                spektrafilm_model::diffusion::diffusion_gpu_plan(
                    &self.params.enlarger.diffusion_filter.to_model(),
                    pix_um as f64,
                    width,
                    height,
                )
            } else {
                None
            };

        Some(PreparedResidentChain {
            width,
            height,
            front,
            auto_exposure,
            exposure_compensation_ev: self.params.camera.exposure_compensation_ev as f64,
            filming_exposure_correction: color_ref.filming_exposure_correction,
            film_log_exp,
            film_curves_norm,
            film_gamma: self.params.film_render.density_curve_gamma as f64,
            film_channel_density,
            film_base_density,
            print_illuminant: self.print_illuminant.clone(),
            print_sens,
            print_norm_factor,
            print_log_exp,
            print_density_curves: print_curves,
            print_gamma: print_gamma_eff,
            print_channel_density,
            print_base_density,
            preflash: self.preflash_raw,
            viewing_illuminant: viewing_illu,
            scan_norm,
            scan_xyz_to_rgb,
            bw_xyz_remap: color_ref.xyz_remap(),
            scan_film: self.params.io.scan_film,
            halation,
            dir,
            grain,
            glare,
            gamut: self.output_gamut.gpu_params().map(|g| PreparedGamut {
                mode: g.mode,
                knee: g.knee,
                lightness: g.lightness,
                l_white: g.l_white,
                l_min: g.l_min,
                l_max: g.l_max,
                cmax: g.cmax.to_vec(),
                n_l: g.n_l,
                n_h: g.n_h,
            }),
            unsharp,
            camera_lens_blur_px,
            scanner_lens_blur_px,
            highlight_boost,
            diffusion,
            enlarger_diffusion,
            print_exposure_scale,
            output_cctf_encoding: self.params.io.output_cctf_encoding,
        })
    }

    /// After the GPU fast path returns linear RGB, apply sRGB encoding + clip
    /// (the only post-scan op when no scanner blur/unsharp/glare is active).
    fn apply_post_scan(&self, rgb: ImageBuf) -> ImageBuf {
        apply_post_scan_encoding(rgb, self.params.io.output_cctf_encoding)
    }
}

fn apply_post_scan_encoding(mut rgb: ImageBuf, output_cctf_encoding: bool) -> ImageBuf {
    use rayon::prelude::*;
    use spektrafilm_math::precision::from_f64;
    let zero = from_f64(0.0);
    let one = from_f64(1.0);
    if output_cctf_encoding {
        rgb.data.par_iter_mut().for_each(|v| {
            *v = spektrafilm_math::precision::srgb_encode((*v).clamp(zero, one));
        });
    } else {
        rgb.data
            .par_iter_mut()
            .for_each(|v| *v = (*v).clamp(zero, one));
    }
    rgb
}

fn select_illuminant(name: &str) -> &'static [f32] {
    use spektrafilm_math::spectral;
    match name {
        "D50" => &spectral::ILLUMINANT_D50,
        "D55" => &spectral::ILLUMINANT_D55,
        "D65" => &spectral::ILLUMINANT_D65,
        _ => &spectral::ILLUMINANT_D55,
    }
}

fn select_illuminant_f64(name: &str) -> &'static [f64] {
    use spektrafilm_math::spectral;
    match name {
        "D50" => &spectral::ILLUMINANT_D50_F64,
        "D55" => &spectral::ILLUMINANT_D55_F64,
        "D65" => &spectral::ILLUMINANT_D65_F64,
        _ => &spectral::ILLUMINANT_D55_F64,
    }
}
