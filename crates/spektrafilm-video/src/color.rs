//! Conversion helpers between 16-bit display RGB video frames and the linear
//! ITU-R BT.2020 working space used by the Laterna Magica Studio engine.
//!
//! The video pipeline treats SDR video as BT.709/sRGB-primaries display RGB
//! (tagged BT.709 on output). HDR/PQ/HLG handling is intentionally not part
//! of this initial version and is rejected by the FFmpeg probe wrapper.

use anyhow::{Result, bail};
use rayon::prelude::*;
use spektrafilm_math::colorspace::{
    SRGB_TO_XYZ_F64, XYZ_TO_REC2020_F64, convert_rgb_linear, srgb_decode_f64,
};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::from_f64;
use spektrafilm_studio::WorkingColorSpace;
use spektrafilm_studio::encode_linear_rec2020_to_space;

/// Bytes per pixel in `rgb48le` raw frames (3 channels × 2 bytes).
pub const RGB48LE_BYTES_PER_PIXEL: usize = 6;

/// Byte length of one raw `rgb48le` frame.
pub fn rgb48le_frame_len(width: u32, height: u32) -> usize {
    (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(RGB48LE_BYTES_PER_PIXEL)
}

/// Convert a tightly packed little-endian 16-bit sRGB/BT.709 RGB frame into a
/// linear ITU-R BT.2020 `ImageBuf`.
pub fn rgb48le_to_linear_rec2020(bytes: &[u8], width: u32, height: u32) -> Result<ImageBuf> {
    let expected = rgb48le_frame_len(width, height);
    if width == 0 || height == 0 {
        bail!("video frame dimensions must be greater than zero");
    }
    if bytes.len() != expected {
        bail!(
            "rgb48le frame has {} bytes, expected {} for {}x{}",
            bytes.len(),
            expected,
            width,
            height
        );
    }

    let mut out = ImageBuf::new(width, height);
    out.data
        .par_chunks_mut(3)
        .zip(bytes.par_chunks_exact(RGB48LE_BYTES_PER_PIXEL))
        .for_each(|(dst, src)| {
            let mut lin = [0.0_f64; 3];
            for (c, slot) in lin.iter_mut().enumerate() {
                let raw = u16::from_le_bytes([src[c * 2], src[c * 2 + 1]]);
                let encoded = raw as f64 / 65535.0;
                *slot = srgb_decode_f64(encoded);
            }
            let rec2020 = convert_rgb_linear(lin, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64);
            for c in 0..3 {
                dst[c] = from_f64(rec2020[c].max(0.0));
            }
        });
    Ok(out)
}

/// Encode a linear ITU-R BT.2020 image into a display-referred sRGB/BT.709
/// 16-bit little-endian RGB frame, clipping out-of-gamut values to `[0, 1]`.
pub fn linear_rec2020_to_rgb48le(img: &ImageBuf) -> Vec<u8> {
    let encoded = encode_linear_rec2020_to_space(img, WorkingColorSpace::Srgb);
    let mut out = Vec::with_capacity(encoded.len() * RGB48LE_BYTES_PER_PIXEL);
    for px in encoded {
        for channel in px {
            let q = (channel.clamp(0.0, 1.0) * 65535.0).round() as u16;
            out.extend_from_slice(&q.to_le_bytes());
        }
    }
    out
}

/// Apply the exact same conversion to linear scalar values (exposed for tests
/// and diagnostics).
pub fn rgb48le_pixel_to_linear_rec2020(pixel: [u16; 3]) -> [f64; 3] {
    let lin = pixel.map(|v| srgb_decode_f64(v as f64 / 65535.0));
    convert_rgb_linear(lin, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64)
}

/// Encode one linear Rec.2020 pixel to quantized display RGB, using the same
/// working-space helper as [`linear_rec2020_to_rgb48le`].
pub fn linear_rec2020_pixel_to_rgb48le(pixel: [f64; 3]) -> [u16; 3] {
    let rgb = convert_rgb_linear(
        pixel,
        &spektrafilm_math::colorspace::REC2020_TO_XYZ_F64,
        &spektrafilm_math::colorspace::XYZ_TO_SRGB_F64,
    );
    rgb.map(|v| {
        let e = spektrafilm_math::colorspace::srgb_encode_f64(v.clamp(0.0, 1.0));
        (e.clamp(0.0, 1.0) * 65535.0).round() as u16
    })
}

/// Helper converting a linear `ImageBuf` pixel (in `Scalar` storage) to f64.
#[cfg(test)]
pub(crate) fn scalar3_to_f64(px: &[spektrafilm_math::precision::Scalar]) -> [f64; 3] {
    use spektrafilm_math::precision::to_f64;
    [to_f64(px[0]), to_f64(px[1]), to_f64(px[2])]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(v: f64) -> u16 {
        (v.clamp(0.0, 1.0) * 65535.0).round() as u16
    }

    #[test]
    fn black_white_and_gray_roundtrip() {
        for code in [0u16, 4096, 16384, 32768, 49152, 65535] {
            let bytes: Vec<u8> = [code; 3].iter().flat_map(|v| v.to_le_bytes()).collect();
            let img = rgb48le_to_linear_rec2020(&bytes, 1, 1).unwrap();
            let px = scalar3_to_f64(&img.data[0..3]);
            // The sRGB matrix in spektrafilm-math uses IEC 4-decimal
            // coefficients; neutral grey therefore stays neutral to ~2e-4.
            assert!((px[0] - px[1]).abs() < 3e-4, "gray must stay neutral");
            assert!((px[1] - px[2]).abs() < 3e-4, "gray must stay neutral");
            let back = linear_rec2020_to_rgb48le(&img);
            for (got, want) in back.chunks_exact(2).zip([code; 3]) {
                let got = u16::from_le_bytes([got[0], got[1]]);
                assert!(
                    (got as i32 - want as i32).abs() <= 32,
                    "roundtrip {want} -> {got}"
                );
            }
        }
    }

    #[test]
    fn srgb_red_maps_into_rec2020_gamut() {
        let red = rgb48le_pixel_to_linear_rec2020([65535, 0, 0]);
        // sRGB red in the much wider BT.2020 gamut is ~ (0.627, 0.069, 0.016).
        assert!(red[0] > 0.60 && red[0] < 0.66, "red = {:?}", red);
        assert!(red[1] > 0.05 && red[1] < 0.09, "red = {:?}", red);
        assert!(red[2] >= 0.0 && red[2] < 0.04, "red = {:?}", red);
    }

    #[test]
    fn rejects_wrong_frame_size_or_dimensions() {
        assert!(rgb48le_to_linear_rec2020(&[0u8; 12], 2, 2).is_err());
        assert!(rgb48le_to_linear_rec2020(&[], 0, 0).is_err());
        assert_eq!(rgb48le_frame_len(3840, 2160), 3840 * 2160 * 6);
    }

    #[test]
    fn pixel_helpers_agree_with_bulk_color_conversion() {
        let px = [0.25_f64, 0.5, 0.1];
        let direct = linear_rec2020_pixel_to_rgb48le(px);
        let img = ImageBuf::from_data(1, 1, px.iter().map(|v| from_f64(*v)).collect());
        let bulk = linear_rec2020_to_rgb48le(&img);
        for c in 0..3 {
            let got = u16::from_le_bytes([bulk[c * 2], bulk[c * 2 + 1]]);
            assert!((got as i32 - direct[c] as i32).abs() <= 1);
        }
        let _ = q(1.0);
    }
}
