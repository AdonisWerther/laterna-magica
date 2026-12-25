use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use spektrafilm_math::precision::to_f64;

use crate::io::load_image;
use crate::recipe::WorkingColorSpace;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageInspection {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub is_raw: bool,
    pub detected_icc: Option<WorkingColorSpace>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub mean_luma: f32,
    pub shadow_clip_pct: f32,
    pub highlight_clip_pct: f32,
}

/// Inspect an image file: dimensions, format, ICC profile, EXIF camera info, and exposure/clipping statistics.
pub fn inspect_image(path: &Path, fallback_space: WorkingColorSpace) -> Result<ImageInspection> {
    let loaded = load_image(path, fallback_space)?;
    let n = loaded.linear_rec2020.pixel_count().max(1) as f64;
    let mut sum_luma = 0.0_f64;
    let mut shadow_clip = 0_u64;
    let mut highlight_clip = 0_u64;

    for px in loaded.linear_rec2020.pixels() {
        let r = to_f64(px[0]);
        let g = to_f64(px[1]);
        let b = to_f64(px[2]);
        // Rec.2020 relative luminance
        sum_luma += 0.2627 * r + 0.6780 * g + 0.0593 * b;
        if r <= 0.002 && g <= 0.002 && b <= 0.002 {
            shadow_clip += 1;
        }
        if r >= 0.985 || g >= 0.985 || b >= 0.985 {
            highlight_clip += 1;
        }
    }

    Ok(ImageInspection {
        path: path.display().to_string(),
        width: loaded.metadata.original_width,
        height: loaded.metadata.original_height,
        format: loaded.metadata.format,
        is_raw: loaded.is_raw,
        detected_icc: loaded.metadata.detected_icc,
        camera_make: loaded.metadata.camera_make,
        camera_model: loaded.metadata.camera_model,
        mean_luma: (sum_luma / n) as f32,
        shadow_clip_pct: (shadow_clip as f64 / n * 100.0) as f32,
        highlight_clip_pct: (highlight_clip as f64 / n * 100.0) as f32,
    })
}
