//! Temporal film-motion effects for video: film breath, gate weave, animated
//! film damage, and per-frame grain seeding.
//!
//! The parameter model mirrors the temporal controls found in Dehancer's
//! shared preset state (period / length / impact / curve strengths). The
//! actual shader and curve code here is a clean Rust implementation for the
//! Laterna Magica pipeline, not a binary copy of Dehancer's shaders.
//!
//! Frame-based semantics:
//! * `period`: number of frames between new random knots (>= 1).
//! * `length`: loop length in frames; the effective loop is
//!   `floor(max(length, period) / period) * period` frames.
//! * `impact`: overall blend in percent (`0..=100`, values above 100 are
//!   clamped in effect strength where sensible).

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use spektrafilm_studio::{
    DefectPolarity, FullFrameCoord, LightLeakMotionMode, ScratchDustParams, StudioRecipe,
    analog_defects::evaluate_light_leak_at_time,
};

use crate::timeline::FrameTime;
use crate::shutter::ShutterParams;
use crate::analog_video::AnalogVideoParams;

const DOMAIN_BREATH_EXPOSURE: u64 = 0x4247_4558_5031;
const DOMAIN_BREATH_CONTRAST: u64 = 0x4247_434F_4E31;
const DOMAIN_BREATH_COLOR: u64 = 0x4247_434F_4C31;
const DOMAIN_WEAVE_X: u64 = 0x5756_5858_3031;
const DOMAIN_WEAVE_Y: u64 = 0x5756_5959_3031;
const DOMAIN_WEAVE_R: u64 = 0x5756_5252_3031;
const DOMAIN_DAMAGE_EVENT: u64 = 0x4441_4D47_4556;
const DOMAIN_DAMAGE_JITTER: u64 = 0x4441_4D47_4A54;
const DOMAIN_DAMAGE_AMOUNT: u64 = 0x4441_4D47_414D;
const DOMAIN_GRAIN_SEED: u64 = 0x4752_4149_4E31;
const DOMAIN_TRANSPORT_SCRATCH: u64 = 0x5452_5343_5241;
const DOMAIN_TRANSPORT_DUST: u64 = 0x5452_4455_5354;

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn hash_u32(seed: u64, a: u64, b: u64) -> u32 {
    let h = splitmix64(
        seed ^ splitmix64(a.wrapping_mul(0x9E37_79B9_7F4A_7C15))
            ^ splitmix64(b.wrapping_mul(0xD1B5_4A32_D192_ED03)),
    );
    (h >> 32) as u32
}

fn hash_unit(seed: u64, a: u64, b: u64) -> f32 {
    (hash_u32(seed, a, b) >> 8) as f32 / 16_777_216.0
}

fn hash_signed(seed: u64, a: u64, b: u64) -> f32 {
    hash_unit(seed, a, b) * 2.0 - 1.0
}

/// Deterministic 64-bit seed derivation used for temporal domains.
pub fn derive_frame_seed(base: u64, index: u64, domain: u64) -> u64 {
    splitmix64(base ^ domain ^ splitmix64(index.wrapping_add(1)))
}

/// Smooth periodic 1D noise sampled at a frame index.
///
/// Random knots are generated every `period` frames and periodically repeated
/// after `steps = floor(max(length, period) / period)` knots. Values are in
/// `[-1, 1]`. With `period == 1`, every frame gets a fresh uncorrelated knot.
fn periodic_hold_noise(seed: u64, frame: u64, period: u32, length: u32) -> f32 {
    let period = period.max(1) as u64;
    let length = (length as u64).max(period);
    let steps = (length / period).max(1);
    let loop_frames = steps * period;
    let pos = frame % loop_frames;
    let step = pos / period;
    let rem = pos % period;
    let n0 = hash_signed(seed, step, 0);
    let n1 = hash_signed(seed, (step + 1) % steps, 0);
    let t = rem as f32 / period as f32;
    let s = t * t * (3.0 - 2.0 * t);
    n0 * (1.0 - s) + n1 * s
}

// ---------------------------------------------------------------------------
// Film breath
// ---------------------------------------------------------------------------

/// Periodic exposure / contrast / color breathing ("Film Breath").
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FilmBreathParams {
    pub enabled: bool,
    /// Frames between new random knots.
    pub period: u32,
    /// Loop length in frames.
    pub length: u32,
    /// Exposure swing strength, 0..=100 (100 ≈ ±0.45 EV before overall impact).
    pub exposure: f32,
    /// Contrast swing strength, 0..=100 (100 ≈ ±30 % exponent before impact).
    pub contrast: f32,
    /// Color shift strength, 0..=100 (100 ≈ ±18 % relative channel gain before impact).
    pub color: f32,
    /// Overall strength, 0..=100.
    pub impact: f32,
}

impl Default for FilmBreathParams {
    fn default() -> Self {
        Self {
            enabled: false,
            period: 3,
            length: 24,
            exposure: 10.0,
            contrast: 10.0,
            color: 10.0,
            impact: 100.0,
        }
    }
}

/// Per-frame film-breath sample. Identity values: `exposure_scale = 1`,
/// `contrast_exponent = 1`, `color_gain = [1, 1, 1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilmBreathSample {
    pub active: bool,
    pub exposure_scale: f32,
    pub contrast_exponent: f32,
    pub color_gain: [f32; 3],
}

impl FilmBreathSample {
    pub const IDENTITY: Self = Self {
        active: false,
        exposure_scale: 1.0,
        contrast_exponent: 1.0,
        color_gain: [1.0, 1.0, 1.0],
    };

    pub fn is_identity(&self) -> bool {
        !self.active
            || ((self.exposure_scale - 1.0).abs() < 1e-6
                && (self.contrast_exponent - 1.0).abs() < 1e-6
                && self.color_gain.iter().all(|g| (g - 1.0).abs() < 1e-6))
    }
}

impl FilmBreathParams {
    pub fn sample(&self, base_seed: u64, frame: u64) -> FilmBreathSample {
        if !self.enabled {
            return FilmBreathSample::IDENTITY;
        }
        let impact = (self.impact / 100.0).clamp(0.0, 2.0);
        if impact <= 1e-6 {
            return FilmBreathSample::IDENTITY;
        }

        let exp_curve = periodic_hold_noise(
            derive_frame_seed(base_seed, 0, DOMAIN_BREATH_EXPOSURE),
            frame,
            self.period,
            self.length,
        );
        let con_curve = periodic_hold_noise(
            derive_frame_seed(base_seed, 0, DOMAIN_BREATH_CONTRAST),
            frame,
            self.period,
            self.length,
        );
        let exp_ev = exp_curve * (self.exposure.clamp(0.0, 100.0) / 100.0) * impact * 0.45;
        let contrast_exponent = (1.0
            + con_curve * (self.contrast.clamp(0.0, 100.0) / 100.0) * impact * 0.30)
            .clamp(0.2, 3.0);

        let color_amount = (self.color.clamp(0.0, 100.0) / 100.0) * impact * 0.18;
        let raw = [
            periodic_hold_noise(
                derive_frame_seed(base_seed, 0, DOMAIN_BREATH_COLOR),
                frame,
                self.period,
                self.length,
            ),
            periodic_hold_noise(
                derive_frame_seed(base_seed, 1, DOMAIN_BREATH_COLOR),
                frame,
                self.period,
                self.length,
            ),
            periodic_hold_noise(
                derive_frame_seed(base_seed, 2, DOMAIN_BREATH_COLOR),
                frame,
                self.period,
                self.length,
            ),
        ];
        let mean = (raw[0] + raw[1] + raw[2]) / 3.0;
        let color_gain = [
            (1.0 + color_amount * (raw[0] - mean)).clamp(0.05, 4.0),
            (1.0 + color_amount * (raw[1] - mean)).clamp(0.05, 4.0),
            (1.0 + color_amount * (raw[2] - mean)).clamp(0.05, 4.0),
        ];

        FilmBreathSample {
            active: true,
            exposure_scale: 2.0_f32.powf(exp_ev),
            contrast_exponent,
            color_gain,
        }
    }
}

/// Apply film breath in linear ITU-R BT.2020 space.
///
/// Exposure and color gains are linear multiplications. Contrast is a power
/// curve around 18 % linear grey (`0.18`), keeping black fixed and avoiding
/// hue shifts that would come from a per-channel contrast in display space.
pub fn apply_film_breath(img: &ImageBuf, sample: &FilmBreathSample) -> ImageBuf {
    if sample.is_identity() {
        return img.clone();
    }
    let mut out = ImageBuf::new(img.width, img.height);
    let exposure = sample.exposure_scale as f64;
    let contrast = sample.contrast_exponent as f64;
    let gains = [
        sample.color_gain[0] as f64,
        sample.color_gain[1] as f64,
        sample.color_gain[2] as f64,
    ];
    let do_contrast = (contrast - 1.0).abs() > 1e-6;
    const PIVOT: f64 = 0.18;

    out.data
        .par_chunks_mut(3)
        .zip(img.data.par_chunks_exact(3))
        .for_each(|(dst, src)| {
            for c in 0..3 {
                let mut v = to_f64(src[c]).max(0.0) * gains[c] * exposure;
                if do_contrast && v > 0.0 {
                    v = PIVOT * (v / PIVOT).powf(contrast);
                }
                dst[c] = from_f64(if v.is_finite() { v.max(0.0) } else { 0.0 });
            }
        });
    out
}

// ---------------------------------------------------------------------------
// Gate weave
// ---------------------------------------------------------------------------

/// Gate weave / frame unsteadiness.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GateWeaveParams {
    pub enabled: bool,
    /// Automatically add enough zoom so translation/rotation never exposes
    /// empty borders.
    pub auto_zoom: bool,
    pub period: u32,
    pub length: u32,
    /// Base zoom factor (>= 1.0; values below 1 are treated as 1).
    pub scale: f32,
    /// Static horizontal translation as a fraction of frame width.
    pub translate_x: f32,
    /// Static vertical translation as a fraction of frame height.
    pub translate_y: f32,
    /// Static rotation in degrees (positive rotates clockwise on screen).
    pub rotate_deg: f32,
    /// Dynamic horizontal translation curve strength, 0..=100
    /// (100 ≈ ±1 % of frame width before impact).
    pub translate_curve_x: f32,
    /// Dynamic vertical translation curve strength, 0..=100.
    pub translate_curve_y: f32,
    /// Dynamic rotation curve strength, 0..=100 (100 ≈ ±1.5° before impact).
    pub rotate_curve: f32,
    /// Overall strength, 0..=100.
    pub impact: f32,
}

impl Default for GateWeaveParams {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_zoom: true,
            period: 3,
            length: 24,
            scale: 1.0,
            translate_x: 0.0,
            translate_y: 0.0,
            rotate_deg: 0.0,
            translate_curve_x: 10.0,
            translate_curve_y: 10.0,
            rotate_curve: 5.0,
            impact: 100.0,
        }
    }
}

/// Per-frame geometric transform applied after rendering and before damage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateWeaveSample {
    pub active: bool,
    pub zoom: f32,
    /// Horizontal pixel shift; positive values shift the image right.
    pub shift_x_px: f32,
    /// Vertical pixel shift; positive values shift the image down.
    pub shift_y_px: f32,
    /// Rotation in radians; positive rotations appear clockwise on screen.
    pub angle_rad: f32,
}

impl GateWeaveSample {
    pub const IDENTITY: Self = Self {
        active: false,
        zoom: 1.0,
        shift_x_px: 0.0,
        shift_y_px: 0.0,
        angle_rad: 0.0,
    };

    pub fn is_identity(&self) -> bool {
        !self.active
            || ((self.zoom - 1.0).abs() < 1e-6
                && self.shift_x_px.abs() < 1e-5
                && self.shift_y_px.abs() < 1e-5
                && self.angle_rad.abs() < 1e-7)
    }
}

/// Zoom needed to keep every destination pixel inside the source under
/// translation and rotation.
fn safe_auto_zoom(
    width: f32,
    height: f32,
    shift_x_px: f32,
    shift_y_px: f32,
    angle_rad: f32,
) -> f32 {
    let cos_a = angle_rad.cos();
    let sin_a = angle_rad.sin();
    // Bilinear sampling requires pixel-center coordinates in [0, w-1] x
    // [0, h-1], so use half-extents of (w-1)/2 and (h-1)/2 rather than w/2.
    let ext_x = 0.5 * (width - 1.0).max(1.0);
    let ext_y = 0.5 * (height - 1.0).max(1.0);
    // After removing the destination-space shift, rotate every destination
    // corner back into source space (inverse of the forward transform).
    let mut need = 1.0_f32;
    for (cx, cy) in [
        (-ext_x, -ext_y),
        (ext_x, -ext_y),
        (-ext_x, ext_y),
        (ext_x, ext_y),
    ] {
        let dx = cx - shift_x_px;
        let dy = cy - shift_y_px;
        let src_x = cos_a * dx + sin_a * dy;
        let src_y = -sin_a * dx + cos_a * dy;
        need = need.max(src_x.abs() / ext_x).max(src_y.abs() / ext_y);
    }
    (need * 1.0001).min(12.0)
}

impl GateWeaveParams {
    pub fn sample(&self, base_seed: u64, frame: u64, width: u32, height: u32) -> GateWeaveSample {
        if !self.enabled || width == 0 || height == 0 {
            return GateWeaveSample::IDENTITY;
        }
        let impact = (self.impact / 100.0).clamp(0.0, 1.0);
        if impact <= 1e-6 {
            return GateWeaveSample::IDENTITY;
        }

        let nx = periodic_hold_noise(
            derive_frame_seed(base_seed, 0, DOMAIN_WEAVE_X),
            frame,
            self.period,
            self.length,
        );
        let ny = periodic_hold_noise(
            derive_frame_seed(base_seed, 0, DOMAIN_WEAVE_Y),
            frame,
            self.period,
            self.length,
        );
        let nr = periodic_hold_noise(
            derive_frame_seed(base_seed, 0, DOMAIN_WEAVE_R),
            frame,
            self.period,
            self.length,
        );

        let tx_norm = ((self.translate_x
            + nx * (self.translate_curve_x.clamp(0.0, 100.0) / 100.0) * 0.01)
            * impact)
            .clamp(-0.45, 0.45);
        let ty_norm = ((self.translate_y
            + ny * (self.translate_curve_y.clamp(0.0, 100.0) / 100.0) * 0.01)
            * impact)
            .clamp(-0.45, 0.45);
        let rotate_deg =
            (self.rotate_deg + nr * (self.rotate_curve.clamp(0.0, 100.0) / 100.0) * 1.5) * impact;
        let angle_rad = rotate_deg.to_radians();

        let w = width as f32;
        let h = height as f32;
        let shift_x_px = tx_norm * w;
        let shift_y_px = ty_norm * h;
        let base_zoom = 1.0 + (self.scale.max(1.0) - 1.0) * impact;
        let zoom = if self.auto_zoom {
            base_zoom.max(safe_auto_zoom(w, h, shift_x_px, shift_y_px, angle_rad))
        } else {
            base_zoom
        };

        let sample = GateWeaveSample {
            active: true,
            zoom,
            shift_x_px,
            shift_y_px,
            angle_rad,
        };
        if sample.is_identity() {
            GateWeaveSample::IDENTITY
        } else {
            sample
        }
    }
}

/// Inverse-mapped bilinear gate-weave warp in linear Rec.2020.
///
/// Pixels sampling outside the source are filled with black; enabling
/// `auto_zoom` prevents that for ordinary weave amplitudes.
pub fn apply_gate_weave(img: &ImageBuf, sample: &GateWeaveSample) -> ImageBuf {
    if sample.is_identity() || img.width == 0 || img.height == 0 {
        return img.clone();
    }
    let w = img.width;
    let h = img.height;
    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * 0.5;
    let cy = hf * 0.5;
    let cos_a = sample.angle_rad.cos();
    let sin_a = sample.angle_rad.sin();
    let inv_zoom = 1.0 / sample.zoom.max(1e-4);
    let shift_x = sample.shift_x_px;
    let shift_y = sample.shift_y_px;
    let max_x = (w - 1) as f32;
    let max_y = (h - 1) as f32;

    let mut out = ImageBuf::new(w, h);
    out.par_rows_mut().enumerate().for_each(|(y, row)| {
        let py = y as f32 + 0.5 - cy - shift_y;
        for x in 0..w {
            let px = x as f32 + 0.5 - cx - shift_x;
            // Inverse of forward transform: p_dst = R(theta) * zoom * p_src + shift.
            let sx = (cos_a * px + sin_a * py) * inv_zoom + cx - 0.5;
            let sy = (-sin_a * px + cos_a * py) * inv_zoom + cy - 0.5;

            let off = x as usize * 3;
            if sx < 0.0
                || sy < 0.0
                || sx > max_x
                || sy > max_y
                || !sx.is_finite()
                || !sy.is_finite()
            {
                row[off] = from_f64(0.0);
                row[off + 1] = from_f64(0.0);
                row[off + 2] = from_f64(0.0);
                continue;
            }
            let x0 = sx.floor() as u32;
            let y0 = sy.floor() as u32;
            let x1 = (x0 + 1).min(w - 1);
            let y1 = (y0 + 1).min(h - 1);
            let fx = (sx - x0 as f32) as f64;
            let fy = (sy - y0 as f32) as f64;

            let p00 = img.get(x0, y0);
            let p10 = img.get(x1, y0);
            let p01 = img.get(x0, y1);
            let p11 = img.get(x1, y1);
            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;
            for c in 0..3 {
                let val = to_f64(p00[c]) * w00
                    + to_f64(p10[c]) * w10
                    + to_f64(p01[c]) * w01
                    + to_f64(p11[c]) * w11;
                row[off + c] = from_f64(val);
            }
        }
    });
    out
}

// ---------------------------------------------------------------------------
// Film damage
// ---------------------------------------------------------------------------

/// One damage element (dust, hairs, scratches) inside [`FilmDamageParams`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DamageLayerParams {
    pub enabled: bool,
    /// Event amount, 0..=128 (Dehancer-compatible range).
    pub amount: f32,
    /// Layer opacity, 0..=100.
    pub opacity: f32,
    /// Relative size control, 0..=100 (currently mapped to scratch width).
    pub scale: f32,
    /// Reserved for future parity with Dehancer's size distribution control.
    pub size_balance: f32,
    /// Reserved for future parity with Dehancer's dark/bright mix control.
    pub negative_balance: f32,
    /// Color share, 0..=100.
    pub chromaticity: f32,
}

impl Default for DamageLayerParams {
    fn default() -> Self {
        Self {
            enabled: true,
            amount: 4.0,
            opacity: 100.0,
            scale: 50.0,
            size_balance: 50.0,
            negative_balance: 0.0,
            chromaticity: 100.0,
        }
    }
}

/// Transport-aware defect lifetimes: persistent film-strip scratches and
/// short-lived gate dust/hairs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TransportDefectParams {
    /// Use transport-aware lifetimes: scratches stay locked to a film position
    /// for `scratch_lifetime_frames` while gate dust/hairs use their own shorter
    /// `dust_lifetime_frames` schedule.
    pub enabled: bool,
    /// Frames a scratch event persists at its lateral position (default 48).
    pub scratch_lifetime_frames: u32,
    /// Frames gate-lodged dust/hair persist before swapping (default 2).
    pub dust_lifetime_frames: u32,
}

impl Default for TransportDefectParams {
    fn default() -> Self {
        Self {
            enabled: false,
            scratch_lifetime_frames: 48,
            dust_lifetime_frames: 2,
        }
    }
}

/// Animated film damage (dust, hairs, scratches) with Dehancer-style temporal
/// event controls. Rendering reuses Laterna Magica's deterministic physical
/// scratch/dust generator in `spektrafilm-studio`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FilmDamageParams {
    pub enabled: bool,
    /// Global opacity, 0..=100.
    pub opacity: f32,
    /// Global color share, 0..=100.
    pub chromaticity: f32,
    /// Global amount bias, -50..=50 (maps to a density multiplier around 1.0).
    pub total_amount: f32,
    /// Frames per damage event (swap interval).
    pub period: u32,
    /// Event loop length in frames.
    pub length: u32,
    pub period_jitter: bool,
    pub amount_jitter: bool,
    /// Keep a single damage pattern for the whole clip.
    pub freeze: bool,
    /// Defect brightness polarity (`Auto` = dark on slide/positive, bright on negative).
    #[serde(default)]
    pub polarity: DefectPolarity,
    /// Optional transport-aware layer lifetimes (opt-in; legacy schedule when disabled).
    pub transport: TransportDefectParams,
    pub dust: DamageLayerParams,
    pub hairs: DamageLayerParams,
    pub scratches: DamageLayerParams,
}

impl Default for FilmDamageParams {
    fn default() -> Self {
        Self {
            enabled: false,
            opacity: 100.0,
            chromaticity: 100.0,
            total_amount: 0.0,
            period: 1,
            length: 120,
            period_jitter: true,
            amount_jitter: true,
            freeze: true,
            polarity: DefectPolarity::Auto,
            transport: TransportDefectParams::default(),
            dust: DamageLayerParams {
                amount: 4.0,
                ..DamageLayerParams::default()
            },
            hairs: DamageLayerParams {
                amount: 4.0,
                ..DamageLayerParams::default()
            },
            scratches: DamageLayerParams {
                amount: 2.0,
                scale: 20.0,
                size_balance: 25.0,
                ..DamageLayerParams::default()
            },
        }
    }
}

/// Concrete damage event selected for one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilmDamageSample {
    pub event_index: u64,
    pub seed: u64,
    /// Deterministic amount multiplier (`amount_jitter`).
    pub amount_factor: f32,
}

/// Transport-aware damage samples: scratches persist on the film strip while
/// gate dust/hairs use an independent, typically shorter lifetime.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransportDefectSample {
    pub scratch: Option<FilmDamageSample>,
    pub dust: Option<FilmDamageSample>,
}

impl DamageLayerParams {
    fn effective(&self) -> bool {
        self.enabled && self.amount > 0.0 && self.opacity > 0.0
    }
}

fn damage_event_start(cand: u64, period: u64, base_seed: u64) -> i64 {
    let jitter = (hash_signed(
        derive_frame_seed(base_seed, 0, DOMAIN_DAMAGE_JITTER),
        cand,
        0,
    ) * 0.4
        * period as f32)
        .round() as i64;
    (cand.saturating_mul(period) as i64) + jitter
}

impl FilmDamageParams {
    pub fn is_effective(&self) -> bool {
        if !self.enabled || self.opacity <= 0.0 {
            return false;
        }
        let total = (1.0 + self.total_amount.clamp(-50.0, 50.0) / 100.0).clamp(0.0, 2.0);
        total > 1e-6
            && (self.dust.effective() || self.hairs.effective() || self.scratches.effective())
    }

    /// Select the damage event for `frame`. Returns `None` if no layer can
    /// produce a visible defect.
    pub fn sample(&self, base_seed: u64, frame: u64) -> Option<FilmDamageSample> {
        if !self.is_effective() {
            return None;
        }
        let period = self.period.max(1) as u64;
        let length = (self.length as u64).max(period);
        let steps = (length / period).max(1);

        let event_raw = if self.freeze {
            0
        } else if self.period_jitter {
            let nominal = frame / period;
            let lo = nominal.saturating_sub(2);
            let mut current = lo;
            for cand in lo..=nominal + 1 {
                let start = damage_event_start(cand, period, base_seed).max(0) as u64;
                if start <= frame {
                    current = cand;
                }
            }
            current % steps
        } else {
            (frame / period) % steps
        };

        let event_seed = derive_frame_seed(base_seed, event_raw, DOMAIN_DAMAGE_EVENT);
        let amount_factor = if self.amount_jitter && !self.freeze {
            0.5 + 0.9 * hash_unit(event_seed, 0, DOMAIN_DAMAGE_AMOUNT)
        } else {
            1.0
        };
        Some(FilmDamageSample {
            event_index: event_raw,
            seed: event_seed,
            amount_factor,
        })
    }

    /// Transport-aware defect sample. Returns `None` when transport mode is
    /// disabled or no layer is visible. Scratches and dust/hairs are scheduled
    /// independently so scratches stay at a fixed film position for many frames
    /// while transient dust/hairs can swap much faster.
    pub fn transport_sample(&self, base_seed: u64, frame: u64) -> Option<TransportDefectSample> {
        if !self.transport.enabled || !self.is_effective() {
            return None;
        }
        let global_opacity = (self.opacity / 100.0).clamp(0.0, 1.0);
        let total_factor = (1.0 + self.total_amount.clamp(-50.0, 50.0) / 100.0).clamp(0.0, 2.0);
        if global_opacity * total_factor <= 1e-6 {
            return None;
        }
        let has_scratches = self.scratches.effective();
        let has_dust = self.dust.effective() || self.hairs.effective();
        if !has_scratches && !has_dust {
            return None;
        }
        let make_sample = |lifetime: u32, domain: u64| -> FilmDamageSample {
            let lifetime = lifetime.max(1) as u64;
            let event_index = if self.freeze { 0 } else { frame / lifetime };
            let seed = derive_frame_seed(base_seed, event_index, domain);
            let amount_factor = if self.amount_jitter && !self.freeze {
                0.5 + 0.9 * hash_unit(seed, 0, DOMAIN_DAMAGE_AMOUNT)
            } else {
                1.0
            };
            FilmDamageSample {
                event_index,
                seed,
                amount_factor,
            }
        };
        Some(TransportDefectSample {
            scratch: has_scratches.then(|| {
                make_sample(
                    self.transport.scratch_lifetime_frames,
                    DOMAIN_TRANSPORT_SCRATCH,
                )
            }),
            dust: has_dust.then(|| {
                make_sample(
                    self.transport.dust_lifetime_frames,
                    DOMAIN_TRANSPORT_DUST,
                )
            }),
        })
    }

    /// Map the Dehancer-style controls to Laterna Magica's deterministic
    /// procedural defect parameters. Layer densities are normalized by 16
    /// (dust/hairs) and 8 (scratches) and clamped to 0..=1.
    pub fn to_scratch_params(&self, sample: &FilmDamageSample) -> ScratchDustParams {
        let global_opacity = (self.opacity / 100.0).clamp(0.0, 1.0);
        let total_factor = (1.0 + self.total_amount.clamp(-50.0, 50.0) / 100.0).clamp(0.0, 2.0);
        let global = (global_opacity * total_factor * sample.amount_factor).clamp(0.0, 2.0);

        let layer_density = |layer: &DamageLayerParams, divisor: f32| -> f32 {
            if !layer.effective() {
                0.0
            } else {
                ((layer.amount / divisor).clamp(0.0, 1.0) * (layer.opacity / 100.0).clamp(0.0, 1.0))
                    .clamp(0.0, 1.0)
            }
        };
        let dust = (layer_density(&self.dust, 16.0) * global).clamp(0.0, 1.0);
        let hairs = (layer_density(&self.hairs, 16.0) * global).clamp(0.0, 1.0);
        let scratch_density = (layer_density(&self.scratches, 8.0) * global).clamp(0.0, 1.0);
        let scratch_intensity = if self.scratches.effective() {
            (0.55 * (self.scratches.opacity / 100.0).clamp(0.0, 1.0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let scratch_width = if self.scratches.effective() {
            (0.35 + (self.scratches.scale.clamp(0.0, 100.0) / 100.0) * 2.0).clamp(0.25, 2.5)
        } else {
            1.0
        };
        let global_color = (self.chromaticity.clamp(0.0, 100.0) / 100.0)
            * (self.scratches.chromaticity.clamp(0.0, 100.0) / 100.0);
        let active = scratch_density > 1e-4 || dust > 1e-4 || hairs > 1e-4;

        ScratchDustParams {
            active,
            preset_id: "video_film_damage".to_string(),
            polarity: self.polarity,
            scratch_density,
            scratch_intensity,
            scratch_width,
            emulsion_color_scratches: global_color.clamp(0.0, 1.0),
            dust_density: dust,
            hair_fibers: hairs,
            seed: sample.seed,
            auto_randomize_seed: false,
        }
    }

    /// Render the selected damage event over a linear Rec.2020 frame.
    pub fn apply(
        &self,
        img: &ImageBuf,
        sample: &FilmDamageSample,
        coord: FullFrameCoord,
    ) -> ImageBuf {
        self.apply_with_film_info(img, sample, false, false, coord)
    }

    /// Render the selected damage event over a linear Rec.2020 frame using the
    /// active film stock's positive/B&W traits (keeps B&W films strictly monochrome
    /// and resolves `DefectPolarity::Auto` physically).
    pub fn apply_with_film_info(
        &self,
        img: &ImageBuf,
        sample: &FilmDamageSample,
        film_is_positive: bool,
        film_is_bw: bool,
        coord: FullFrameCoord,
    ) -> ImageBuf {
        let params = self.to_scratch_params(sample);
        if !params.active {
            return img.clone();
        }
        spektrafilm_studio::analog_defects::apply_scratches_and_dust(
            img,
            &params,
            film_is_positive,
            film_is_bw,
            coord,
        )
    }

    /// Render transport-aware damage: persistent scratches first, then the
    /// independently scheduled dust/hair layer.
    pub fn apply_transport(
        &self,
        img: &ImageBuf,
        sample: &TransportDefectSample,
        coord: FullFrameCoord,
    ) -> ImageBuf {
        self.apply_transport_with_film_info(img, sample, false, false, coord)
    }

    /// Render transport-aware damage using the active film stock's positive/B&W traits.
    pub fn apply_transport_with_film_info(
        &self,
        img: &ImageBuf,
        sample: &TransportDefectSample,
        film_is_positive: bool,
        film_is_bw: bool,
        coord: FullFrameCoord,
    ) -> ImageBuf {
        let mut out = img.clone();
        if let Some(scratch) = &sample.scratch {
            let mut params = self.to_scratch_params(scratch);
            params.dust_density = 0.0;
            params.hair_fibers = 0.0;
            params.active = params.scratch_density > 1e-4;
            if params.active {
                out = spektrafilm_studio::analog_defects::apply_scratches_and_dust(
                    &out,
                    &params,
                    film_is_positive,
                    film_is_bw,
                    coord,
                );
            }
        }
        if let Some(dust) = &sample.dust {
            let mut params = self.to_scratch_params(dust);
            params.scratch_density = 0.0;
            params.scratch_intensity = 0.0;
            params.active = params.dust_density > 1e-4 || params.hair_fibers > 1e-4;
            if params.active {
                out = spektrafilm_studio::analog_defects::apply_scratches_and_dust(
                    &out,
                    &params,
                    film_is_positive,
                    film_is_bw,
                    coord,
                );
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Combined temporal parameters
// ---------------------------------------------------------------------------

/// All video-specific temporal controls. Static look/LUT/film settings stay
/// in the existing [`StudioRecipe`] and are reused per frame.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TemporalParams {
    /// Master seed for all temporal domains and animated grain.
    pub seed: u64,
    /// Advance the physical spectral grain seed once per frame (or per
    /// `grain_hold_frames`). Only has an effect when the recipe's grain is
    /// active. Defaults to on for filmic video grain.
    pub animate_grain: bool,
    /// Number of consecutive frames sharing one grain seed.
    pub grain_hold_frames: u32,
    /// Opt-in film-shutter exposure integration across neighbouring source frames.
    pub film_shutter: ShutterParams,
    /// Opt-in analog electronic video emulation (NTSC/VHS tape + CRT display).
    pub analog_video: AnalogVideoParams,
    pub film_breath: FilmBreathParams,
    pub gate_weave: GateWeaveParams,
    pub film_damage: FilmDamageParams,
}

impl Default for TemporalParams {
    fn default() -> Self {
        Self {
            seed: 0x4C41_5445_524E_4101,
            animate_grain: true,
            grain_hold_frames: 1,
            film_shutter: ShutterParams::default(),
            analog_video: AnalogVideoParams::default(),
            film_breath: FilmBreathParams::default(),
            gate_weave: GateWeaveParams::default(),
            film_damage: FilmDamageParams::default(),
        }
    }
}

/// Samples for one rendered frame.
#[derive(Debug, Clone, Copy)]
pub struct FrameMotion {
    pub breath: FilmBreathSample,
    pub weave: GateWeaveSample,
    pub damage: Option<FilmDamageSample>,
    pub transport: Option<TransportDefectSample>,
}

impl TemporalParams {
    /// Derivative recipe for one frame: advances the grain seed, evaluates
    /// dynamic pre-film light leaks for the frame timestamp, and when animated
    /// Film Damage is enabled, disables the recipe's static photo scratches so
    /// they are not drawn twice.
    pub fn prepare_recipe(&self, base: &StudioRecipe, frame: FrameTime) -> StudioRecipe {
        let mut recipe = base.clone();
        if self.animate_grain {
            let hold = self.grain_hold_frames.max(1) as u64;
            let key = frame.source_index / hold;
            recipe.runtime.film_render.grain.seed =
                derive_frame_seed(self.seed, key, DOMAIN_GRAIN_SEED) as u32;
        }
        if recipe.analog_defects.light_leaks.active
            && recipe.analog_defects.light_leaks.motion_mode != LightLeakMotionMode::Static
        {
            let time_secs = frame.source_index as f64 / frame.fps.max(1.0);
            recipe.analog_defects.light_leaks =
                evaluate_light_leak_at_time(&recipe.analog_defects.light_leaks, time_secs);
        }
        if self.film_damage.is_effective() {
            recipe.analog_defects.scratches.active = false;
        }
        recipe
    }

    /// Evaluate temporal curves with real frame dimensions (needed for gate
    /// weave pixel shift and auto-zoom).
    pub fn evaluate_for_size(&self, frame: FrameTime, width: u32, height: u32) -> FrameMotion {
        let frame_index = frame.source_index;
        FrameMotion {
            breath: self.film_breath.sample(self.seed, frame_index),
            weave: self
                .gate_weave
                .sample(self.seed, frame_index, width, height),
            damage: self.film_damage.sample(self.seed, frame_index),
            transport: self.film_damage.transport_sample(self.seed, frame_index),
        }
    }
}

impl FrameMotion {
    /// Apply all post-render temporal effects in a fixed, documented order:
    /// film breath → gate weave → film damage.
    pub fn apply(
        &self,
        img: &ImageBuf,
        params: &TemporalParams,
        coord: FullFrameCoord,
    ) -> ImageBuf {
        self.apply_with_film_info(img, params, false, false, coord)
    }

    /// Apply all post-render temporal effects honoring the active film stock's
    /// positive/B&W traits (suppressing RGB color tint in Film Breath and
    /// colorful scratches in Film Damage on monochrome films).
    pub fn apply_with_film_info(
        &self,
        img: &ImageBuf,
        params: &TemporalParams,
        film_is_positive: bool,
        film_is_bw: bool,
        coord: FullFrameCoord,
    ) -> ImageBuf {
        let mut out = img.clone();
        if params.film_breath.enabled && !self.breath.is_identity() {
            if film_is_bw {
                let mut mono_breath = self.breath;
                mono_breath.color_gain = [1.0, 1.0, 1.0];
                if !mono_breath.is_identity() {
                    out = apply_film_breath(&out, &mono_breath);
                }
            } else {
                out = apply_film_breath(&out, &self.breath);
            }
        }
        if params.gate_weave.enabled && !self.weave.is_identity() {
            out = apply_gate_weave(&out, &self.weave);
        }
        if params.film_damage.enabled {
            if let Some(transport) = &self.transport {
                out = params.film_damage.apply_transport_with_film_info(
                    &out,
                    transport,
                    film_is_positive,
                    film_is_bw,
                    coord,
                );
            } else if let Some(damage) = &self.damage {
                out = params.film_damage.apply_with_film_info(
                    &out,
                    damage,
                    film_is_positive,
                    film_is_bw,
                    coord,
                );
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spektrafilm_math::precision::to_f64;

    fn pattern_image(w: u32, h: u32) -> ImageBuf {
        let mut img = ImageBuf::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.set(
                    x,
                    y,
                    [
                        from_f64(0.10 + 0.4 * (x as f64 / w.max(1) as f64)),
                        from_f64(0.20 + 0.3 * (y as f64 / h.max(1) as f64)),
                        from_f64(0.25),
                    ],
                );
            }
        }
        img
    }

    fn frame(index: u64) -> FrameTime {
        FrameTime {
            output_index: index,
            source_index: index,
            fps: 24.0,
        }
    }

    #[test]
    fn disabled_temporal_effects_are_exact_identity() {
        let params = TemporalParams::default();
        let img = pattern_image(32, 24);
        let motion = params.evaluate_for_size(frame(7), 32, 24);
        assert!(motion.breath.is_identity());
        assert!(motion.weave.is_identity());
        assert!(motion.damage.is_none());
        let out = motion.apply(&img, &params, FullFrameCoord::full(32, 24));
        for (a, b) in img.data.iter().zip(out.data.iter()) {
            assert_eq!(*a, *b);
        }
    }

    #[test]
    fn film_breath_is_periodic_deterministic_and_changes_pixels() {
        let params = FilmBreathParams {
            enabled: true,
            period: 3,
            length: 24,
            exposure: 60.0,
            contrast: 40.0,
            color: 80.0,
            impact: 100.0,
        };
        let a = params.sample(1234, 2);
        let b = params.sample(1234, 2 + 24);
        assert_eq!(a, b);
        let c = params.sample(1234, 4);
        assert_ne!(a, c);
        assert!(a.active && !a.is_identity());
        let img = pattern_image(24, 16);
        let out = apply_film_breath(&img, &a);
        let mut diff = 0.0;
        for (x, y) in img.data.iter().zip(out.data.iter()) {
            diff += (to_f64(*x) - to_f64(*y)).abs();
        }
        assert!(diff > 1e-3, "film breath should alter the image");
    }

    #[test]
    fn gate_weave_translation_matches_integer_pixel_shift() {
        let w = 32u32;
        let h = 24u32;
        let img = pattern_image(w, h);
        let params = GateWeaveParams {
            enabled: true,
            auto_zoom: false,
            period: 3,
            length: 24,
            scale: 1.0,
            translate_x: 1.0 / w as f32,
            translate_y: 0.0,
            rotate_deg: 0.0,
            translate_curve_x: 0.0,
            translate_curve_y: 0.0,
            rotate_curve: 0.0,
            impact: 100.0,
        };
        let sample = params.sample(42, 0, w, h);
        assert!((sample.shift_x_px - 1.0).abs() < 1e-5);
        assert!((sample.zoom - 1.0).abs() < 1e-6);
        let out = apply_gate_weave(&img, &sample);
        for y in 0..h {
            for x in 1..w {
                assert_eq!(out.get(x, y), img.get(x - 1, y), "pixel ({x},{y})");
            }
            assert_eq!(out.get(0, y), [from_f64(0.0); 3]);
        }
    }

    #[test]
    fn gate_weave_auto_zoom_keeps_corners_covered() {
        let w = 64u32;
        let h = 36u32;
        let mut img = ImageBuf::new(w, h);
        for px in img.data.chunks_exact_mut(3) {
            px[0] = from_f64(0.5);
            px[1] = from_f64(0.5);
            px[2] = from_f64(0.5);
        }
        let params = GateWeaveParams {
            enabled: true,
            auto_zoom: true,
            period: 2,
            length: 24,
            scale: 1.0,
            translate_x: 0.0,
            translate_y: 0.0,
            rotate_deg: 2.0,
            translate_curve_x: 80.0,
            translate_curve_y: 80.0,
            rotate_curve: 80.0,
            impact: 100.0,
        };
        for f in 0..10 {
            let sample = params.sample(7, f, w, h);
            assert!(sample.active);
            assert!(sample.zoom >= 1.0);
            let out = apply_gate_weave(&img, &sample);
            for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
                let px = out.get(x, y);
                assert!(
                    to_f64(px[0]) > 0.2 && to_f64(px[1]) > 0.2 && to_f64(px[2]) > 0.2,
                    "corner ({x},{y}) became black at frame {f}: {:?}",
                    px
                );
            }
        }
    }

    #[test]
    fn film_damage_freeze_and_animation_are_deterministic() {
        let mut params = FilmDamageParams {
            enabled: true,
            period: 1,
            length: 16,
            freeze: false,
            ..FilmDamageParams::default()
        };
        let a0 = params.sample(99, 0).unwrap();
        let a16 = params.sample(99, 16).unwrap();
        assert_eq!(a0, a16, "event loop should repeat after `length` frames");
        assert_ne!(a0.seed, params.sample(99, 1).unwrap().seed);

        params.freeze = true;
        let f0 = params.sample(99, 0).unwrap();
        let f5 = params.sample(99, 5).unwrap();
        assert_eq!(f0, f5);
    }

    #[test]
    fn film_damage_changes_pixels_and_prepare_disables_static_scratches() {
        let w = 96u32;
        let h = 64u32;
        let img = pattern_image(w, h);
        let params = FilmDamageParams {
            enabled: true,
            opacity: 100.0,
            total_amount: 0.0,
            period: 1,
            length: 24,
            freeze: true,
            dust: DamageLayerParams {
                enabled: true,
                amount: 64.0,
                opacity: 100.0,
                ..DamageLayerParams::default()
            },
            hairs: DamageLayerParams {
                enabled: true,
                amount: 64.0,
                opacity: 100.0,
                ..DamageLayerParams::default()
            },
            scratches: DamageLayerParams {
                enabled: true,
                amount: 64.0,
                opacity: 100.0,
                scale: 60.0,
                ..DamageLayerParams::default()
            },
            ..FilmDamageParams::default()
        };
        let sample = params.sample(555, 0).unwrap();
        let sp = params.to_scratch_params(&sample);
        assert!(sp.active);
        let out = params.apply(&img, &sample, FullFrameCoord::full(w, h));
        let diff: f64 = img
            .data
            .iter()
            .zip(out.data.iter())
            .map(|(a, b)| (to_f64(*a) - to_f64(*b)).abs())
            .sum();
        assert!(diff > 1e-2, "film damage should visibly alter the frame");

        let mut base = StudioRecipe::default();
        base.analog_defects.scratches.active = true;
        base.runtime.film_render.grain.seed = 0;
        let temporal = TemporalParams {
            seed: 0xAABB,
            film_damage: params,
            ..TemporalParams::default()
        };
        let r0 = temporal.prepare_recipe(&base, frame(0));
        let r1 = temporal.prepare_recipe(&base, frame(1));
        assert!(!r0.analog_defects.scratches.active);
        assert_ne!(
            r0.runtime.film_render.grain.seed,
            r1.runtime.film_render.grain.seed
        );
        assert_eq!(
            r0.runtime.film_render.grain.seed,
            r0.runtime.film_render.grain.seed
        );
    }

    #[test]
    fn grain_seed_holds_for_configured_frames_and_can_be_disabled() {
        let base = StudioRecipe::default();
        let mut temporal = TemporalParams {
            seed: 5,
            animate_grain: true,
            grain_hold_frames: 2,
            ..TemporalParams::default()
        };
        let a = temporal
            .prepare_recipe(&base, frame(0))
            .runtime
            .film_render
            .grain
            .seed;
        let b = temporal
            .prepare_recipe(&base, frame(1))
            .runtime
            .film_render
            .grain
            .seed;
        let c = temporal
            .prepare_recipe(&base, frame(2))
            .runtime
            .film_render
            .grain
            .seed;
        assert_eq!(a, b);
        assert_ne!(b, c);

        temporal.animate_grain = false;
        let mut manual = base.clone();
        manual.runtime.film_render.grain.seed = 123;
        let kept = temporal.prepare_recipe(&manual, frame(9));
        assert_eq!(kept.runtime.film_render.grain.seed, 123);
    }

    #[test]
    fn grain_seed_follows_source_film_index_not_timeline_or_clock() {
        let base = StudioRecipe::default();
        let temporal = TemporalParams {
            seed: 987,
            animate_grain: true,
            grain_hold_frames: 1,
            ..TemporalParams::default()
        };
        let a = temporal.prepare_recipe(
            &base,
            FrameTime {
                output_index: 0,
                source_index: 100,
                fps: 24.0,
            },
        );
        let b = temporal.prepare_recipe(
            &base,
            FrameTime {
                output_index: 50,
                source_index: 100,
                fps: 60.0,
            },
        );
        let c = temporal.prepare_recipe(
            &base,
            FrameTime {
                output_index: 0,
                source_index: 101,
                fps: 24.0,
            },
        );
        assert_eq!(
            a.runtime.film_render.grain.seed,
            b.runtime.film_render.grain.seed,
            "same source film frame must carry the same grain realization"
        );
        assert_ne!(
            a.runtime.film_render.grain.seed,
            c.runtime.film_render.grain.seed,
            "next source film frame must get a fresh grain realization"
        );
    }

    #[test]
    fn transport_defects_hold_scratches_and_swap_dust_independently() {
        let params = FilmDamageParams {
            enabled: true,
            opacity: 100.0,
            chromaticity: 100.0,
            total_amount: 0.0,
            period: 1,
            length: 24,
            period_jitter: false,
            amount_jitter: false,
            freeze: false,
            polarity: DefectPolarity::Auto,
            transport: TransportDefectParams {
                enabled: true,
                scratch_lifetime_frames: 4,
                dust_lifetime_frames: 2,
            },
            dust: DamageLayerParams {
                enabled: true,
                amount: 64.0,
                opacity: 100.0,
                ..DamageLayerParams::default()
            },
            hairs: DamageLayerParams {
                enabled: false,
                amount: 0.0,
                ..DamageLayerParams::default()
            },
            scratches: DamageLayerParams {
                enabled: true,
                amount: 64.0,
                opacity: 100.0,
                scale: 60.0,
                ..DamageLayerParams::default()
            },
        };
        let s0 = params.transport_sample(42, 0).unwrap();
        let s1 = params.transport_sample(42, 1).unwrap();
        let s2 = params.transport_sample(42, 2).unwrap();
        let s3 = params.transport_sample(42, 3).unwrap();
        let s4 = params.transport_sample(42, 4).unwrap();

        assert_eq!(s0.scratch.unwrap().seed, s3.scratch.unwrap().seed);
        assert_ne!(s3.scratch.unwrap().seed, s4.scratch.unwrap().seed);
        assert_eq!(s0.dust.unwrap().seed, s1.dust.unwrap().seed);
        assert_ne!(s0.dust.unwrap().seed, s2.dust.unwrap().seed);

        // Legacy schedule stays untouched when transport mode is off.
        let legacy = FilmDamageParams {
            transport: TransportDefectParams::default(),
            ..params.clone()
        };
        assert!(legacy.transport_sample(42, 0).is_none());
        assert!(legacy.sample(42, 0).is_some());
    }

    #[test]
    fn transport_scratches_persist_visually_and_change_after_lifetime() {
        let params = FilmDamageParams {
            enabled: true,
            opacity: 100.0,
            chromaticity: 100.0,
            total_amount: 0.0,
            period: 1,
            length: 24,
            period_jitter: false,
            amount_jitter: false,
            freeze: false,
            polarity: DefectPolarity::Auto,
            transport: TransportDefectParams {
                enabled: true,
                scratch_lifetime_frames: 4,
                dust_lifetime_frames: 1,
            },
            dust: DamageLayerParams {
                enabled: false,
                amount: 0.0,
                ..DamageLayerParams::default()
            },
            hairs: DamageLayerParams {
                enabled: false,
                amount: 0.0,
                ..DamageLayerParams::default()
            },
            scratches: DamageLayerParams {
                enabled: true,
                amount: 64.0,
                opacity: 100.0,
                scale: 60.0,
                ..DamageLayerParams::default()
            },
        };
        let img = pattern_image(96, 64);
        let coord = FullFrameCoord::full(96, 64);
        let s0 = params.transport_sample(77, 0).unwrap();
        let s3 = params.transport_sample(77, 3).unwrap();
        let s4 = params.transport_sample(77, 4).unwrap();
        let out0 = params.apply_transport(&img, &s0, coord);
        let out3 = params.apply_transport(&img, &s3, coord);
        let out4 = params.apply_transport(&img, &s4, coord);
        let diff = |a: &ImageBuf, b: &ImageBuf| -> f64 {
            a.data
                .iter()
                .zip(b.data.iter())
                .map(|(x, y)| (to_f64(*x) - to_f64(*y)).abs())
                .sum()
        };
        assert!(diff(&img, &out0) > 1e-2, "persistent scratches must render");
        assert_eq!(diff(&out0, &out3), 0.0, "same scratch event must persist");
        assert!(diff(&out0, &out4) > 1e-2, "new event after lifetime must change");
    }

    #[test]
    fn film_damage_bw_mode_is_strictly_monochrome() {
        let mut img = ImageBuf::new(96, 64);
        for px in img.data.chunks_exact_mut(3) {
            px[0] = from_f64(0.35);
            px[1] = from_f64(0.35);
            px[2] = from_f64(0.35);
        }
        let coord = FullFrameCoord::full(96, 64);
        for polarity in [
            DefectPolarity::Auto,
            DefectPolarity::Bright,
            DefectPolarity::Dark,
            DefectPolarity::Mixed,
        ] {
            let params = FilmDamageParams {
                enabled: true,
                opacity: 100.0,
                chromaticity: 100.0,
                total_amount: 40.0,
                freeze: true,
                polarity,
                dust: DamageLayerParams {
                    enabled: true,
                    amount: 64.0,
                    opacity: 100.0,
                    ..DamageLayerParams::default()
                },
                hairs: DamageLayerParams {
                    enabled: true,
                    amount: 64.0,
                    opacity: 100.0,
                    ..DamageLayerParams::default()
                },
                scratches: DamageLayerParams {
                    enabled: true,
                    amount: 64.0,
                    opacity: 100.0,
                    chromaticity: 100.0,
                    scale: 60.0,
                    ..DamageLayerParams::default()
                },
                ..FilmDamageParams::default()
            };
            let sample = params.sample(4242, 0).unwrap();
            let out = params.apply_with_film_info(&img, &sample, false, true, coord);
            for px in out.data.chunks_exact(3) {
                let r = to_f64(px[0]);
                let g = to_f64(px[1]);
                let b = to_f64(px[2]);
                assert!(
                    (r - g).abs() < 1e-5 && (g - b).abs() < 1e-5,
                    "B&W damage polarity {polarity:?} introduced color: ({r}, {g}, {b})"
                );
            }
        }
    }

    #[test]
    fn film_damage_polarity_bright_vs_dark() {
        let mut img = ImageBuf::new(96, 64);
        for px in img.data.chunks_exact_mut(3) {
            px[0] = from_f64(0.35);
            px[1] = from_f64(0.35);
            px[2] = from_f64(0.35);
        }
        let coord = FullFrameCoord::full(96, 64);
        let mk = |polarity| FilmDamageParams {
            enabled: true,
            opacity: 100.0,
            chromaticity: 0.0,
            total_amount: 40.0,
            freeze: true,
            polarity,
            dust: DamageLayerParams {
                enabled: true,
                amount: 64.0,
                opacity: 100.0,
                ..DamageLayerParams::default()
            },
            scratches: DamageLayerParams {
                enabled: true,
                amount: 64.0,
                opacity: 100.0,
                chromaticity: 0.0,
                scale: 60.0,
                ..DamageLayerParams::default()
            },
            ..FilmDamageParams::default()
        };
        let bright_p = mk(DefectPolarity::Bright);
        let dark_p = mk(DefectPolarity::Dark);
        let auto_p = mk(DefectPolarity::Auto);
        let s = bright_p.sample(7, 0).unwrap();

        let bright = bright_p.apply_with_film_info(&img, &s, false, true, coord);
        let dark = dark_p.apply_with_film_info(&img, &s, false, true, coord);
        let auto_neg = auto_p.apply_with_film_info(&img, &s, false, true, coord);
        let auto_pos = auto_p.apply_with_film_info(&img, &s, true, true, coord);

        let max_px = |b: &ImageBuf| b.data.iter().map(|v| to_f64(*v)).fold(0.0_f64, f64::max);
        let min_px = |b: &ImageBuf| b.data.iter().map(|v| to_f64(*v)).fold(1.0_f64, f64::min);
        assert!(max_px(&bright) > 0.5 && min_px(&bright) >= 0.349);
        assert!(min_px(&dark) < 0.2 && max_px(&dark) <= 0.351);
        assert_eq!(auto_neg.data, bright.data);
        assert_eq!(auto_pos.data, dark.data);
    }

    #[test]
    fn film_breath_bw_mode_suppresses_color_tint() {
        let mut img = ImageBuf::new(24, 16);
        for px in img.data.chunks_exact_mut(3) {
            px[0] = from_f64(0.30);
            px[1] = from_f64(0.30);
            px[2] = from_f64(0.30);
        }
        let params = TemporalParams {
            seed: 901,
            film_breath: FilmBreathParams {
                enabled: true,
                period: 2,
                length: 24,
                exposure: 50.0,
                contrast: 40.0,
                color: 100.0,
                impact: 100.0,
            },
            ..TemporalParams::default()
        };
        let motion = params.evaluate_for_size(frame(3), 24, 16);
        let out = motion.apply_with_film_info(
            &img,
            &params,
            false,
            true,
            FullFrameCoord::full(24, 16),
        );
        let mut diff = 0.0;
        for (a, b) in img.data.iter().zip(out.data.iter()) {
            diff += (to_f64(*a) - to_f64(*b)).abs();
        }
        assert!(diff > 1e-3, "B&W breath should still modulate exposure/contrast");
        for px in out.data.chunks_exact(3) {
            let r = to_f64(px[0]);
            let g = to_f64(px[1]);
            let b = to_f64(px[2]);
            assert!(
                (r - g).abs() < 1e-5 && (g - b).abs() < 1e-5,
                "B&W breath introduced RGB color cast: ({r}, {g}, {b})"
            );
        }
    }

    #[test]
    fn prepare_recipe_animates_dynamic_light_leaks_per_frame() {
        let mut base = StudioRecipe::default();
        base.analog_defects.light_leaks.active = true;
        base.analog_defects.light_leaks.motion_mode = LightLeakMotionMode::FilmBurnFlash;
        base.analog_defects.light_leaks.motion_speed = 1.3;
        base.analog_defects.light_leaks.motion_amount = 0.9;
        let temporal = TemporalParams::default();
        let r0 = temporal.prepare_recipe(&base, frame(0));
        let r12 = temporal.prepare_recipe(&base, frame(12));
        assert_ne!(
            r0.analog_defects.light_leaks.drift_offset,
            r12.analog_defects.light_leaks.drift_offset
        );
        assert_eq!(
            r0.analog_defects.light_leaks.motion_mode,
            LightLeakMotionMode::Static
        );
    }
}
