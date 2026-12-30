//! Phase D – analog electronic video (tape/VHS signal chain + CRT display).
//!
//! Two selectable backends live behind [`AnalogVideoParams::model`]:
//! * [`AnalogVideoModel::NtscRs`]: the `ntsc-rs` signal processor for NTSC
//!   composite/chroma filtering, VHS bandwidth/ringing/head-switching, tracking
//!   noise and snow, followed by a clean-room CRT optical model (curvature,
//!   scanlines, optional RGB aperture grille, bloom, vignette, optional
//!   phosphor persistence).
//! * [`AnalogVideoModel::VhsPhys`]: the physical `vhsphys-core` simulation
//!   (FM tape record/playback, head/tape physics, deck electronics, CRT
//!   decoding) wrapped in `crate::vhs_phys`; it is a streaming backend with a
//!   three-frame lookahead.

use std::f32::consts::TAU;

use ntsc_rs::settings::SettingsBlock;
use ntsc_rs::settings::standard::{
    ChromaLowpass, FbmNoiseSettings, HeadSwitchingMidLineSettings, HeadSwitchingSettings,
    NtscEffect, RingingSettings, TrackingNoiseSettings, UseField, VHSEdgeWaveSettings,
    VHSSharpenSettings, VHSSettings, VHSTapeSpeed,
};
use ntsc_rs::yiq_fielding::Rgb;
use ntsc_rs::ctx;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spektrafilm_math::colorspace::{
    REC2020_TO_XYZ_F64, SRGB_TO_XYZ_F64, XYZ_TO_REC2020_F64, XYZ_TO_SRGB_F64, convert_rgb_linear,
    srgb_decode_f64, srgb_encode_f64,
};
use spektrafilm_math::gaussian::gaussian_blur;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f32, from_f64, to_f64};

use crate::vhs_phys::{VhsPhysParams, VhsPhysStream};

/// Signal/display backend for the analog-video stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnalogVideoModel {
    /// Fast look-emulation path: `ntsc-rs` NTSC/VHS signal chain plus the
    /// clean-room CRT optics below.
    #[default]
    NtscRs,
    /// Physical VHS model via `vhsphys-core` (FM tape recording/playback,
    /// head/tape physics, deck electronics, CRT decoding; see `vhs_phys`).
    VhsPhys,
}

/// High-level VHS/NTSC condition preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TapePreset {
    /// Broadcast-style NTSC filtering with minimal noise and no tape transport model.
    Clean,
    /// Good VHS cassette: SP transport, mild bandwidth loss, head switching, light noise.
    #[default]
    VhsGood,
    /// Worn cassette/deck: stronger ringing, tracking noise, chroma loss and edge wave.
    VhsWorn,
    /// Damaged tape/deck: heavy snow, tracking and head-switching artifacts.
    VhsDamaged,
}

/// VHS transport speed selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TapeSpeed {
    #[default]
    Sp,
    Lp,
    Ep,
}

impl From<TapeSpeed> for VHSTapeSpeed {
    fn from(value: TapeSpeed) -> Self {
        match value {
            TapeSpeed::Sp => VHSTapeSpeed::SP,
            TapeSpeed::Lp => VHSTapeSpeed::LP,
            TapeSpeed::Ep => VHSTapeSpeed::EP,
        }
    }
}

/// NTSC/VHS tape-signal emulation controls.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TapeSignalParams {
    pub enabled: bool,
    pub preset: TapePreset,
    /// Seed forwarded to `ntsc-rs`; same seed + frame index is deterministic.
    pub seed: i32,
    pub tape_speed: TapeSpeed,
    /// Multiplier for noise/ringing/tracking magnitudes (1.0 = preset strength).
    pub wear: f32,
}

impl Default for TapeSignalParams {
    fn default() -> Self {
        Self {
            enabled: true,
            preset: TapePreset::VhsGood,
            seed: 0,
            tape_speed: TapeSpeed::Sp,
            wear: 1.0,
        }
    }
}

impl TapeSignalParams {
    /// Build the corresponding `ntsc-rs` effect settings. All parameters are
    /// clamped/sanitized so malformed JSON cannot produce NaNs.
    pub fn build_ntsc_effect(&self) -> NtscEffect {
        let mut effect = NtscEffect::default();
        let wear = if self.wear.is_finite() {
            self.wear.clamp(0.0, 3.0)
        } else {
            1.0
        };
        let scale = |v: f32| if v.is_finite() { v * wear } else { 0.0 };

        effect.random_seed = self.seed;
        effect.use_field = UseField::InterleavedUpper;
        effect.vhs_settings = SettingsBlock {
            enabled: true,
            settings: VHSSettings {
                tape_speed: self.tape_speed.into(),
                chroma_loss: 0.000025,
                sharpen: SettingsBlock {
                    enabled: true,
                    settings: VHSSharpenSettings {
                        intensity: 0.25,
                        frequency: 0.8,
                    },
                },
                edge_wave: SettingsBlock {
                    enabled: false,
                    settings: VHSEdgeWaveSettings::default(),
                },
            },
        };
        effect.head_switching = SettingsBlock {
            enabled: true,
            settings: HeadSwitchingSettings {
                height: 6,
                offset: 2,
                horiz_shift: 64.0,
                mid_line: SettingsBlock {
                    enabled: true,
                    settings: HeadSwitchingMidLineSettings {
                        position: 0.9,
                        jitter: 0.05,
                    },
                },
            },
        };
        effect.tracking_noise = SettingsBlock {
            enabled: false,
            settings: TrackingNoiseSettings::default(),
        };
        effect.ringing = SettingsBlock {
            enabled: true,
            settings: RingingSettings {
                frequency: 0.45,
                power: 3.0,
                intensity: scale(0.8),
            },
        };
        effect.composite_noise = SettingsBlock {
            enabled: true,
            settings: FbmNoiseSettings {
                frequency: 0.5,
                intensity: scale(0.04),
                detail: 2,
            },
        };
        effect.luma_noise = SettingsBlock {
            enabled: true,
            settings: FbmNoiseSettings {
                frequency: 0.5,
                intensity: scale(0.01),
                detail: 1,
            },
        };
        effect.chroma_noise = SettingsBlock {
            enabled: true,
            settings: FbmNoiseSettings {
                frequency: 0.05,
                intensity: scale(0.06),
                detail: 2,
            },
        };
        effect.luma_smear = 0.35;
        effect.snow_intensity = scale(0.00015);
        effect.snow_anisotropy = 0.4;
        effect.chroma_phase_noise_intensity = scale(0.0015);
        effect.chroma_phase_error = 0.0;
        effect.chroma_lowpass_in = ChromaLowpass::Full;
        effect.chroma_lowpass_out = ChromaLowpass::Full;
        effect.chroma_vert_blend = false;

        match self.preset {
            TapePreset::Clean => {
                effect.vhs_settings.enabled = false;
                effect.head_switching.enabled = false;
                effect.ringing.settings.intensity = scale(0.25);
                effect.composite_noise.settings.intensity = scale(0.01);
                effect.luma_noise.settings.intensity = scale(0.004);
                effect.chroma_noise.settings.intensity = scale(0.02);
                effect.snow_intensity = scale(0.00003);
                effect.chroma_phase_noise_intensity = scale(0.0004);
                effect.luma_smear = 0.22;
            }
            TapePreset::VhsGood => {}
            TapePreset::VhsWorn => {
                effect.vhs_settings.settings.chroma_loss = 0.0001;
                effect.vhs_settings.settings.sharpen.settings.intensity = 0.45;
                effect.vhs_settings.settings.edge_wave = SettingsBlock {
                    enabled: true,
                    settings: VHSEdgeWaveSettings {
                        intensity: scale(0.6),
                        speed: 5.0,
                        frequency: 0.06,
                        detail: 2,
                    },
                };
                effect.head_switching.settings.height = 10;
                effect.head_switching.settings.offset = 3;
                effect.head_switching.settings.horiz_shift = 82.0;
                effect.head_switching.settings.mid_line.settings.jitter = 0.09;
                effect.tracking_noise = SettingsBlock {
                    enabled: true,
                    settings: TrackingNoiseSettings {
                        height: 10,
                        wave_intensity: scale(8.0),
                        snow_intensity: scale(0.015),
                        snow_anisotropy: 0.25,
                        noise_intensity: scale(0.15),
                    },
                };
                effect.ringing.settings.intensity = scale(2.2);
                effect.composite_noise.settings.intensity = scale(0.1);
                effect.luma_noise.settings.intensity = scale(0.025);
                effect.chroma_noise.settings.intensity = scale(0.14);
                effect.snow_intensity = scale(0.0008);
                effect.chroma_phase_noise_intensity = scale(0.008);
                effect.chroma_phase_error = 6.0;
                effect.chroma_delay_horizontal = 1.5;
                effect.luma_smear = 0.55;
            }
            TapePreset::VhsDamaged => {
                effect.vhs_settings.settings.chroma_loss = 0.00045;
                effect.vhs_settings.settings.sharpen.settings.intensity = 0.6;
                effect.vhs_settings.settings.edge_wave = SettingsBlock {
                    enabled: true,
                    settings: VHSEdgeWaveSettings {
                        intensity: scale(1.2),
                        speed: 3.0,
                        frequency: 0.05,
                        detail: 2,
                    },
                };
                effect.head_switching.settings.height = 14;
                effect.head_switching.settings.offset = 4;
                effect.head_switching.settings.horiz_shift = 100.0;
                effect.head_switching.settings.mid_line = SettingsBlock {
                    enabled: true,
                    settings: HeadSwitchingMidLineSettings {
                        position: 0.78,
                        jitter: 0.14,
                    },
                };
                effect.tracking_noise = SettingsBlock {
                    enabled: true,
                    settings: TrackingNoiseSettings {
                        height: 16,
                        wave_intensity: scale(15.0),
                        snow_intensity: scale(0.045),
                        snow_anisotropy: 0.25,
                        noise_intensity: scale(0.35),
                    },
                };
                effect.ringing.settings.intensity = scale(3.8);
                effect.composite_noise.settings.intensity = scale(0.22);
                effect.luma_noise.settings.intensity = scale(0.05);
                effect.chroma_noise.settings.intensity = scale(0.26);
                effect.snow_intensity = scale(0.0035);
                effect.chroma_phase_noise_intensity = scale(0.02);
                effect.chroma_phase_error = 14.0;
                effect.chroma_delay_horizontal = 3.0;
                effect.luma_smear = 0.8;
            }
        }
        effect
    }
}

/// Clean-room CRT display model parameters (display-linear optical stage).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CrtParams {
    pub enabled: bool,
    /// Barrel curvature; 0 = flat panel.
    pub curvature: f32,
    /// Visibility of electron-beam scanlines (0 = none, 1 = maximum).
    pub scanline_strength: f32,
    /// Number of visible scanline periods across the image height.
    pub scanline_count: f32,
    /// RGB aperture-grille / phosphor triad modulation strength.
    pub aperture_grille: f32,
    /// Number of RGB triads across the image width.
    pub triad_columns: f32,
    /// Highlight bloom/glow strength (linear-light additive).
    pub bloom: f32,
    /// Bloom Gaussian radius as a fraction of image height.
    pub bloom_radius: f32,
    /// Radial corner vignette strength.
    pub vignette: f32,
    /// Phosphor persistence between sequential frames (0 = none, <0.9 sensible).
    pub phosphor_persistence: f32,
}

impl Default for CrtParams {
    fn default() -> Self {
        Self {
            enabled: true,
            curvature: 0.08,
            scanline_strength: 0.15,
            scanline_count: 240.0,
            aperture_grille: 0.0,
            triad_columns: 240.0,
            bloom: 0.15,
            bloom_radius: 0.012,
            vignette: 0.12,
            phosphor_persistence: 0.0,
        }
    }
}

impl CrtParams {
    fn sanitized(&self) -> Self {
        let finite = |v: f32, d: f32| if v.is_finite() { v } else { d };
        Self {
            enabled: self.enabled,
            curvature: finite(self.curvature, 0.08).clamp(0.0, 1.5),
            scanline_strength: finite(self.scanline_strength, 0.15).clamp(0.0, 1.0),
            scanline_count: finite(self.scanline_count, 240.0).clamp(1.0, 8192.0),
            aperture_grille: finite(self.aperture_grille, 0.0).clamp(0.0, 1.0),
            triad_columns: finite(self.triad_columns, 240.0).clamp(3.0, 16384.0),
            bloom: finite(self.bloom, 0.15).clamp(0.0, 2.0),
            bloom_radius: finite(self.bloom_radius, 0.012).clamp(0.0, 0.25),
            vignette: finite(self.vignette, 0.12).clamp(0.0, 1.0),
            phosphor_persistence: finite(self.phosphor_persistence, 0.0).clamp(0.0, 0.95),
        }
    }
}

/// Complete analog-electronic-video configuration (tape signal + CRT display).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AnalogVideoParams {
    pub enabled: bool,
    /// Selects the fast `ntsc-rs` + CRT path or the physical `vhs-phys` engine.
    pub model: AnalogVideoModel,
    pub tape: TapeSignalParams,
    pub crt: CrtParams,
    /// Physical `vhs-phys` parameters (used when `model == VhsPhys`).
    pub vhs_phys: VhsPhysParams,
}

impl AnalogVideoParams {
    pub fn is_active(&self) -> bool {
        if !self.enabled {
            return false;
        }
        match self.model {
            AnalogVideoModel::NtscRs => self.tape.enabled || self.crt.enabled,
            AnalogVideoModel::VhsPhys => true,
        }
    }
}

/// Stateful per-session analog video processor (holds phosphor persistence).
pub struct AnalogVideoProcessor {
    params: AnalogVideoParams,
    tape_effect: Option<NtscEffect>,
    last_frame_index: Option<u64>,
    last_emitted: Vec<f32>,
    vhs_phys: Option<VhsPhysStream>,
}

impl AnalogVideoProcessor {
    pub fn try_new(params: &AnalogVideoParams) -> Result<Self, String> {
        let params = params.clone();
        let tape_effect = (params.model == AnalogVideoModel::NtscRs && params.tape.enabled)
            .then(|| params.tape.build_ntsc_effect());
        let vhs_phys = if params.model == AnalogVideoModel::VhsPhys {
            Some(VhsPhysStream::new(&params.vhs_phys)?)
        } else {
            None
        };
        Ok(Self {
            params,
            tape_effect,
            last_frame_index: None,
            last_emitted: Vec::new(),
            vhs_phys,
        })
    }

    /// True when the physical `vhs-phys` streaming engine is selected.
    pub fn is_streaming(&self) -> bool {
        self.vhs_phys.is_some()
    }

    /// Reset temporal state (phosphor persistence) at the start of a clip/export.
    pub fn reset(&mut self) {
        self.last_frame_index = None;
        self.last_emitted.clear();
        if let Some(v) = &mut self.vhs_phys {
            v.reset();
        }
    }

    /// Process one linear ITU-R BT.2020 frame, returning a linear Rec.2020 frame.
    pub fn process(&mut self, img: &ImageBuf, frame_index: u64) -> ImageBuf {
        if !self.params.is_active() || img.width == 0 || img.height == 0 {
            return img.clone();
        }
        if let Some(vhs_phys) = &self.vhs_phys {
            // One-shot helper: builds a short stateless physical session
            // around this frame (see `push_sequential`/`finish_sequential` for
            // the true streaming render used by sessions).
            return vhs_phys
                .process_single(img, frame_index)
                .unwrap_or_else(|_| img.clone());
        }
        let w = img.width as usize;
        let h = img.height as usize;
        let n = w * h;

        // Linear Rec.2020 -> gamma-encoded sRGB/BT.709 display RGB (f32).
        let mut rgb = vec![0f32; n * 3];
        rgb.par_chunks_exact_mut(3)
            .zip(img.data.par_chunks_exact(3))
            .for_each(|(dst, src)| {
                let rec = [to_f64(src[0]), to_f64(src[1]), to_f64(src[2])];
                let lin = convert_rgb_linear(rec, &REC2020_TO_XYZ_F64, &XYZ_TO_SRGB_F64);
                for c in 0..3 {
                    dst[c] = srgb_encode_f64(lin[c].clamp(0.0, 1.0)) as f32;
                }
            });

        // NTSC/VHS signal chain.
        if let Some(effect) = &self.tape_effect {
            effect.apply_effect_to_buffer::<Rgb, f32>(
                ctx::global(),
                (w, h),
                &mut rgb,
                frame_index as usize,
                [1.0, 1.0],
            );
        }

        // Gamma-decode to linear sRGB/BT.709 display light for the CRT optics.
        let mut linear = vec![0f32; n * 3];
        linear
            .par_chunks_exact_mut(3)
            .zip(rgb.par_chunks_exact(3))
            .for_each(|(dst, src)| {
                for c in 0..3 {
                    dst[c] = srgb_decode_f64(src[c].clamp(0.0, 1.0) as f64) as f32;
                }
            });

        if self.params.crt.enabled {
            let crt = self.params.crt.sanitized();
            linear = apply_crt_optics(
                &linear,
                w,
                h,
                &crt,
                frame_index,
                &mut self.last_frame_index,
                &mut self.last_emitted,
            );
        } else if !self.last_emitted.is_empty() {
            self.reset();
        }

        // Linear sRGB/BT.709 -> linear Rec.2020.
        let mut out = ImageBuf::new(img.width, img.height);
        out.data
            .par_chunks_exact_mut(3)
            .zip(linear.par_chunks_exact(3))
            .for_each(|(dst, src)| {
                let srgb = [src[0] as f64, src[1] as f64, src[2] as f64];
                let rec = convert_rgb_linear(srgb, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64);
                for c in 0..3 {
                    let v = if rec[c].is_finite() {
                        rec[c].clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    dst[c] = from_f64(v);
                }
            });
        out
    }

    /// Stream one frame through the selected backend. For `ntsc-rs`/CRT this
    /// returns the processed current frame immediately; for `vhs-phys` it
    /// returns zero or more frames whose lookahead has become ready. Output
    /// tuples are `(source_frame_index, linear ImageBuf)`.
    pub fn push_sequential(
        &mut self,
        img: &ImageBuf,
        frame_index: u64,
    ) -> Result<Vec<(u64, ImageBuf)>, String> {
        if !self.params.is_active() {
            return Ok(vec![(frame_index, img.clone())]);
        }
        if let Some(vhs_phys) = &mut self.vhs_phys {
            vhs_phys.push(img, frame_index)
        } else {
            Ok(vec![(frame_index, self.process(img, frame_index))])
        }
    }

    /// Flush any buffered lookahead frames at the end of a sequential render.
    pub fn finish_sequential(&mut self) -> Result<Vec<(u64, ImageBuf)>, String> {
        if let Some(vhs_phys) = &mut self.vhs_phys {
            vhs_phys.finish()
        } else {
            Ok(Vec::new())
        }
    }
}

fn apply_crt_optics(
    linear_in: &[f32],
    w: usize,
    h: usize,
    crt: &CrtParams,
    frame_index: u64,
    last_frame_index: &mut Option<u64>,
    last_emitted: &mut Vec<f32>,
) -> Vec<f32> {
    let n = w * h;
    let sample_bilinear = |buf: &[f32], x: f32, y: f32| -> [f32; 3] {
        if x < 0.0 || y < 0.0 || x > (w - 1) as f32 || y > (h - 1) as f32 {
            return [0.0; 3];
        }
        let x0 = x.floor() as usize;
        let y0 = y.floor() as usize;
        let x1 = (x0 + 1).min(w - 1);
        let y1 = (y0 + 1).min(h - 1);
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let idx = |xx: usize, yy: usize| (yy * w + xx) * 3;
        let i00 = idx(x0, y0);
        let i10 = idx(x1, y0);
        let i01 = idx(x0, y1);
        let i11 = idx(x1, y1);
        let w00 = (1.0 - fx) * (1.0 - fy);
        let w10 = fx * (1.0 - fy);
        let w01 = (1.0 - fx) * fy;
        let w11 = fx * fy;
        let mut out = [0.0f32; 3];
        for c in 0..3 {
            out[c] = buf[i00 + c] * w00
                + buf[i10 + c] * w10
                + buf[i01 + c] * w01
                + buf[i11 + c] * w11;
        }
        out
    };

    // 1. Tube barrel curvature (inverse-mapped bilinear resampling).
    let curved: Vec<f32> = if crt.curvature > 1e-5 {
        let mut out = vec![0.0f32; n * 3];
        out.par_chunks_exact_mut(w * 3)
            .enumerate()
            .for_each(|(y, row)| {
                let ny = ((y as f32 + 0.5) / h as f32) * 2.0 - 1.0;
                for x in 0..w {
                    let nx = ((x as f32 + 0.5) / w as f32) * 2.0 - 1.0;
                    let r2 = nx * nx + ny * ny;
                    let scale = 1.0 + crt.curvature * r2;
                    let sx = ((nx * scale) * 0.5 + 0.5) * w as f32 - 0.5;
                    let sy = ((ny * scale) * 0.5 + 0.5) * h as f32 - 0.5;
                    let px = sample_bilinear(linear_in, sx, sy);
                    row[x * 3..x * 3 + 3].copy_from_slice(&px);
                }
            });
        out
    } else {
        linear_in.to_vec()
    };

    // 2. Electron-beam scanlines, optional aperture grille and vignette.
    let mut scanlined = vec![0.0f32; n * 3];
    scanlined
        .par_chunks_exact_mut(w * 3)
        .enumerate()
        .for_each(|(y, row)| {
            let ny = ((y as f32 + 0.5) / h as f32) * 2.0 - 1.0;
            let line_phase = (y as f32 + 0.5) / h as f32 * crt.scanline_count;
            let scan_gain =
                1.0 - crt.scanline_strength * (0.5 - 0.5 * (TAU * line_phase).cos());
            for x in 0..w {
                let nx = ((x as f32 + 0.5) / w as f32) * 2.0 - 1.0;
                let r2 = (nx * nx + ny * ny) * 0.5;
                let vig_gain = (1.0 - crt.vignette * r2).clamp(0.0, 1.0);
                let base = (y * w + x) * 3;
                for c in 0..3 {
                    let mask_gain = if crt.aperture_grille > 1e-5 {
                        let p = (x as f32 + 0.5) / w as f32 * crt.triad_columns + c as f32 / 3.0;
                        let tri = 0.5 - 0.5 * (TAU * p).cos();
                        1.0 - crt.aperture_grille * tri
                    } else {
                        1.0
                    };
                    row[x * 3 + c] = (curved[base + c] * scan_gain * vig_gain * mask_gain).max(0.0);
                }
            }
        });

    // 3. Highlight bloom in display-linear light.
    let mut lit = scanlined;
    if crt.bloom > 1e-5 && crt.bloom_radius > 1e-5 {
        let sigma = (crt.bloom_radius * h as f32).clamp(0.5, 96.0);
        let mut bright = ImageBuf::new(w as u32, h as u32);
        let threshold = 0.35f32;
        bright
            .data
            .par_chunks_exact_mut(3)
            .zip(lit.par_chunks_exact(3))
            .for_each(|(dst, src)| {
                for c in 0..3 {
                    dst[c] = from_f32((src[c] - threshold).max(0.0));
                }
            });
        let blurred = gaussian_blur(&bright, sigma);
        lit.par_chunks_exact_mut(3)
            .zip(blurred.data.par_chunks_exact(3))
            .for_each(|(dst, src)| {
                for c in 0..3 {
                    dst[c] = (dst[c] + crt.bloom * src[c] as f32).max(0.0);
                }
            });
    }

    // 4. Optional phosphor persistence (sequential frames only).
    if crt.phosphor_persistence > 1e-5 {
        let sequential = last_frame_index.is_some_and(|last| last.wrapping_add(1) == frame_index);
        if sequential && last_emitted.len() == lit.len() {
            lit.par_iter_mut()
                .zip(last_emitted.par_iter())
                .for_each(|(cur, prev)| {
                    *cur = (*cur + crt.phosphor_persistence * *prev).clamp(0.0, 1.0);
                });
        } else {
            for v in &mut lit {
                *v = v.clamp(0.0, 1.0);
            }
        }
        *last_frame_index = Some(frame_index);
        *last_emitted = lit.clone();
    } else {
        *last_frame_index = None;
        last_emitted.clear();
        for v in &mut lit {
            *v = v.clamp(0.0, 1.0);
        }
    }

    lit
}

/// One-shot helper for single frame previews (no temporal persistence).
pub fn apply_analog_video_frame(
    img: &ImageBuf,
    params: &AnalogVideoParams,
    frame_index: u64,
) -> ImageBuf {
    if !params.is_active() {
        return img.clone();
    }
    match AnalogVideoProcessor::try_new(params) {
        Ok(mut processor) => processor.process(img, frame_index),
        Err(_) => img.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spektrafilm_math::precision::{from_f64, to_f64};

    fn test_image(w: u32, h: u32) -> ImageBuf {
        let mut img = ImageBuf::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.set(
                    x,
                    y,
                    [
                        from_f64(x as f64 / w.max(1) as f64),
                        from_f64(y as f64 / h.max(1) as f64),
                        from_f64(0.25),
                    ],
                );
            }
        }
        img
    }

    fn max_diff(a: &ImageBuf, b: &ImageBuf) -> f64 {
        a.data
            .iter()
            .zip(b.data.iter())
            .map(|(x, y)| (to_f64(*x) - to_f64(*y)).abs())
            .fold(0.0, f64::max)
    }

    #[test]
    fn disabled_analog_video_is_exact_identity() {
        let img = test_image(32, 24);
        let params = AnalogVideoParams::default();
        assert!(!params.is_active());
        let out = apply_analog_video_frame(&img, &params, 0);
        assert_eq!(img.data, out.data);
    }

    #[test]
    fn tape_stage_changes_image_deterministically() {
        let img = test_image(64, 48);
        let params = AnalogVideoParams {
            enabled: true,
            tape: TapeSignalParams {
                enabled: true,
                preset: TapePreset::VhsWorn,
                seed: 42,
                ..TapeSignalParams::default()
            },
            crt: CrtParams {
                enabled: false,
                ..CrtParams::default()
            },
            ..AnalogVideoParams::default()
        };
        let a = apply_analog_video_frame(&img, &params, 3);
        let b = apply_analog_video_frame(&img, &params, 3);
        assert_eq!(a.data, b.data, "same seed/frame must be deterministic");
        assert!(max_diff(&img, &a) > 1e-4, "VHS preset must alter pixels");
        let c = apply_analog_video_frame(&img, &params, 4);
        assert!(
            max_diff(&a, &c) > 1e-5,
            "different frame index should advance temporal noise"
        );
    }

    #[test]
    fn crt_scanlines_curvature_and_bloom_are_finite_and_changing() {
        let img = test_image(64, 48);
        let params = AnalogVideoParams {
            enabled: true,
            tape: TapeSignalParams {
                enabled: false,
                ..TapeSignalParams::default()
            },
            crt: CrtParams {
                enabled: true,
                curvature: 0.35,
                scanline_strength: 0.5,
                scanline_count: 12.0,
                bloom: 0.4,
                bloom_radius: 0.05,
                vignette: 0.2,
                ..CrtParams::default()
            },
            ..AnalogVideoParams::default()
        };
        let out = apply_analog_video_frame(&img, &params, 0);
        assert!(out.data.iter().all(|v| v.is_finite()));
        assert!(max_diff(&img, &out) > 1e-3);
        // Curvature pushes the extreme corners outside the source, so they go dark.
        let corner = to_f64(out.get(0, 0)[1]);
        let center = to_f64(out.get(out.width / 2, out.height / 2)[1]);
        assert!(corner < center + 0.2, "corner={corner} center={center}");
    }

    #[test]
    fn phosphor_persistence_leaves_decaying_afterglow_only_on_sequential_frames() {
        let white = {
            let mut img = ImageBuf::new(8, 8);
            for px in img.data.chunks_exact_mut(3) {
                for c in 0..3 {
                    px[c] = from_f64(1.0);
                }
            }
            img
        };
        let black = ImageBuf::new(8, 8);
        let params = AnalogVideoParams {
            enabled: true,
            tape: TapeSignalParams {
                enabled: false,
                ..TapeSignalParams::default()
            },
            crt: CrtParams {
                enabled: true,
                curvature: 0.0,
                scanline_strength: 0.0,
                bloom: 0.0,
                vignette: 0.0,
                phosphor_persistence: 0.5,
                ..CrtParams::default()
            },
            ..AnalogVideoParams::default()
        };
        let mut proc = AnalogVideoProcessor::try_new(&params).unwrap();
        let _ = proc.process(&white, 0);
        let afterglow = proc.process(&black, 1);
        assert!(
            to_f64(afterglow.get(4, 4)[1]) > 0.2,
            "afterglow should remain on sequential frame"
        );
        let reset_frame = proc.process(&black, 5);
        assert!(
            to_f64(reset_frame.get(4, 4)[1]) < 0.01,
            "non-sequential frame must not carry stale afterglow"
        );
    }
}
