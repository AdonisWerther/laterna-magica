//! Film shutter / exposure-time integration in linear light.
//!
//! For a film camera, each frame integrates scene radiance over the exposure
//! interval defined by frame rate and shutter angle:
//! `t_exp = (angle / 360°) / fps`. With the current same-cadence video model
//! (source frames are treated as equal-interval instantaneous linear samples),
//! the exposure interval around frame `i` spans `[-h, +h]` source frames with
//! `h = 0.5 * angle / 360°`. Integrating the piecewise-linear temporal
//! reconstruction over that interval gives three non-negative weights:
//!
//! * `prev = h / 4`
//! * `current = 1 - h / 2`
//! * `next = h / 4`
//!
//! At 180° these are `(0.0625, 0.875, 0.0625)`; at 360° they are
//! `(0.125, 0.75, 0.125)`; at 0° the frame is untouched. Missing neighbours at
//! clip/trim boundaries are folded into the current-frame weight (edge
//! extension), so a constant scene stays exactly constant.
//!
//! The blend happens in linear ITU-R BT.2020 before the film look, matching
//! physical exposure integration. It is opt-in because digital source frames
//! may already contain their own shutter integration.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

/// Film camera shutter configuration for temporal exposure integration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShutterParams {
    /// Enable linear-light shutter integration across neighbouring source frames.
    pub enabled: bool,
    /// Effective shutter angle in degrees (`0..=360`). 180° = half-frame exposure.
    pub angle_deg: f32,
}

impl Default for ShutterParams {
    fn default() -> Self {
        Self {
            enabled: false,
            angle_deg: 180.0,
        }
    }
}

impl ShutterParams {
    pub fn clamped_angle(&self) -> f32 {
        if self.angle_deg.is_finite() {
            self.angle_deg.clamp(0.0, 360.0)
        } else {
            0.0
        }
    }

    pub fn is_active(&self) -> bool {
        self.enabled && self.clamped_angle() > 1e-3
    }
}

/// Normalized temporal integration weights for prev/current/next source frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShutterWeights {
    pub prev: f32,
    pub current: f32,
    pub next: f32,
}

impl ShutterWeights {
    pub fn for_angle(angle_deg: f32) -> Self {
        let angle = if angle_deg.is_finite() {
            angle_deg.clamp(0.0, 360.0)
        } else {
            0.0
        };
        let h = 0.5 * (angle / 360.0);
        let side = h / 4.0;
        Self {
            prev: side,
            current: 1.0 - h / 2.0,
            next: side,
        }
    }

    /// Fold missing-neighbour weights into the current frame (edge extension).
    pub fn folded(self, has_prev: bool, has_next: bool) -> Self {
        let prev = if has_prev { self.prev } else { 0.0 };
        let next = if has_next { self.next } else { 0.0 };
        Self {
            prev,
            next,
            current: self.current
                + if has_prev { 0.0 } else { self.prev }
                + if has_next { 0.0 } else { self.next },
        }
    }
}

/// Integrate a film frame's exposure from linear Rec.2020 neighbour samples.
///
/// `prev`/`next` are optional at clip/trim boundaries (edge-extended).
/// Mismatched neighbour dimensions are ignored as missing.
pub fn blend_shutter_frames(
    prev: Option<&ImageBuf>,
    current: &ImageBuf,
    next: Option<&ImageBuf>,
    angle_deg: f32,
) -> ImageBuf {
    let weights = ShutterWeights::for_angle(angle_deg);
    if weights.prev <= 0.0 && weights.next <= 0.0 {
        return current.clone();
    }
    let prev = prev.filter(|img| img.width == current.width && img.height == current.height);
    let next = next.filter(|img| img.width == current.width && img.height == current.height);
    let weights = weights.folded(prev.is_some(), next.is_some());
    let wp = weights.prev as f64;
    let wc = weights.current as f64;
    let wn = weights.next as f64;

    let mut out = ImageBuf::new(current.width, current.height);
    out.data
        .par_chunks_exact_mut(3)
        .enumerate()
        .for_each(|(i, dst)| {
            let off = i * 3;
            for c in 0..3 {
                let mut v = to_f64(current.data[off + c]) * wc;
                if let Some(prev) = prev {
                    v += to_f64(prev.data[off + c]) * wp;
                }
                if let Some(next) = next {
                    v += to_f64(next.data[off + c]) * wn;
                }
                dst[c] = from_f64(if v.is_finite() { v.max(0.0) } else { 0.0 });
            }
        });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use spektrafilm_math::precision::{from_f64, to_f64};

    fn gray(v: f64) -> ImageBuf {
        let mut img = ImageBuf::new(4, 2);
        for px in img.data.chunks_exact_mut(3) {
            px[0] = from_f64(v);
            px[1] = from_f64(v);
            px[2] = from_f64(v);
        }
        img
    }

    fn first_value(img: &ImageBuf) -> f64 {
        to_f64(img.data[0])
    }

    #[test]
    fn weights_are_normalized_and_match_physical_angles() {
        for angle in [0.0_f32, 45.0, 90.0, 180.0, 270.0, 360.0, 500.0, -10.0] {
            let w = ShutterWeights::for_angle(angle);
            assert!((w.prev + w.current + w.next - 1.0).abs() < 1e-6);
            assert!(w.prev >= 0.0 && w.current >= 0.0 && w.next >= 0.0);
        }
        let w180 = ShutterWeights::for_angle(180.0);
        assert!((w180.prev - 0.0625).abs() < 1e-6);
        assert!((w180.current - 0.875).abs() < 1e-6);
        assert!((w180.next - 0.0625).abs() < 1e-6);
        let w360 = ShutterWeights::for_angle(360.0);
        assert!((w360.prev - 0.125).abs() < 1e-6);
        assert!((w360.current - 0.75).abs() < 1e-6);
        let w0 = ShutterWeights::for_angle(0.0);
        assert_eq!(w0.prev, 0.0);
        assert_eq!(w0.current, 1.0);
        assert_eq!(w0.next, 0.0);
    }

    #[test]
    fn constant_scene_is_invariant_at_edges_and_center() {
        let a = gray(0.37);
        let b = gray(0.37);
        let c = gray(0.37);
        for angle in [180.0_f32, 360.0] {
            for (prev, next) in [
                (None, Some(&b)),
                (Some(&a), Some(&c)),
                (Some(&a), None),
                (None, None),
            ] {
                let out = blend_shutter_frames(prev, &b, next, angle);
                assert!((first_value(&out) - 0.37).abs() < 1e-7);
            }
        }
    }

    #[test]
    fn integration_is_linear_light_and_symmetric() {
        let prev = gray(0.1);
        let current = gray(0.9);
        let next = gray(0.1);
        let out = blend_shutter_frames(Some(&prev), &current, Some(&next), 180.0);
        let expected = 0.0625 * 0.1 + 0.875 * 0.9 + 0.0625 * 0.1;
        assert!((first_value(&out) - expected).abs() < 1e-7);
        // Reversing neighbours is symmetric.
        let out_rev = blend_shutter_frames(Some(&next), &current, Some(&prev), 180.0);
        assert!((first_value(&out_rev) - expected).abs() < 1e-7);
        // Disabled/zero angle is exact identity.
        let identity = blend_shutter_frames(Some(&prev), &current, Some(&next), 0.0);
        assert_eq!(identity.data, current.data);
    }

    #[test]
    fn missing_neighbours_are_folded_without_energy_loss() {
        let current = gray(0.5);
        let next = gray(0.9);
        let out = blend_shutter_frames(None, &current, Some(&next), 180.0);
        // prev weight 0.0625 folds into current: current 0.9375, next 0.0625.
        let expected = 0.9375 * 0.5 + 0.0625 * 0.9;
        assert!((first_value(&out) - expected).abs() < 1e-7);
        let out_last = blend_shutter_frames(Some(&gray(0.1)), &current, None, 180.0);
        let expected_last = 0.0625 * 0.1 + 0.9375 * 0.5;
        assert!((first_value(&out_last) - expected_last).abs() < 1e-7);
    }
}
