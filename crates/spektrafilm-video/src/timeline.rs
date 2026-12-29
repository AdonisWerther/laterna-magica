//! Frame-exact clip range and time mapping for video processing.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

/// Inclusive start frame and optional number of frames to process.
///
/// All values are expressed in decoded output frames (after auto-rotation and
/// frame-rate normalization reported by the container). The default range
/// processes the complete clip from frame zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipRange {
    pub start_frame: u64,
    pub frame_count: Option<u64>,
}

impl Default for ClipRange {
    fn default() -> Self {
        Self {
            start_frame: 0,
            frame_count: None,
        }
    }
}

impl ClipRange {
    pub fn new(start_frame: u64, frame_count: Option<u64>) -> Self {
        Self {
            start_frame,
            frame_count,
        }
    }

    /// Build a range from optional inclusive start and exclusive end frame.
    pub fn from_bounds(start_frame: u64, end_frame_exclusive: Option<u64>) -> Result<Self> {
        let frame_count = match end_frame_exclusive {
            Some(end) if end <= start_frame => {
                bail!(
                    "end_frame_exclusive ({end}) must be greater than start_frame ({start_frame})"
                )
            }
            Some(end) => Some(end - start_frame),
            None => None,
        };
        Ok(Self {
            start_frame,
            frame_count,
        })
    }
}

/// Timing information for one frame of the output stream.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameTime {
    /// Zero-based index in the rendered output stream.
    pub output_index: u64,
    /// Zero-based frame index in the source clip (includes `start_frame`).
    pub source_index: u64,
    pub fps: f64,
}

impl FrameTime {
    /// Timestamp of this frame in the source timeline, in seconds.
    pub fn source_time_secs(&self) -> f64 {
        self.source_index as f64 / self.fps.max(1e-9)
    }

    /// Timestamp relative to the beginning of the rendered clip, in seconds.
    pub fn output_time_secs(&self) -> f64 {
        self.output_index as f64 / self.fps.max(1e-9)
    }
}

/// Resolved clip range for a concrete source clip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelinePlan {
    pub start_frame: u64,
    /// Number of frames that will be rendered, or `None` when the source
    /// reports no frame count and the range is open-ended.
    pub frame_count: Option<u64>,
    pub fps: f64,
}

impl TimelinePlan {
    pub fn new(range: ClipRange, fps: f64, input_frame_count: Option<u64>) -> Result<Self> {
        if !fps.is_finite() || fps <= 0.0 {
            bail!("video frame rate must be finite and greater than zero (got {fps})");
        }
        if range.frame_count == Some(0) {
            bail!("frame_count must be greater than zero");
        }
        if let Some(total) = input_frame_count {
            if range.start_frame >= total {
                bail!(
                    "start_frame {} is outside the source clip ({} frames)",
                    range.start_frame,
                    total
                );
            }
        }
        let remaining = input_frame_count.map(|total| total.saturating_sub(range.start_frame));
        let frame_count = match (range.frame_count, remaining) {
            (Some(requested), Some(remaining)) => Some(requested.min(remaining)),
            (Some(requested), None) => Some(requested),
            (None, Some(remaining)) => Some(remaining),
            (None, None) => None,
        };
        if frame_count == Some(0) {
            bail!("clip range selects zero frames");
        }
        Ok(Self {
            start_frame: range.start_frame,
            frame_count,
            fps,
        })
    }

    pub fn frame_time(&self, output_index: u64) -> FrameTime {
        FrameTime {
            output_index,
            source_index: self.start_frame + output_index,
            fps: self.fps,
        }
    }

    pub fn start_secs(&self) -> f64 {
        self.start_frame as f64 / self.fps
    }

    pub fn duration_secs(&self) -> Option<f64> {
        self.frame_count.map(|count| count as f64 / self.fps)
    }
}

/// Dimensions after the optional preview/export downscale, mirroring
/// `spektrafilm_studio::engine::resize_max_dim` exactly.
pub fn scaled_dimensions(width: u32, height: u32, max_dim: Option<u32>) -> (u32, u32) {
    let width = width.max(1);
    let height = height.max(1);
    let Some(max_dim) = max_dim else {
        return (width, height);
    };
    if max_dim == 0 {
        return (width, height);
    }
    let long = width.max(height);
    if long <= max_dim {
        return (width, height);
    }
    let scale = max_dim as f64 / long as f64;
    let w = ((width as f64 * scale).round() as u32).max(1);
    let h = ((height as f64 * scale).round() as u32).max(1);
    (w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_range_uses_all_frames() {
        let plan = TimelinePlan::new(ClipRange::default(), 24.0, Some(120)).unwrap();
        assert_eq!(plan.start_frame, 0);
        assert_eq!(plan.frame_count, Some(120));
        assert_eq!(plan.duration_secs(), Some(5.0));
        assert_eq!(plan.frame_time(3).source_index, 3);
    }

    #[test]
    fn trims_open_end_and_clamps_known_source_length() {
        let plan = TimelinePlan::new(ClipRange::new(10, None), 30.0, Some(30)).unwrap();
        assert_eq!(plan.frame_count, Some(20));
        assert!((plan.start_secs() - 1.0 / 3.0).abs() < 1e-12);

        let clamped = TimelinePlan::new(ClipRange::new(10, Some(999)), 30.0, Some(30)).unwrap();
        assert_eq!(clamped.frame_count, Some(20));

        let open = TimelinePlan::new(ClipRange::new(5, Some(12)), 25.0, None).unwrap();
        assert_eq!(open.frame_count, Some(12));
        assert_eq!(open.frame_time(2).source_index, 7);
    }

    #[test]
    fn rejects_bad_ranges() {
        assert!(TimelinePlan::new(ClipRange::new(120, None), 24.0, Some(120)).is_err());
        assert!(TimelinePlan::new(ClipRange::new(0, Some(0)), 24.0, Some(120)).is_err());
        assert!(TimelinePlan::new(ClipRange::default(), 0.0, Some(120)).is_err());
        assert!(ClipRange::from_bounds(10, Some(10)).is_err());
        assert_eq!(
            ClipRange::from_bounds(10, Some(25)).unwrap().frame_count,
            Some(15)
        );
    }

    #[test]
    fn scaled_dimensions_match_still_engine_rules() {
        assert_eq!(scaled_dimensions(3840, 2160, None), (3840, 2160));
        assert_eq!(scaled_dimensions(3840, 2160, Some(0)), (3840, 2160));
        assert_eq!(scaled_dimensions(1920, 1080, Some(4096)), (1920, 1080));
        assert_eq!(scaled_dimensions(3840, 2160, Some(1920)), (1920, 1080));
        assert_eq!(scaled_dimensions(1080, 1920, Some(1000)), (563, 1000));
    }
}
