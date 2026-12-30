//! Physical VHS simulation backend built on `vhsphys-core`.
//!
//! `vhsphys-core` models the signal path (raster, FM tape recording, head/tape
//! spacing, deck electronics, CRT decoding) at the active-picture resolution
//! of a television standard (754×480 for 525-line NTSC/PAL-60, 740×576 for
//! 625-line PAL). Its `Session` is a streaming processor with a three-frame
//! lookahead: frames are pushed in timeline order, and output frames become
//! available once enough lookahead exists (or after `finish()`).
//!
//! This module wraps the two compile-time engines behind one small type,
//! converts between Laterna Magica's linear Rec.2020 `ImageBuf` frames and the
//! RGB8 active-picture frames expected by `vhsphys-core`, and resamples
//! between the active raster and the video render dimensions with a separable
//! Catmull-Rom filter.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spektrafilm_math::colorspace::{
    REC2020_TO_XYZ_F64, SRGB_TO_XYZ_F64, XYZ_TO_REC2020_F64, XYZ_TO_SRGB_F64, convert_rgb_linear,
    srgb_decode_f64, srgb_encode_f64,
};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use vhsphys_core::frame::Frame;
pub use vhsphys_core::tube::TubeKind;

/// Condition preset from `vhs-phys` (physical wear/damage presets and
/// single-fault / outside-world presets).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum VhsPhysPreset {
    Pristine,
    Good,
    #[default]
    Worn,
    Bad,
    Ruined,
    DryCaps,
    DirtyHeads,
    Mistracked,
    Stretched,
    HumidAttic,
    PhoneBuzz,
    HamRadio,
    AmStation,
    GroundLoop,
    MagnetScreen,
    MagnetHead,
    Dimmer,
}

impl VhsPhysPreset {
    pub const ALL: &'static [VhsPhysPreset] = &[
        Self::Pristine,
        Self::Good,
        Self::Worn,
        Self::Bad,
        Self::Ruined,
        Self::DryCaps,
        Self::DirtyHeads,
        Self::Mistracked,
        Self::Stretched,
        Self::HumidAttic,
        Self::PhoneBuzz,
        Self::HamRadio,
        Self::AmStation,
        Self::GroundLoop,
        Self::MagnetScreen,
        Self::MagnetHead,
        Self::Dimmer,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pristine => "pristine",
            Self::Good => "good",
            Self::Worn => "worn",
            Self::Bad => "bad",
            Self::Ruined => "ruined",
            Self::DryCaps => "dry-caps",
            Self::DirtyHeads => "dirty-heads",
            Self::Mistracked => "mistracked",
            Self::Stretched => "stretched",
            Self::HumidAttic => "humid-attic",
            Self::PhoneBuzz => "phone-buzz",
            Self::HamRadio => "ham-radio",
            Self::AmStation => "am-station",
            Self::GroundLoop => "ground-loop",
            Self::MagnetScreen => "magnet-screen",
            Self::MagnetHead => "magnet-head",
            Self::Dimmer => "dimmer",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pristine => "Pristine",
            Self::Good => "Good",
            Self::Worn => "Worn",
            Self::Bad => "Bad",
            Self::Ruined => "Ruined",
            Self::DryCaps => "Dry Caps",
            Self::DirtyHeads => "Dirty Heads",
            Self::Mistracked => "Mistracked",
            Self::Stretched => "Stretched",
            Self::HumidAttic => "Humid Attic",
            Self::PhoneBuzz => "Phone Buzz",
            Self::HamRadio => "Ham Radio",
            Self::AmStation => "AM Station",
            Self::GroundLoop => "Ground Loop",
            Self::MagnetScreen => "Magnet Screen",
            Self::MagnetHead => "Magnet Head",
            Self::Dimmer => "Dimmer",
        }
    }
}

/// Television standard / engine for `vhs-phys`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VhsPhysStandard {
    #[default]
    Ntsc,
    Pal,
    Pal60,
}

impl VhsPhysStandard {
    pub const ALL: &'static [VhsPhysStandard] = &[
        VhsPhysStandard::Ntsc,
        VhsPhysStandard::Pal,
        VhsPhysStandard::Pal60,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ntsc => "ntsc",
            Self::Pal => "pal",
            Self::Pal60 => "pal60",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ntsc => "NTSC",
            Self::Pal => "PAL",
            Self::Pal60 => "PAL-60",
        }
    }
}

/// Parameters for the physical `vhs-phys` backend.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VhsPhysParams {
    /// Wear/condition preset (`pristine`, `good`, `worn`, `bad`, `ruined`,
    /// single-fault presets like `dirty-heads`, `mistracked`, …).
    pub preset: VhsPhysPreset,
    /// Television standard; selects the 525-line (NTSC/PAL-60) or 625-line
    /// (PAL) `vhsphys-core` engine.
    pub standard: VhsPhysStandard,
    /// Random seed for tape defects, noise and component ageing.
    pub seed: u64,
    /// Optional pickup tube ahead of the recorder (default off). Camera tubes
    /// add strong temporal lag and are substantially slower.
    pub camera_tube: TubeKind,
    /// Advanced TOML overrides merged on top of the preset (e.g.
    /// `[tape]\ndefects_per_mm2 = 0.03`, `[condition]\ntape_speed = "lp"`).
    pub extra_toml: String,
}

impl Default for VhsPhysParams {
    fn default() -> Self {
        Self {
            preset: VhsPhysPreset::Worn,
            standard: VhsPhysStandard::Ntsc,
            seed: 1,
            camera_tube: TubeKind::Off,
            extra_toml: String::new(),
        }
    }
}

#[derive(Clone)]
enum VhsPhysBuilt {
    Ntsc(vhsphys_core::pipeline::Params),
    Pal(vhsphys_core::pal::pipeline::Params),
}

impl VhsPhysBuilt {
    fn active_dims(&self) -> (usize, usize) {
        match self {
            Self::Ntsc(_) => (
                vhsphys_core::consts::ACTIVE_W,
                vhsphys_core::consts::ACTIVE_H,
            ),
            Self::Pal(_) => (
                vhsphys_core::pal::consts::ACTIVE_W,
                vhsphys_core::pal::consts::ACTIVE_H,
            ),
        }
    }
}

fn build_params(params: &VhsPhysParams) -> Result<VhsPhysBuilt, String> {
    let mut table: toml::Table = if params.extra_toml.trim().is_empty() {
        toml::Table::new()
    } else {
        toml::from_str(&params.extra_toml)
            .map_err(|e| format!("vhs-phys extra_toml is not valid TOML: {e}"))?
    };
    // The selected television standard always wins over a stray override.
    table.insert(
        "standard".to_string(),
        toml::Value::String(params.standard.as_str().to_string()),
    );
    let text = toml::to_string(&table)
        .map_err(|e| format!("failed to serialize vhs-phys TOML: {e}"))?;
    match params.standard {
        VhsPhysStandard::Pal => {
            let mut p = vhsphys_core::pal::config::build(
                Some(params.preset.as_str()),
                &text,
                params.seed,
            )?;
            p.camera.tube = params.camera_tube;
            Ok(VhsPhysBuilt::Pal(p))
        }
        VhsPhysStandard::Ntsc | VhsPhysStandard::Pal60 => {
            let mut p =
                vhsphys_core::config::build(Some(params.preset.as_str()), &text, params.seed)?;
            p.camera.tube = params.camera_tube;
            Ok(VhsPhysBuilt::Ntsc(p))
        }
    }
}

enum VhsPhysSession {
    Ntsc(Box<vhsphys_core::pipeline::Session>),
    Pal(Box<vhsphys_core::pal::pipeline::Session>),
}

impl VhsPhysSession {
    fn from_built(built: &VhsPhysBuilt, start: u64) -> Self {
        match built {
            VhsPhysBuilt::Ntsc(p) => Self::Ntsc(Box::new(
                vhsphys_core::pipeline::Session::with_start(p.clone(), start as i64),
            )),
            VhsPhysBuilt::Pal(p) => Self::Pal(Box::new(
                vhsphys_core::pal::pipeline::Session::with_start(p.clone(), start as i64),
            )),
        }
    }

    fn push(&mut self, frame: &Frame) {
        match self {
            Self::Ntsc(s) => s.push(frame),
            Self::Pal(s) => s.push(frame),
        }
    }

    fn ready(&self) -> i64 {
        match self {
            Self::Ntsc(s) => s.ready(),
            Self::Pal(s) => s.ready(),
        }
    }

    fn try_process(&mut self, max_frames: usize) -> Result<Vec<Frame>, String> {
        match self {
            Self::Ntsc(s) => s.try_process(max_frames),
            Self::Pal(s) => s.try_process(max_frames),
        }
    }

    fn finish(&mut self) {
        match self {
            Self::Ntsc(s) => s.finish(),
            Self::Pal(s) => s.finish(),
        }
    }
}

/// Stateful `vhs-phys` stream: fixed active raster, sequential input timeline,
/// three-frame output latency.
pub(crate) struct VhsPhysStream {
    built: VhsPhysBuilt,
    session: Option<VhsPhysSession>,
    next_input: Option<u64>,
    next_output: u64,
    out_dims: Option<(u32, u32)>,
}

impl VhsPhysStream {
    pub(crate) fn new(params: &VhsPhysParams) -> Result<Self, String> {
        let built = build_params(params)?;
        Ok(Self {
            built,
            session: None,
            next_input: None,
            next_output: 0,
            out_dims: None,
        })
    }

    pub(crate) fn reset(&mut self) {
        self.session = None;
        self.next_input = None;
        self.next_output = 0;
        self.out_dims = None;
    }

    fn drain_ready(
        session: &mut VhsPhysSession,
        next_output: &mut u64,
        out_dims: (u32, u32),
        out: &mut Vec<(u64, ImageBuf)>,
    ) -> Result<(), String> {
        while session.ready() > 0 {
            let produced = session.try_process(1)?;
            if produced.is_empty() {
                break;
            }
            for frame in produced {
                let image = frame_to_image(&frame, out_dims.0, out_dims.1)?;
                out.push((*next_output, image));
                *next_output = next_output.wrapping_add(1);
            }
        }
        Ok(())
    }

    /// Push the next frame in timeline order. Returns any frames that became
    /// ready (possibly empty during the lookahead fill).
    pub(crate) fn push(
        &mut self,
        img: &ImageBuf,
        frame_index: u64,
    ) -> Result<Vec<(u64, ImageBuf)>, String> {
        if img.width == 0 || img.height == 0 {
            return Err("vhs-phys cannot process an empty image".to_string());
        }
        if self.session.is_none() {
            self.next_input = Some(frame_index);
            self.next_output = frame_index;
            self.out_dims = Some((img.width, img.height));
            self.session = Some(VhsPhysSession::from_built(&self.built, frame_index));
        }
        let Some(expected) = self.next_input else {
            return Err("vhs-phys input timeline was not initialized".to_string());
        };
        if frame_index != expected {
            return Err(format!(
                "vhs-phys requires sequential frames (expected source frame {expected}, got {frame_index})"
            ));
        }
        let out_dims = self
            .out_dims
            .ok_or_else(|| "vhs-phys output dimensions are not initialized".to_string())?;
        if (img.width, img.height) != out_dims {
            return Err(format!(
                "vhs-phys frame dimensions changed from {}x{} to {}x{}",
                out_dims.0, out_dims.1, img.width, img.height
            ));
        }
        let (aw, ah) = self.built.active_dims();
        let frame = image_to_frame(img, aw, ah)?;
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| "vhs-phys session is not initialized".to_string())?;
        session.push(&frame);
        self.next_input = Some(expected.wrapping_add(1));
        let mut out = Vec::new();
        Self::drain_ready(session, &mut self.next_output, out_dims, &mut out)?;
        Ok(out)
    }

    /// Flush the lookahead tail after the last pushed input frame.
    pub(crate) fn finish(&mut self) -> Result<Vec<(u64, ImageBuf)>, String> {
        let Some(session) = self.session.as_mut() else {
            return Ok(Vec::new());
        };
        let out_dims = self
            .out_dims
            .ok_or_else(|| "vhs-phys output dimensions are not initialized".to_string())?;
        session.finish();
        let mut out = Vec::new();
        Self::drain_ready(session, &mut self.next_output, out_dims, &mut out)?;
        self.session = None;
        Ok(out)
    }

    /// Run a short stateless session around `frame_index` using copies of the
    /// single frame when no temporal neighbours are available (single-frame
    /// helper / still-photo render). Converts/downsamples the input frame once
    /// and upsamples only the target output frame.
    pub(crate) fn process_single(&self, img: &ImageBuf, frame_index: u64) -> Result<ImageBuf, String> {
        if img.width == 0 || img.height == 0 {
            return Err("vhs-phys cannot process an empty image".to_string());
        }
        let (aw, ah) = self.built.active_dims();
        let frame = image_to_frame(img, aw, ah)?;
        let start = frame_index.saturating_sub(3);
        let end = frame_index.saturating_add(2);
        let mut session = VhsPhysSession::from_built(&self.built, start);
        let mut next_output = start;

        for _idx in start..=end {
            session.push(&frame);
            while session.ready() > 0 {
                let produced = session.try_process(1)?;
                if produced.is_empty() {
                    break;
                }
                for out_frame in produced {
                    if next_output == frame_index {
                        return frame_to_image(&out_frame, img.width, img.height);
                    }
                    next_output = next_output.wrapping_add(1);
                }
            }
        }
        session.finish();
        while session.ready() > 0 {
            let produced = session.try_process(1)?;
            if produced.is_empty() {
                break;
            }
            for out_frame in produced {
                if next_output == frame_index {
                    return frame_to_image(&out_frame, img.width, img.height);
                }
                next_output = next_output.wrapping_add(1);
            }
        }
        Err(format!(
            "vhs-phys did not produce source frame {frame_index}"
        ))
    }
}

// ---------------------------------------------------------------------------
// Pixel conversion + separable Catmull-Rom resampling
// ---------------------------------------------------------------------------

fn linear_image_to_srgb_f32(img: &ImageBuf) -> Vec<f32> {
    let mut out = vec![0f32; img.data.len()];
    out.par_chunks_exact_mut(3)
        .zip(img.data.par_chunks_exact(3))
        .for_each(|(dst, src)| {
            let rec = [to_f64(src[0]), to_f64(src[1]), to_f64(src[2])];
            let lin = convert_rgb_linear(rec, &REC2020_TO_XYZ_F64, &XYZ_TO_SRGB_F64);
            for c in 0..3 {
                dst[c] = srgb_encode_f64(lin[c].clamp(0.0, 1.0)) as f32;
            }
        });
    out
}

fn srgb_f32_to_linear_image(srgb: &[f32], width: u32, height: u32) -> ImageBuf {
    let mut out = ImageBuf::new(width, height);
    out.data
        .par_chunks_exact_mut(3)
        .zip(srgb.par_chunks_exact(3))
        .for_each(|(dst, src)| {
            let linear_srgb = [
                srgb_decode_f64(src[0].clamp(0.0, 1.0) as f64),
                srgb_decode_f64(src[1].clamp(0.0, 1.0) as f64),
                srgb_decode_f64(src[2].clamp(0.0, 1.0) as f64),
            ];
            let rec = convert_rgb_linear(linear_srgb, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64);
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

fn catmull_rom(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        1.5 * x * x * x - 2.5 * x * x + 1.0
    } else if x < 2.0 {
        -0.5 * x * x * x + 2.5 * x * x - 4.0 * x + 2.0
    } else {
        0.0
    }
}

fn make_taps(src_len: usize, dst_len: usize) -> (Vec<[usize; 4]>, Vec<[f32; 4]>) {
    let mut indices = Vec::with_capacity(dst_len);
    let mut weights = Vec::with_capacity(dst_len);
    let scale = src_len as f32 / dst_len.max(1) as f32;
    for d in 0..dst_len {
        let pos = (d as f32 + 0.5) * scale - 0.5;
        let i0 = pos.floor() as isize;
        let frac = pos - i0 as f32;
        let mut w = [0f32; 4];
        let mut sum = 0.0f32;
        for (k, wk) in w.iter_mut().enumerate() {
            let dist = (k as isize - 1) as f32 - frac;
            *wk = catmull_rom(dist);
            sum += *wk;
        }
        if sum.abs() > 1e-6 {
            for wk in &mut w {
                *wk /= sum;
            }
        }
        let idx = [
            (i0 - 1).clamp(0, src_len.saturating_sub(1) as isize) as usize,
            i0.clamp(0, src_len.saturating_sub(1) as isize) as usize,
            (i0 + 1).clamp(0, src_len.saturating_sub(1) as isize) as usize,
            (i0 + 2).clamp(0, src_len.saturating_sub(1) as isize) as usize,
        ];
        indices.push(idx);
        weights.push(w);
    }
    (indices, weights)
}

fn resample_rgb_f32(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    if sw == dw && sh == dh {
        return src.to_vec();
    }
    let (xi, xw) = make_taps(sw, dw);
    let mut tmp = vec![0f32; dw * sh * 3];
    tmp.par_chunks_mut(dw * 3)
        .enumerate()
        .for_each(|(y, row)| {
            let src_row = &src[y * sw * 3..(y + 1) * sw * 3];
            for x in 0..dw {
                let mut acc = [0f32; 3];
                for k in 0..4 {
                    let sx = xi[x][k];
                    let wk = xw[x][k];
                    for c in 0..3 {
                        acc[c] += src_row[sx * 3 + c] * wk;
                    }
                }
                row[x * 3..x * 3 + 3].copy_from_slice(&acc);
            }
        });
    let (yi, yw) = make_taps(sh, dh);
    let mut dst = vec![0f32; dw * dh * 3];
    dst.par_chunks_mut(dw * 3)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..dw {
                let mut acc = [0f32; 3];
                for k in 0..4 {
                    let sy = yi[y][k];
                    let wk = yw[y][k];
                    let base = (sy * dw + x) * 3;
                    for c in 0..3 {
                        acc[c] += tmp[base + c] * wk;
                    }
                }
                row[x * 3..x * 3 + 3].copy_from_slice(&acc);
            }
        });
    dst
}

fn image_to_frame(img: &ImageBuf, active_w: usize, active_h: usize) -> Result<Frame, String> {
    let srgb = linear_image_to_srgb_f32(img);
    let sampled = resample_rgb_f32(
        &srgb,
        img.width as usize,
        img.height as usize,
        active_w,
        active_h,
    );
    let mut rgb = Vec::with_capacity(active_w * active_h * 3);
    for v in sampled {
        rgb.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
    }
    Ok(Frame {
        w: active_w,
        h: active_h,
        rgb,
    })
}

fn frame_to_image(frame: &Frame, out_w: u32, out_h: u32) -> Result<ImageBuf, String> {
    let expected = frame
        .w
        .checked_mul(frame.h)
        .and_then(|n| n.checked_mul(3))
        .ok_or_else(|| "vhs-phys output frame dimensions overflow".to_string())?;
    if frame.rgb.len() != expected {
        return Err(format!(
            "vhs-phys output frame has {} bytes, expected {expected} for {}x{}",
            frame.rgb.len(),
            frame.w,
            frame.h
        ));
    }
    let srgb: Vec<f32> = frame.rgb.iter().map(|b| *b as f32 / 255.0).collect();
    let sampled = resample_rgb_f32(&srgb, frame.w, frame.h, out_w as usize, out_h as usize);
    Ok(srgb_f32_to_linear_image(&sampled, out_w, out_h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use spektrafilm_math::precision::from_f64;

    #[test]
    fn preset_and_standard_names_match_vhsphys() {
        assert_eq!(VhsPhysPreset::Pristine.as_str(), "pristine");
        assert_eq!(VhsPhysPreset::DirtyHeads.as_str(), "dirty-heads");
        assert_eq!(VhsPhysStandard::Pal60.as_str(), "pal60");
    }

    #[test]
    fn builds_all_presets_and_standards() {
        for &standard in VhsPhysStandard::ALL {
            for &preset in VhsPhysPreset::ALL {
                let params = VhsPhysParams {
                    preset,
                    standard,
                    seed: 7,
                    camera_tube: TubeKind::Off,
                    extra_toml: String::new(),
                };
                let built = build_params(&params).unwrap_or_else(|e| {
                    panic!("preset {} standard {} failed: {e}", preset.as_str(), standard.as_str())
                });
                let dims = built.active_dims();
                if standard == VhsPhysStandard::Pal {
                    assert_eq!(dims, (740, 576));
                } else {
                    assert_eq!(dims, (754, 480));
                }
            }
        }
    }

    #[test]
    fn rejects_invalid_extra_toml() {
        let mut params = VhsPhysParams::default();
        params.extra_toml = "this is not = toml [".to_string();
        assert!(VhsPhysStream::new(&params).is_err());
    }

    #[test]
    fn resample_preserves_constant_colour() {
        let src = vec![0.25f32; 17 * 13 * 3];
        let dst = resample_rgb_f32(&src, 17, 13, 40, 30);
        for v in dst {
            assert!((v - 0.25).abs() < 1e-3, "constant resample drifted: {v}");
        }
    }

    #[test]
    fn stream_requires_sequential_frames_and_emits_after_lookahead() {
        let mut stream = VhsPhysStream::new(&VhsPhysParams {
            preset: VhsPhysPreset::Pristine,
            standard: VhsPhysStandard::Ntsc,
            seed: 3,
            camera_tube: TubeKind::Off,
            extra_toml: String::new(),
        })
        .unwrap();
        let img = {
            let mut img = ImageBuf::new(32, 24);
            for y in 0..24 {
                for x in 0..32 {
                    img.set(
                        x,
                        y,
                        [from_f64(x as f64 / 32.0), from_f64(y as f64 / 24.0), from_f64(0.2)],
                    );
                }
            }
            img
        };
        let first = stream.push(&img, 10).unwrap();
        assert!(first.is_empty(), "lookahead must delay first output");
        assert!(stream.push(&img, 12).is_err(), "non-sequential push must fail");
        let mut emitted = Vec::new();
        for idx in 11..=15 {
            emitted.extend(stream.push(&img, idx).unwrap());
        }
        emitted.extend(stream.finish().unwrap());
        assert_eq!(emitted.len(), 6);
        assert_eq!(emitted.first().unwrap().0, 10);
        assert_eq!(emitted.last().unwrap().0, 15);
        assert_eq!((emitted[0].1.width, emitted[0].1.height), (32, 24));
    }

    #[test]
    fn pal_engine_streams_through_wrapper() {
        let mut stream = VhsPhysStream::new(&VhsPhysParams {
            preset: VhsPhysPreset::Pristine,
            standard: VhsPhysStandard::Pal,
            seed: 5,
            camera_tube: TubeKind::Off,
            extra_toml: String::new(),
        })
        .unwrap();
        let mut img = ImageBuf::new(16, 12);
        for px in img.data.chunks_exact_mut(3) {
            px[0] = from_f64(0.6);
            px[1] = from_f64(0.3);
            px[2] = from_f64(0.1);
        }
        let mut emitted = Vec::new();
        for idx in 0..6u64 {
            emitted.extend(stream.push(&img, idx).unwrap());
        }
        emitted.extend(stream.finish().unwrap());
        assert_eq!(emitted.len(), 6);
        assert_eq!(
            emitted.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4, 5]
        );
        assert_eq!((emitted[0].1.width, emitted[0].1.height), (16, 12));
    }
}
