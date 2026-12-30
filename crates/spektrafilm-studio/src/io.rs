use std::fs::File;
use std::io::{BufWriter, Cursor};
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use exif::{In, Reader as ExifReader, Tag as ExifTag};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ColorType, DynamicImage, ExtendedColorType, ImageEncoder};
use img_parts::ImageICC;
use img_parts::jpeg::{Jpeg, JpegSegment, markers};
use img_parts::png::Png;
use rawler::Orientation as RawOrientation;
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
use tiff::decoder::Decoder as TiffDecoder;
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
    #[serde(skip)]
    pub raw_exif_app1: Option<Vec<u8>>,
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
    let raw_exif_app1 = extract_jpeg_exif_app1(&raw_bytes, &ext);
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
            raw_exif_app1,
        },
        linear_rec2020,
        is_raw: false,
    })
}

fn load_raw_image(path: &Path) -> Result<LoadedImage> {
    let raw = rawler::decode_file(path)
        .map_err(|e| anyhow!("RAW decode failed for {}: {e:?}", path.display()))?;
    let raw_orient = raw.orientation;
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

    let rec2020 = apply_raw_orientation(rec2020, raw_orient);
    let out_w = rec2020.width;
    let out_h = rec2020.height;

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("RAW")
        .to_ascii_uppercase();

    Ok(LoadedImage {
        metadata: SourceMetadata {
            original_width: out_w,
            original_height: out_h,
            format: ext,
            detected_icc: None,
            camera_make,
            camera_model,
            raw_exif_app1: None,
        },
        linear_rec2020: rec2020,
        is_raw: true,
    })
}

/// Apply camera EXIF orientation from `rawler::Orientation` onto a decoded `ImageBuf`.
pub fn apply_raw_orientation(img: ImageBuf, orient: RawOrientation) -> ImageBuf {
    let (w, h) = (img.width, img.height);
    match orient {
        RawOrientation::Normal | RawOrientation::Unknown => img,
        RawOrientation::HorizontalFlip => {
            let mut out = ImageBuf::new(w, h);
            for y in 0..h {
                for x in 0..w {
                    out.set(w - 1 - x, y, img.get(x, y));
                }
            }
            out
        }
        RawOrientation::Rotate180 => {
            let mut out = ImageBuf::new(w, h);
            for y in 0..h {
                for x in 0..w {
                    out.set(w - 1 - x, h - 1 - y, img.get(x, y));
                }
            }
            out
        }
        RawOrientation::VerticalFlip => {
            let mut out = ImageBuf::new(w, h);
            for y in 0..h {
                for x in 0..w {
                    out.set(x, h - 1 - y, img.get(x, y));
                }
            }
            out
        }
        RawOrientation::Transpose => {
            let mut out = ImageBuf::new(h, w);
            for y in 0..h {
                for x in 0..w {
                    out.set(y, x, img.get(x, y));
                }
            }
            out
        }
        RawOrientation::Rotate90 => {
            let mut out = ImageBuf::new(h, w);
            for y in 0..h {
                for x in 0..w {
                    out.set(h - 1 - y, x, img.get(x, y));
                }
            }
            out
        }
        RawOrientation::Transverse => {
            let mut out = ImageBuf::new(h, w);
            for y in 0..h {
                for x in 0..w {
                    out.set(h - 1 - y, w - 1 - x, img.get(x, y));
                }
            }
            out
        }
        RawOrientation::Rotate270 => {
            let mut out = ImageBuf::new(h, w);
            for y in 0..h {
                for x in 0..w {
                    out.set(y, w - 1 - x, img.get(x, y));
                }
            }
            out
        }
    }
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
        "tif" | "tiff" => extract_tiff_icc(bytes),
        _ => None,
    };
    let icc = icc_bytes?;
    classify_icc_profile(&icc)
}

fn extract_tiff_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut dec = TiffDecoder::new(Cursor::new(bytes)).ok()?;
    let val = dec.get_tag(TiffTag::Unknown(34675)).ok()?;
    match val {
        tiff::decoder::ifd::Value::List(list) => {
            let mut out = Vec::with_capacity(list.len());
            for item in list {
                if let tiff::decoder::ifd::Value::Byte(b) = item {
                    out.push(b);
                }
            }
            if out.is_empty() { None } else { Some(out) }
        }
        tiff::decoder::ifd::Value::Byte(b) => Some(vec![b]),
        _ => None,
    }
}

fn extract_jpeg_exif_app1(bytes: &[u8], ext: &str) -> Option<Vec<u8>> {
    if ext != "jpg" && ext != "jpeg" {
        return None;
    }
    let jpeg = Jpeg::from_bytes(bytes.to_vec().into()).ok()?;
    for seg in jpeg.segments() {
        if seg.marker() == markers::APP1 && seg.contents().starts_with(b"Exif\0\0") {
            return Some(seg.contents().to_vec());
        }
    }
    None
}

/// Patch EXIF Orientation tag (0x0112) to 1 (upright) in-place so rotated portrait JPEGs
/// keep camera/date EXIF metadata without double-rotating in viewers.
fn sanitize_exif_orientation_to_1(app1: &[u8]) -> Vec<u8> {
    let mut out = app1.to_vec();
    if out.len() < 14 || !out.starts_with(b"Exif\0\0") {
        return out;
    }
    let tiff = &mut out[6..];
    let little = match &tiff[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return out,
    };
    let read_u16 = |b: &[u8]| -> u16 {
        if little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        }
    };
    let read_u32 = |b: &[u8]| -> u32 {
        if little {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        }
    };
    let ifd0_off = read_u32(&tiff[4..8]) as usize;
    if ifd0_off + 2 > tiff.len() {
        return out;
    }
    let count = read_u16(&tiff[ifd0_off..ifd0_off + 2]) as usize;
    for i in 0..count {
        let entry_off = ifd0_off + 2 + i * 12;
        if entry_off + 12 > tiff.len() {
            break;
        }
        let tag = read_u16(&tiff[entry_off..entry_off + 2]);
        let typ = read_u16(&tiff[entry_off + 2..entry_off + 4]);
        let cnt = read_u32(&tiff[entry_off + 4..entry_off + 8]);
        if tag == 0x0112 && typ == 3 && cnt == 1 {
            let val_bytes = if little { 1u16.to_le_bytes() } else { 1u16.to_be_bytes() };
            tiff[entry_off + 8..entry_off + 10].copy_from_slice(&val_bytes);
            break;
        }
    }
    out
}

/// Classify an ICC profile buffer as `sRGB` or `Adobe RGB (1998)`.
/// Checks explicit sRGB identifiers first so Adobe-authored sRGB profiles (CMM = `ADBE`) are never misclassified.
pub fn classify_icc_profile(icc: &[u8]) -> Option<WorkingColorSpace> {
    let ascii: String = icc
        .iter()
        .filter(|&&b| (0x20..=0x7e).contains(&b))
        .map(|&b| (b as char).to_ascii_lowercase())
        .collect();
    if ascii.contains("srgb") || ascii.contains("iec61966") {
        Some(WorkingColorSpace::Srgb)
    } else if ascii.contains("adobe rgb")
        || ascii.contains("adobergb")
        || ascii.contains("clayrgb")
        || ascii.contains("a98c")
        || ascii.contains("a98 ")
    {
        Some(WorkingColorSpace::AdobeRgb)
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

#[inline]
fn encode_params(space: WorkingColorSpace) -> (&'static [[f64; 3]; 3], fn(f64) -> f64) {
    match space {
        WorkingColorSpace::AdobeRgb => (&XYZ_TO_ADOBE_RGB_F64, adobe_rgb_encode),
        WorkingColorSpace::Srgb => (&XYZ_TO_SRGB_F64, srgb_encode_f64),
    }
}

#[inline]
fn encode_pixel_rec2020(
    px: &[spektrafilm_math::precision::Scalar],
    xyz_to_dst: &[[f64; 3]; 3],
    encode_fn: fn(f64) -> f64,
) -> [f64; 3] {
    let lin = [to_f64(px[0]), to_f64(px[1]), to_f64(px[2])];
    let dst = convert_rgb_linear(lin, &REC2020_TO_XYZ_F64, xyz_to_dst);
    [
        encode_fn(dst[0].clamp(0.0, 1.0)).clamp(0.0, 1.0),
        encode_fn(dst[1].clamp(0.0, 1.0)).clamp(0.0, 1.0),
        encode_fn(dst[2].clamp(0.0, 1.0)).clamp(0.0, 1.0),
    ]
}

/// Convert linear `ITU-R BT.2020` pixels into encoded display RGB (`[0.0, 1.0]`) in `space`.
pub fn encode_linear_rec2020_to_space(
    linear_rec2020: &ImageBuf,
    space: WorkingColorSpace,
) -> Vec<[f64; 3]> {
    let (xyz_to_dst, encode_fn) = encode_params(space);
    linear_rec2020
        .par_pixels()
        .map(|px| encode_pixel_rec2020(px, xyz_to_dst, encode_fn))
        .collect()
}

/// Fused parallel encode of linear `ITU-R BT.2020` directly to packed 8-bit RGB bytes.
pub fn encode_linear_rec2020_to_u8_rgb(
    linear_rec2020: &ImageBuf,
    space: WorkingColorSpace,
) -> Vec<u8> {
    let (xyz_to_dst, encode_fn) = encode_params(space);
    let n_px = linear_rec2020.data.len() / 3;
    let mut out = vec![0u8; n_px * 3];
    out.par_chunks_exact_mut(3)
        .zip(linear_rec2020.data.par_chunks_exact(3))
        .for_each(|(dst, src)| {
            let e = encode_pixel_rec2020(src, xyz_to_dst, encode_fn);
            dst[0] = (e[0] * 255.0).round().clamp(0.0, 255.0) as u8;
            dst[1] = (e[1] * 255.0).round().clamp(0.0, 255.0) as u8;
            dst[2] = (e[2] * 255.0).round().clamp(0.0, 255.0) as u8;
        });
    out
}

/// Fused parallel encode of linear `ITU-R BT.2020` directly to packed 8-bit RGBA bytes (alpha = 255).
pub fn encode_linear_rec2020_to_u8_rgba(
    linear_rec2020: &ImageBuf,
    space: WorkingColorSpace,
) -> Vec<u8> {
    let (xyz_to_dst, encode_fn) = encode_params(space);
    let n_px = linear_rec2020.data.len() / 3;
    let mut out = vec![255u8; n_px * 4];
    out.par_chunks_exact_mut(4)
        .zip(linear_rec2020.data.par_chunks_exact(3))
        .for_each(|(dst, src)| {
            let e = encode_pixel_rec2020(src, xyz_to_dst, encode_fn);
            dst[0] = (e[0] * 255.0).round().clamp(0.0, 255.0) as u8;
            dst[1] = (e[1] * 255.0).round().clamp(0.0, 255.0) as u8;
            dst[2] = (e[2] * 255.0).round().clamp(0.0, 255.0) as u8;
            dst[3] = 255;
        });
    out
}

/// Fused parallel encode of linear `ITU-R BT.2020` directly to packed 16-bit RGB samples.
pub fn encode_linear_rec2020_to_u16_rgb(
    linear_rec2020: &ImageBuf,
    space: WorkingColorSpace,
) -> Vec<u16> {
    let (xyz_to_dst, encode_fn) = encode_params(space);
    let n_px = linear_rec2020.data.len() / 3;
    let mut out = vec![0u16; n_px * 3];
    out.par_chunks_exact_mut(3)
        .zip(linear_rec2020.data.par_chunks_exact(3))
        .for_each(|(dst, src)| {
            let e = encode_pixel_rec2020(src, xyz_to_dst, encode_fn);
            dst[0] = (e[0] * 65535.0).round().clamp(0.0, 65535.0) as u16;
            dst[1] = (e[1] * 65535.0).round().clamp(0.0, 65535.0) as u16;
            dst[2] = (e[2] * 65535.0).round().clamp(0.0, 65535.0) as u16;
        });
    out
}

/// Fused parallel encode of linear `ITU-R BT.2020` directly to native-endian 16-bit RGB bytes (for `Png16`).
pub fn encode_linear_rec2020_to_u16_ne_bytes(
    linear_rec2020: &ImageBuf,
    space: WorkingColorSpace,
) -> Vec<u8> {
    let (xyz_to_dst, encode_fn) = encode_params(space);
    let n_px = linear_rec2020.data.len() / 3;
    let mut out = vec![0u8; n_px * 6];
    out.par_chunks_exact_mut(6)
        .zip(linear_rec2020.data.par_chunks_exact(3))
        .for_each(|(dst, src)| {
            let e = encode_pixel_rec2020(src, xyz_to_dst, encode_fn);
            for c in 0..3 {
                let v = (e[c] * 65535.0).round().clamp(0.0, 65535.0) as u16;
                dst[c * 2..c * 2 + 2].copy_from_slice(&v.to_ne_bytes());
            }
        });
    out
}

/// Fused parallel encode of linear `ITU-R BT.2020` directly to little-endian 16-bit RGB bytes (`rgb48le`).
pub fn encode_linear_rec2020_to_u16_le_bytes(
    linear_rec2020: &ImageBuf,
    space: WorkingColorSpace,
) -> Vec<u8> {
    let (xyz_to_dst, encode_fn) = encode_params(space);
    let n_px = linear_rec2020.data.len() / 3;
    let mut out = vec![0u8; n_px * 6];
    out.par_chunks_exact_mut(6)
        .zip(linear_rec2020.data.par_chunks_exact(3))
        .for_each(|(dst, src)| {
            let e = encode_pixel_rec2020(src, xyz_to_dst, encode_fn);
            for c in 0..3 {
                let v = (e[c] * 65535.0).round().clamp(0.0, 65535.0) as u16;
                dst[c * 2..c * 2 + 2].copy_from_slice(&v.to_le_bytes());
            }
        });
    out
}

/// Save `linear_rec2020` at 100% original resolution with embedded Adobe RGB or sRGB ICC profile.
pub fn save_image(
    path: &Path,
    linear_rec2020: &ImageBuf,
    export: &ExportParams,
    data_dir: &Path,
    source_meta: Option<&SourceMetadata>,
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

    let w = linear_rec2020.width;
    let h = linear_rec2020.height;

    match export.format {
        ExportFormat::Jpeg => {
            let rgb8 = encode_linear_rec2020_to_u8_rgb(linear_rec2020, export.output_color_space);
            let mut jpg_buf = Vec::new();
            let mut enc = JpegEncoder::new_with_quality(&mut jpg_buf, export.jpeg_quality);
            enc.encode(&rgb8, w, h, ExtendedColorType::Rgb8)
                .context("JPEG encode failed")?;
            let mut jpeg = Jpeg::from_bytes(jpg_buf.into())
                .map_err(|e| anyhow!("failed to parse encoded JPEG for ICC embedding: {e}"))?;
            if let Some(exif_app1) = source_meta.and_then(|m| m.raw_exif_app1.as_deref()) {
                let sanitized = sanitize_exif_orientation_to_1(exif_app1);
                jpeg.segments_mut().insert(
                    1,
                    JpegSegment::new_with_contents(markers::APP1, sanitized.into()),
                );
            }
            jpeg.set_icc_profile(Some(icc_bytes.into()));
            let mut final_bytes = Vec::new();
            jpeg.encoder()
                .write_to(&mut final_bytes)
                .context("failed to write JPEG with ICC")?;
            std::fs::write(path, final_bytes)
                .with_context(|| format!("failed to write {}", path.display()))?;
        }
        ExportFormat::Png8 => {
            let rgb8 = encode_linear_rec2020_to_u8_rgb(linear_rec2020, export.output_color_space);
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
            // `image::codecs::png::PngEncoder` expects native-endian u16 bytes and handles big-endian PNG wire conversion internally.
            let rgb16_ne =
                encode_linear_rec2020_to_u16_ne_bytes(linear_rec2020, export.output_color_space);
            let mut png_buf = Vec::new();
            let enc = PngEncoder::new_with_quality(
                &mut png_buf,
                CompressionType::Fast,
                FilterType::Adaptive,
            );
            enc.write_image(&rgb16_ne, w, h, ColorType::Rgb16.into())
                .context("PNG16 encode failed")?;
            write_png_with_icc(path, png_buf, icc_bytes)?;
        }
        ExportFormat::Tiff16 => {
            let rgb16 = encode_linear_rec2020_to_u16_rgb(linear_rec2020, export.output_color_space);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fused_parallel_encoders_match_reference_bit_for_bit() {
        let mut img = ImageBuf::new(16, 12);
        for y in 0..12u32 {
            for x in 0..16u32 {
                img.set(
                    x,
                    y,
                    [
                        from_f64((x as f64) / 15.0 * 1.1),
                        from_f64((y as f64) / 11.0 * 0.9),
                        from_f64(((x + y) as f64) / 26.0 * 0.8),
                    ],
                );
            }
        }
        for space in [WorkingColorSpace::Srgb, WorkingColorSpace::AdobeRgb] {
            let ref_enc = encode_linear_rec2020_to_space(&img, space);
            let ref_u8: Vec<u8> = ref_enc
                .iter()
                .flat_map(|px| px.map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8))
                .collect();
            let ref_rgba: Vec<u8> = ref_enc
                .iter()
                .flat_map(|px| {
                    [
                        (px[0] * 255.0).round().clamp(0.0, 255.0) as u8,
                        (px[1] * 255.0).round().clamp(0.0, 255.0) as u8,
                        (px[2] * 255.0).round().clamp(0.0, 255.0) as u8,
                        255u8,
                    ]
                })
                .collect();
            let ref_u16: Vec<u16> = ref_enc
                .iter()
                .flat_map(|px| px.map(|c| (c * 65535.0).round().clamp(0.0, 65535.0) as u16))
                .collect();
            let ref_u16_ne: Vec<u8> = ref_u16.iter().flat_map(|v| v.to_ne_bytes()).collect();
            let ref_u16_le: Vec<u8> = ref_u16.iter().flat_map(|v| v.to_le_bytes()).collect();

            assert_eq!(encode_linear_rec2020_to_u8_rgb(&img, space), ref_u8);
            assert_eq!(encode_linear_rec2020_to_u8_rgba(&img, space), ref_rgba);
            assert_eq!(encode_linear_rec2020_to_u16_rgb(&img, space), ref_u16);
            assert_eq!(encode_linear_rec2020_to_u16_ne_bytes(&img, space), ref_u16_ne);
            assert_eq!(encode_linear_rec2020_to_u16_le_bytes(&img, space), ref_u16_le);
        }
    }
}
