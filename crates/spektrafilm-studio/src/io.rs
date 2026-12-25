use std::fs::File;
use std::io::{BufWriter, Cursor};
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use exif::{In, Reader as ExifReader, Tag as ExifTag};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ColorType, DynamicImage, ExtendedColorType, ImageEncoder};
use img_parts::ImageICC;
use img_parts::jpeg::Jpeg;
use img_parts::png::Png;
use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spektrafilm_math::colorspace::{
    ADOBE_RGB_TO_XYZ_F64, REC2020_TO_XYZ_F64, SRGB_TO_XYZ_F64, XYZ_TO_ADOBE_RGB_F64,
    XYZ_TO_REC2020_F64, XYZ_TO_SRGB_F64, adobe_rgb_decode, adobe_rgb_encode, convert_rgb_linear,
    srgb_decode_f64, srgb_encode_f64,
};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use tiff::encoder::TiffEncoder;
use tiff::encoder::colortype::RGB16;
use tiff::tags::Tag as TiffTag;

use crate::recipe::{ExportFormat, ExportParams, WorkingColorSpace};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceMetadata {
    pub original_width: u32,
    pub original_height: u32,
    pub format: String,
    pub detected_icc: Option<WorkingColorSpace>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LoadedImage {
    /// Scene/working linear RGB in `ITU-R BT.2020` primaries (encompasses both Adobe RGB and sRGB without clipping).
    pub linear_rec2020: ImageBuf,
    pub metadata: SourceMetadata,
    pub is_raw: bool,
}

pub fn is_raw_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "rw2"
            | "dng"
            | "arw"
            | "cr2"
            | "cr3"
            | "nef"
            | "orf"
            | "raf"
            | "pef"
            | "srw"
            | "iiq"
            | "3fr"
            | "erf"
            | "mef"
            | "mrw"
            | "nrw"
            | "rwl"
    )
}

/// Load a camera RAW (`.RW2`/`.DNG`/etc.) or raster image (JPG/PNG/TIFF) into linear `ITU-R BT.2020` RGB.
/// Applies EXIF Orientation automatically and auto-detects embedded Adobe RGB vs. sRGB ICC profiles.
pub fn load_image(path: &Path, fallback_space: WorkingColorSpace) -> Result<LoadedImage> {
    if is_raw_extension(path) {
        return load_raw_image(path);
    }

    let raw_bytes = std::fs::read(path)
        .with_context(|| format!("failed to read image file {}", path.display()))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_else(|| "unknown".to_string());

    let detected_icc = detect_icc_from_bytes(&raw_bytes, &ext);
    let (orientation, camera_make, camera_model) = parse_exif_info(&raw_bytes);

    let dyn_img = image::load_from_memory(&raw_bytes)
        .with_context(|| format!("failed to decode image {}", path.display()))?;
    let oriented = apply_exif_orientation(dyn_img, orientation);

    let active_space = detected_icc.unwrap_or(fallback_space);
    let linear_rec2020 = dynamic_image_to_linear_rec2020(&oriented, active_space);

    Ok(LoadedImage {
        metadata: SourceMetadata {
            original_width: linear_rec2020.width,
            original_height: linear_rec2020.height,
            format: ext.to_uppercase(),
            detected_icc,
            camera_make,
            camera_model,
        },
        linear_rec2020,
        is_raw: false,
    })
}

fn load_raw_image(path: &Path) -> Result<LoadedImage> {
    let raw = rawler::decode_file(path)
        .map_err(|e| anyhow!("RAW decode failed for {}: {e:?}", path.display()))?;
    let camera_make = if raw.clean_make.is_empty() {
        None
    } else {
        Some(raw.clean_make.clone())
    };
    let camera_model = if raw.clean_model.is_empty() {
        None
    } else {
        Some(raw.clean_model.clone())
    };

    let mut dev = RawDevelop::default();
    dev.steps.retain(|s| !matches!(s, ProcessingStep::SRgb));
    let intermediate = dev
        .develop_intermediate(&raw)
        .map_err(|e| anyhow!("RAW develop failed for {}: {e:?}", path.display()))?;

    let (w, h, srgb_linear) = intermediate_to_linear_rgb(intermediate);
    let mut rec2020 = ImageBuf::new(w, h);
    rec2020
        .data
        .par_chunks_exact_mut(3)
        .zip(srgb_linear.par_chunks_exact(3))
        .for_each(|(dst, src)| {
            let lin = [
                (src[0].max(0.0)) as f64,
                (src[1].max(0.0)) as f64,
                (src[2].max(0.0)) as f64,
            ];
            let out = convert_rgb_linear(lin, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64);
            dst[0] = from_f64(out[0].max(0.0));
            dst[1] = from_f64(out[1].max(0.0));
            dst[2] = from_f64(out[2].max(0.0));
        });

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("RAW")
        .to_ascii_uppercase();

    Ok(LoadedImage {
        metadata: SourceMetadata {
            original_width: w,
            original_height: h,
            format: ext,
            detected_icc: None,
            camera_make,
            camera_model,
        },
        linear_rec2020: rec2020,
        is_raw: true,
    })
}

fn intermediate_to_linear_rgb(intermediate: Intermediate) -> (u32, u32, Vec<f32>) {
    match intermediate {
        Intermediate::Monochrome(pixels) => {
            let mut out = Vec::with_capacity(pixels.data.len() * 3);
            for v in pixels.data {
                let v = v.max(0.0);
                out.extend_from_slice(&[v, v, v]);
            }
            (pixels.width as u32, pixels.height as u32, out)
        }
        Intermediate::ThreeColor(pixels) => {
            let mut out = Vec::with_capacity(pixels.data.len() * 3);
            for px in pixels.data {
                out.extend_from_slice(&[px[0].max(0.0), px[1].max(0.0), px[2].max(0.0)]);
            }
            (pixels.width as u32, pixels.height as u32, out)
        }
        Intermediate::FourColor(pixels) => {
            let mut out = Vec::with_capacity(pixels.data.len() * 3);
            for px in pixels.data {
                out.extend_from_slice(&[px[0].max(0.0), px[1].max(0.0), px[2].max(0.0)]);
            }
            (pixels.width as u32, pixels.height as u32, out)
        }
    }
}

fn detect_icc_from_bytes(bytes: &[u8], ext: &str) -> Option<WorkingColorSpace> {
    let icc_bytes: Option<Vec<u8>> = match ext {
        "jpg" | "jpeg" => Jpeg::from_bytes(bytes.to_vec().into())
            .ok()
            .and_then(|j| j.icc_profile().map(|b| b.to_vec())),
        "png" => Png::from_bytes(bytes.to_vec().into())
            .ok()
            .and_then(|p| p.icc_profile().map(|b| b.to_vec())),
        _ => None,
    };
    let icc = icc_bytes?;
    classify_icc_profile(&icc)
}

fn classify_icc_profile(icc: &[u8]) -> Option<WorkingColorSpace> {
    // Search ASCII/UTF-16BE profile description and header bytes for known identifiers
    // (covers official Adobe RGB, Elle Stone ClayRGB, and saucecontrol AdobeCompat-v4 `A98C`/`ADBE`).
    let ascii: String = icc
        .iter()
        .filter(|&&b| (0x20..=0x7e).contains(&b))
        .map(|&b| (b as char).to_ascii_lowercase())
        .collect();
    if ascii.contains("adobe")
        || ascii.contains("clayrgb")
        || ascii.contains("a98c")
        || ascii.contains("a98 ")
        || icc.get(4..8) == Some(b"ADBE")
    {
        Some(WorkingColorSpace::AdobeRgb)
    } else if ascii.contains("srgb") || ascii.contains("iec61966") {
        Some(WorkingColorSpace::Srgb)
    } else {
        None
    }
}

fn parse_exif_info(bytes: &[u8]) -> (u32, Option<String>, Option<String>) {
    let mut cursor = Cursor::new(bytes);
    let Ok(exif) = ExifReader::new().read_from_container(&mut cursor) else {
        return (1, None, None);
    };
    let orientation = exif
        .get_field(ExifTag::Orientation, In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .unwrap_or(1);
    let make = exif
        .get_field(ExifTag::Make, In::PRIMARY)
        .map(|f| f.display_value().to_string().trim_matches('"').trim().to_string())
        .filter(|s| !s.is_empty());
    let model = exif
        .get_field(ExifTag::Model, In::PRIMARY)
        .map(|f| f.display_value().to_string().trim_matches('"').trim().to_string())
        .filter(|s| !s.is_empty());
    (orientation, make, model)
}

fn apply_exif_orientation(img: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

fn dynamic_image_to_linear_rec2020(img: &DynamicImage, space: WorkingColorSpace) -> ImageBuf {
    let w = img.width();
    let h = img.height();
    let has_alpha = img.color().has_alpha();
    let rgba16 = img.to_rgba16();
    let raw = rgba16.as_raw();

    let (src_to_xyz, decode_fn): (&[[f64; 3]; 3], fn(f64) -> f64) = match space {
        WorkingColorSpace::AdobeRgb => (&ADOBE_RGB_TO_XYZ_F64, adobe_rgb_decode),
        WorkingColorSpace::Srgb => (&SRGB_TO_XYZ_F64, srgb_decode_f64),
    };

    let mut out = ImageBuf::new(w, h);
    out.data
        .par_chunks_exact_mut(3)
        .zip(raw.par_chunks_exact(4))
        .for_each(|(dst, src)| {
            let inv = 1.0 / 65535.0;
            let a = if has_alpha { src[3] as f64 * inv } else { 1.0 };
            let lin = [
                decode_fn(src[0] as f64 * inv) * a,
                decode_fn(src[1] as f64 * inv) * a,
                decode_fn(src[2] as f64 * inv) * a,
            ];
            let rec = convert_rgb_linear(lin, src_to_xyz, &XYZ_TO_REC2020_F64);
            dst[0] = from_f64(rec[0].max(0.0));
            dst[1] = from_f64(rec[1].max(0.0));
            dst[2] = from_f64(rec[2].max(0.0));
        });
    out
}

/// Convert linear `ITU-R BT.2020` pixels into encoded display RGB (`[0.0, 1.0]`) in `space`.
pub fn encode_linear_rec2020_to_space(
    linear_rec2020: &ImageBuf,
    space: WorkingColorSpace,
) -> Vec<[f64; 3]> {
    let (xyz_to_dst, encode_fn): (&[[f64; 3]; 3], fn(f64) -> f64) = match space {
        WorkingColorSpace::AdobeRgb => (&XYZ_TO_ADOBE_RGB_F64, adobe_rgb_encode),
        WorkingColorSpace::Srgb => (&XYZ_TO_SRGB_F64, srgb_encode_f64),
    };
    linear_rec2020
        .par_pixels()
        .map(|px| {
            let lin = [to_f64(px[0]), to_f64(px[1]), to_f64(px[2])];
            let dst = convert_rgb_linear(lin, &REC2020_TO_XYZ_F64, xyz_to_dst);
            [
                encode_fn(dst[0].clamp(0.0, 1.0)).clamp(0.0, 1.0),
                encode_fn(dst[1].clamp(0.0, 1.0)).clamp(0.0, 1.0),
                encode_fn(dst[2].clamp(0.0, 1.0)).clamp(0.0, 1.0),
            ]
        })
        .collect()
}

/// Save `linear_rec2020` at 100% original resolution with embedded Adobe RGB or sRGB ICC profile.
pub fn save_image(
    path: &Path,
    linear_rec2020: &ImageBuf,
    export: &ExportParams,
    data_dir: &Path,
    _source_meta: Option<&SourceMetadata>,
) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let icc_path = data_dir
        .join("icc")
        .join(export.output_color_space.icc_filename());
    let icc_bytes = std::fs::read(&icc_path)
        .with_context(|| format!("missing ICC profile at {}", icc_path.display()))?;

    let encoded = encode_linear_rec2020_to_space(linear_rec2020, export.output_color_space);
    let w = linear_rec2020.width;
    let h = linear_rec2020.height;

    match export.format {
        ExportFormat::Jpeg => {
            let rgb8 = to_u8_rgb(&encoded);
            let mut jpg_buf = Vec::new();
            let mut enc = JpegEncoder::new_with_quality(&mut jpg_buf, export.jpeg_quality);
            enc.encode(&rgb8, w, h, ExtendedColorType::Rgb8)
                .context("JPEG encode failed")?;
            let mut jpeg = Jpeg::from_bytes(jpg_buf.into())
                .map_err(|e| anyhow!("failed to parse encoded JPEG for ICC embedding: {e}"))?;
            jpeg.set_icc_profile(Some(icc_bytes.into()));
            let mut final_bytes = Vec::new();
            jpeg.encoder()
                .write_to(&mut final_bytes)
                .context("failed to write JPEG with ICC")?;
            std::fs::write(path, final_bytes)
                .with_context(|| format!("failed to write {}", path.display()))?;
        }
        ExportFormat::Png8 => {
            let rgb8 = to_u8_rgb(&encoded);
            let mut png_buf = Vec::new();
            let enc = PngEncoder::new_with_quality(
                &mut png_buf,
                CompressionType::Fast,
                FilterType::Adaptive,
            );
            enc.write_image(&rgb8, w, h, ColorType::Rgb8.into())
                .context("PNG8 encode failed")?;
            write_png_with_icc(path, png_buf, icc_bytes)?;
        }
        ExportFormat::Png16 => {
            let rgb16_be = to_u16_be_rgb(&encoded);
            let mut png_buf = Vec::new();
            let enc = PngEncoder::new_with_quality(
                &mut png_buf,
                CompressionType::Fast,
                FilterType::Adaptive,
            );
            enc.write_image(&rgb16_be, w, h, ColorType::Rgb16.into())
                .context("PNG16 encode failed")?;
            write_png_with_icc(path, png_buf, icc_bytes)?;
        }
        ExportFormat::Tiff16 => {
            let rgb16 = to_u16_rgb(&encoded);
            let file = File::create(path)
                .with_context(|| format!("failed to create TIFF {}", path.display()))?;
            let mut encoder = TiffEncoder::new(BufWriter::new(file))
                .context("failed to init TiffEncoder")?;
            let mut img_enc = encoder
                .new_image::<RGB16>(w, h)
                .context("failed to start TIFF RGB16 image")?;
            img_enc
                .encoder()
                .write_tag(TiffTag::Unknown(34675), &icc_bytes[..])
                .context("failed to embed ICC profile tag in TIFF")?;
            img_enc
                .write_data(&rgb16)
                .context("failed to write TIFF RGB16 pixels")?;
        }
    }
    Ok(())
}

fn write_png_with_icc(path: &Path, png_buf: Vec<u8>, icc_bytes: Vec<u8>) -> Result<()> {
    let mut png = Png::from_bytes(png_buf.into())
        .map_err(|e| anyhow!("failed to parse encoded PNG for ICC embedding: {e}"))?;
    png.set_icc_profile(Some(icc_bytes.into()));
    let mut out = Vec::new();
    png.encoder()
        .write_to(&mut out)
        .context("failed to write PNG with ICC")?;
    std::fs::write(path, out).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

fn to_u8_rgb(encoded: &[[f64; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(encoded.len() * 3);
    for px in encoded {
        out.push((px[0] * 255.0).round().clamp(0.0, 255.0) as u8);
        out.push((px[1] * 255.0).round().clamp(0.0, 255.0) as u8);
        out.push((px[2] * 255.0).round().clamp(0.0, 255.0) as u8);
    }
    out
}

fn to_u16_rgb(encoded: &[[f64; 3]]) -> Vec<u16> {
    let mut out = Vec::with_capacity(encoded.len() * 3);
    for px in encoded {
        out.push((px[0] * 65535.0).round().clamp(0.0, 65535.0) as u16);
        out.push((px[1] * 65535.0).round().clamp(0.0, 65535.0) as u16);
        out.push((px[2] * 65535.0).round().clamp(0.0, 65535.0) as u16);
    }
    out
}

fn to_u16_be_rgb(encoded: &[[f64; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(encoded.len() * 6);
    for px in encoded {
        for c in 0..3 {
            let v = (px[c] * 65535.0).round().clamp(0.0, 65535.0) as u16;
            out.extend_from_slice(&v.to_be_bytes());
        }
    }
    out
}
