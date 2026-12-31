use std::fs::File;
use std::io::{BufWriter, Cursor};
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use exif::{In, Reader as ExifReader, Tag as ExifTag};
use image::codecs::bmp::BmpEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::webp::WebPEncoder;
use image::{ColorType, DynamicImage, ExtendedColorType, ImageEncoder, ImageReader, Limits};
use img_parts::ImageICC;
use img_parts::jpeg::{Jpeg, JpegSegment, markers};
use img_parts::png::Png;
use rawler::Orientation as RawOrientation;
use rawler::imgop::develop::{Intermediate, ProcessingStep, RawDevelop};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spektrafilm_math::colorspace::{
    ADOBE_RGB_TO_XYZ_F64, DISPLAY_P3_TO_XYZ_F64, REC2020_TO_XYZ_F64, SRGB_TO_XYZ_F64,
    XYZ_TO_ADOBE_RGB_F64, XYZ_TO_DISPLAY_P3_F64, XYZ_TO_REC2020_F64, XYZ_TO_SRGB_F64,
    adobe_rgb_decode, adobe_rgb_encode, convert_rgb_linear, srgb_decode_f64, srgb_encode_f64,
};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};
use tiff::decoder::Decoder as TiffDecoder;
use tiff::encoder::TiffEncoder;
use tiff::encoder::colortype::{RGB8, RGB16};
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
            | "srf"
            | "sr2"
            | "cr2"
            | "cr3"
            | "crw"
            | "nef"
            | "nrw"
            | "orf"
            | "ori"
            | "raf"
            | "pef"
            | "ptx"
            | "srw"
            | "iiq"
            | "3fr"
            | "fff"
            | "erf"
            | "mef"
            | "mrw"
            | "rwl"
            | "x3f"
            | "gpr"
            | "kdc"
            | "dcr"
            | "mos"
            | "mdc"
            | "bay"
            | "cap"
            | "raw"
            | "ari"
    )
}

pub fn is_known_image_extension(ext: &str) -> bool {
    matches!(
        ext,
        "jpg"
            | "jpeg"
            | "jpe"
            | "jfif"
            | "png"
            | "tif"
            | "tiff"
            | "webp"
            | "avif"
            | "heic"
            | "heif"
            | "jxl"
            | "exr"
            | "hdr"
            | "bmp"
            | "gif"
            | "tga"
            | "qoi"
            | "psd"
            | "jp2"
            | "j2k"
            | "dpx"
            | "pnm"
            | "ppm"
            | "pgm"
            | "pbm"
            | "ico"
            | "pcx"
            | "sgi"
    )
}

/// High-pixel decoding limits suitable for 96–100+ MP 16-bit images.
fn high_res_image_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    limits.max_alloc = Some(2 * 1024 * 1024 * 1024); // 2 GiB
    limits
}

/// Load a camera RAW, OpenEXR, JPEG XL, modern/legacy raster image (JPG/PNG/TIFF/WebP/BMP/GIF/HDR/QOI/TGA/PNM/ICO),
/// or desktop FFmpeg-decoded still (HEIC/HEIF/AVIF/PSD/JP2/DPX/...) into linear `ITU-R BT.2020` RGB.
/// Applies EXIF Orientation automatically and auto-detects embedded ICC color spaces.
pub fn load_image(path: &Path, fallback_space: WorkingColorSpace) -> Result<LoadedImage> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_else(|| "unknown".to_string());

    if is_raw_extension(path) {
        match load_raw_image(path) {
            Ok(img) => return Ok(img),
            Err(raw_err) => {
                #[cfg(not(target_os = "android"))]
                {
                    if let Ok(fallback_img) = load_image_via_ffmpeg(path, &ext, true) {
                        tracing::warn!("rawler failed on {}, used FFmpeg fallback: {raw_err:#}", path.display());
                        return Ok(fallback_img);
                    }
                }
                return Err(raw_err);
            }
        }
    }

    if ext == "exr" {
        return load_exr_image(path);
    }

    if ext == "jxl" {
        match load_jxl_image(path, fallback_space) {
            Ok(img) => return Ok(img),
            Err(jxl_err) => {
                #[cfg(not(target_os = "android"))]
                {
                    if let Ok(img) = load_image_via_ffmpeg(path, &ext, false) {
                        tracing::warn!("jxl-oxide failed on {}, used FFmpeg fallback: {jxl_err:#}", path.display());
                        return Ok(img);
                    }
                }
                return Err(jxl_err);
            }
        }
    }

    let raw_bytes = std::fs::read(path)
        .with_context(|| format!("failed to read image file {}", path.display()))?;

    let detected_icc = detect_icc_from_bytes(&raw_bytes, &ext);
    let raw_exif_app1 = extract_jpeg_exif_app1(&raw_bytes, &ext);
    let (orientation, camera_make, camera_model) = parse_exif_info(&raw_bytes);

    let reader_res = ImageReader::new(Cursor::new(&raw_bytes))
        .with_guessed_format()
        .map_err(|e| anyhow!("format guess failed for {}: {e}", path.display()))
        .and_then(|mut r| {
            r.limits(high_res_image_limits());
            r.decode()
                .with_context(|| format!("failed to decode image {}", path.display()))
        });

    match reader_res {
        Ok(dyn_img) => {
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
        Err(img_err) => {
            #[cfg(not(target_os = "android"))]
            {
                if let Ok(mut img) = load_image_via_ffmpeg(path, &ext, false) {
                    if img.metadata.camera_make.is_none() {
                        img.metadata.camera_make = camera_make;
                    }
                    if img.metadata.camera_model.is_none() {
                        img.metadata.camera_model = camera_model;
                    }
                    if img.metadata.detected_icc.is_none() {
                        img.metadata.detected_icc = detected_icc;
                    }
                    img.metadata.raw_exif_app1 = raw_exif_app1;
                    return Ok(img);
                }
            }
            Err(img_err)
        }
    }
}

fn load_exr_image(path: &Path) -> Result<LoadedImage> {
    use exr::prelude::*;
    let img = read_first_rgba_layer_from_file(
        path,
        |res, _| {
            let w = res.x();
            let h = res.y();
            ImageBuf::new(w as u32, h as u32)
        },
        |buf, pos, (r, g, b, _a): (f32, f32, f32, f32)| {
            let lin = [
                if r.is_finite() { r.max(0.0) as f64 } else { 0.0 },
                if g.is_finite() { g.max(0.0) as f64 } else { 0.0 },
                if b.is_finite() { b.max(0.0) as f64 } else { 0.0 },
            ];
            let rec = convert_rgb_linear(lin, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64);
            buf.set(
                pos.x() as u32,
                pos.y() as u32,
                [
                    from_f64(rec[0].max(0.0)),
                    from_f64(rec[1].max(0.0)),
                    from_f64(rec[2].max(0.0)),
                ],
            );
        },
    )
    .with_context(|| format!("failed to decode OpenEXR {}", path.display()))?;
    let linear_rec2020 = img.layer_data.channel_data.pixels;
    Ok(LoadedImage {
        metadata: SourceMetadata {
            original_width: linear_rec2020.width,
            original_height: linear_rec2020.height,
            format: "EXR".to_string(),
            detected_icc: Some(WorkingColorSpace::Srgb),
            camera_make: None,
            camera_model: None,
            raw_exif_app1: None,
        },
        linear_rec2020,
        is_raw: false,
    })
}

fn load_jxl_image(path: &Path, fallback_space: WorkingColorSpace) -> Result<LoadedImage> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("failed to read JXL {}", path.display()))?;
    let jxl = jxl_oxide::JxlImage::builder()
        .read(Cursor::new(&bytes))
        .map_err(|e| anyhow!("JXL decode failed for {}: {e}", path.display()))?;
    let render = jxl
        .render_frame(0)
        .map_err(|e| anyhow!("JXL render failed for {}: {e}", path.display()))?;
    let fb = render.image_all_channels();
    let w = fb.width() as u32;
    let h = fb.height() as u32;
    let ch = fb.channels();
    let buf = fb.buf();
    let detected_icc = classify_icc_profile(&jxl.rendered_icc());
    let space = detected_icc.unwrap_or(fallback_space);
    let (src_to_xyz, decode_fn): (&[[f64; 3]; 3], fn(f64) -> f64) = match space {
        WorkingColorSpace::AdobeRgb => (&ADOBE_RGB_TO_XYZ_F64, adobe_rgb_decode),
        WorkingColorSpace::Srgb => (&SRGB_TO_XYZ_F64, srgb_decode_f64),
        WorkingColorSpace::DisplayP3 => (&DISPLAY_P3_TO_XYZ_F64, srgb_decode_f64),
    };
    let mut out = ImageBuf::new(w, h);
    let stride = ch.max(1);
    out.data
        .par_chunks_exact_mut(3)
        .enumerate()
        .for_each(|(i, dst)| {
            let base = i * stride;
            let r32 = buf.get(base).copied().unwrap_or(0.0);
            let g = buf.get(base + usize::from(ch > 1)).copied().unwrap_or(r32) as f64;
            let b = buf.get(base + usize::from(ch > 2) * 2).copied().unwrap_or(r32) as f64;
            let r = r32 as f64;
            let lin = [decode_fn(r.max(0.0)), decode_fn(g.max(0.0)), decode_fn(b.max(0.0))];
            let rec = convert_rgb_linear(lin, src_to_xyz, &XYZ_TO_REC2020_F64);
            dst[0] = from_f64(rec[0].max(0.0));
            dst[1] = from_f64(rec[1].max(0.0));
            dst[2] = from_f64(rec[2].max(0.0));
        });
    Ok(LoadedImage {
        metadata: SourceMetadata {
            original_width: w,
            original_height: h,
            format: "JXL".to_string(),
            detected_icc,
            camera_make: None,
            camera_model: None,
            raw_exif_app1: None,
        },
        linear_rec2020: out,
        is_raw: false,
    })
}

#[cfg(not(target_os = "android"))]
pub(crate) fn discover_ffmpeg_pair() -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    let (ff_name, fp_name) = if cfg!(windows) {
        ("ffmpeg.exe", "ffprobe.exe")
    } else {
        ("ffmpeg", "ffprobe")
    };
    let check = |dir: &Path| -> Option<(std::path::PathBuf, std::path::PathBuf)> {
        let ff = dir.join(ff_name);
        let fp = dir.join(fp_name);
        if ff.is_file() && fp.is_file() {
            Some((ff, fp))
        } else {
            None
        }
    };
    if let Some(dir) = std::env::var_os("SPEKTRAFILM_FFMPEG_DIR").filter(|d| !d.is_empty()) {
        if let Some(pair) = check(Path::new(&dir)) {
            return Some(pair);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for cand in [
                dir.to_path_buf(),
                dir.join("ffmpeg"),
                dir.join("ffmpeg").join("bin"),
                dir.join("..").join("Resources").join("ffmpeg"),
            ] {
                if let Some(pair) = check(&cand) {
                    return Some(pair);
                }
            }
            let mut anc = dir.to_path_buf();
            for _ in 0..4 {
                if let Some(pair) = check(&anc.join("packaging").join("ffmpeg")) {
                    return Some(pair);
                }
                if !anc.pop() {
                    break;
                }
            }
        }
    }
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            if let Some(pair) = check(&dir) {
                return Some(pair);
            }
        }
    }
    #[cfg(target_os = "macos")]
    for cand in ["/opt/homebrew/bin", "/usr/local/bin"] {
        if let Some(pair) = check(Path::new(cand)) {
            return Some(pair);
        }
    }
    None
}

#[cfg(not(target_os = "android"))]
fn hidden_cmd(bin: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

#[cfg(not(target_os = "android"))]
fn load_image_via_ffmpeg(path: &Path, ext: &str, is_raw: bool) -> Result<LoadedImage> {
    let (ffmpeg, ffprobe) =
        discover_ffmpeg_pair().ok_or_else(|| anyhow!("FFmpeg not found for image fallback"))?;
    let probe_out = hidden_cmd(&ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,color_primaries",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .context("ffprobe image probe failed")?;
    if !probe_out.status.success() {
        return Err(anyhow!("ffprobe failed on {}", path.display()));
    }
    let val: serde_json::Value = serde_json::from_slice(&probe_out.stdout)?;
    let stream = val["streams"]
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| anyhow!("no video/image stream in {}", path.display()))?;
    let w = stream["width"].as_u64().unwrap_or(0) as u32;
    let h = stream["height"].as_u64().unwrap_or(0) as u32;
    if w == 0 || h == 0 {
        return Err(anyhow!("invalid dimensions {w}x{h} for {}", path.display()));
    }
    let expected_bytes = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(6))
        .ok_or_else(|| anyhow!("image byte size overflow"))?;
    let dec_out = hidden_cmd(&ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb48le",
            "pipe:1",
        ])
        .output()
        .context("ffmpeg image decode failed")?;
    if !dec_out.status.success() || dec_out.stdout.len() != expected_bytes {
        return Err(anyhow!(
            "ffmpeg image decode mismatch for {}: got {} / {} bytes ({})",
            path.display(),
            dec_out.stdout.len(),
            expected_bytes,
            String::from_utf8_lossy(&dec_out.stderr)
        ));
    }
    let primaries = stream["color_primaries"].as_str().unwrap_or("").to_ascii_lowercase();
    let (src_to_xyz, detected_icc) = if primaries.contains("2020") {
        (&REC2020_TO_XYZ_F64, None)
    } else if primaries.contains("smpte432") || primaries.contains("p3") {
        (&DISPLAY_P3_TO_XYZ_F64, Some(WorkingColorSpace::DisplayP3))
    } else {
        (&SRGB_TO_XYZ_F64, None)
    };
    let mut rec2020 = ImageBuf::new(w, h);
    rec2020
        .data
        .par_chunks_exact_mut(3)
        .zip(dec_out.stdout.par_chunks_exact(6))
        .for_each(|(dst, src)| {
            let inv = 1.0 / 65535.0;
            let r = srgb_decode_f64(u16::from_le_bytes([src[0], src[1]]) as f64 * inv);
            let g = srgb_decode_f64(u16::from_le_bytes([src[2], src[3]]) as f64 * inv);
            let b = srgb_decode_f64(u16::from_le_bytes([src[4], src[5]]) as f64 * inv);
            let rec = convert_rgb_linear([r, g, b], src_to_xyz, &XYZ_TO_REC2020_F64);
            dst[0] = from_f64(rec[0].max(0.0));
            dst[1] = from_f64(rec[1].max(0.0));
            dst[2] = from_f64(rec[2].max(0.0));
        });
    Ok(LoadedImage {
        metadata: SourceMetadata {
            original_width: w,
            original_height: h,
            format: ext.to_uppercase(),
            detected_icc,
            camera_make: None,
            camera_model: None,
            raw_exif_app1: None,
        },
        linear_rec2020: rec2020,
        is_raw,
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
    if ascii.contains("display p3")
        || ascii.contains("displayp3")
        || ascii.contains("p3-d65")
        || ascii.contains("p3 d65")
        || ascii.contains("dci-p3")
        || ascii.contains("sp3")
        || ascii.contains("p3c")
    {
        Some(WorkingColorSpace::DisplayP3)
    } else if ascii.contains("srgb") || ascii.contains("iec61966") {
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
        WorkingColorSpace::DisplayP3 => (&DISPLAY_P3_TO_XYZ_F64, srgb_decode_f64),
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
        WorkingColorSpace::DisplayP3 => (&XYZ_TO_DISPLAY_P3_F64, srgb_encode_f64),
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
        ExportFormat::Tiff8 => {
            let rgb8 = encode_linear_rec2020_to_u8_rgb(linear_rec2020, export.output_color_space);
            let file = File::create(path)
                .with_context(|| format!("failed to create TIFF {}", path.display()))?;
            let mut encoder = TiffEncoder::new(BufWriter::new(file))
                .context("failed to init TiffEncoder")?;
            let mut img_enc = encoder
                .new_image::<RGB8>(w, h)
                .context("failed to start TIFF RGB8 image")?;
            img_enc
                .encoder()
                .write_tag(TiffTag::Unknown(34675), &icc_bytes[..])
                .context("failed to embed ICC profile tag in TIFF")?;
            img_enc
                .write_data(&rgb8)
                .context("failed to write TIFF RGB8 pixels")?;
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
        ExportFormat::WebpLossless => {
            let rgb8 = encode_linear_rec2020_to_u8_rgb(linear_rec2020, export.output_color_space);
            let mut webp_buf = Vec::new();
            let enc = WebPEncoder::new_lossless(&mut webp_buf);
            enc.encode(&rgb8, w, h, ExtendedColorType::Rgb8)
                .context("WebP lossless encode failed")?;
            std::fs::write(path, webp_buf)
                .with_context(|| format!("failed to write {}", path.display()))?;
        }
        ExportFormat::Webp => {
            #[cfg(not(target_os = "android"))]
            if save_still_via_ffmpeg(
                path,
                linear_rec2020,
                export.output_color_space,
                "libwebp",
                &["-quality", &export.jpeg_quality.clamp(1, 100).to_string()],
            )
            .is_ok()
            {
                return Ok(());
            }
            // Fallback to pure-Rust lossless WebP if FFmpeg is unavailable
            let rgb8 = encode_linear_rec2020_to_u8_rgb(linear_rec2020, export.output_color_space);
            let mut webp_buf = Vec::new();
            WebPEncoder::new_lossless(&mut webp_buf)
                .encode(&rgb8, w, h, ExtendedColorType::Rgb8)
                .context("WebP fallback encode failed")?;
            std::fs::write(path, webp_buf)
                .with_context(|| format!("failed to write {}", path.display()))?;
        }
        ExportFormat::Avif => {
            #[cfg(target_os = "android")]
            return Err(anyhow!("AVIF export requires desktop FFmpeg encoder"));
            #[cfg(not(target_os = "android"))]
            {
                let crf = ((100u32.saturating_sub(export.jpeg_quality.clamp(40, 100) as u32)) * 50 / 60).clamp(8, 50);
                let crf_str = crf.to_string();
                let res = save_still_via_ffmpeg(
                    path,
                    linear_rec2020,
                    export.output_color_space,
                    "libaom-av1",
                    &["-still-picture", "1", "-cpu-used", "6", "-crf", &crf_str, "-pix_fmt", "yuv444p"],
                );
                if let Err(err) = res {
                    let msg = err.to_string();
                    if msg.contains("still-picture") {
                        save_still_via_ffmpeg(
                            path,
                            linear_rec2020,
                            export.output_color_space,
                            "libaom-av1",
                            &["-cpu-used", "6", "-crf", &crf_str, "-pix_fmt", "yuv444p"],
                        )?;
                    } else {
                        return Err(err);
                    }
                }
            }
        }
        ExportFormat::Jxl => {
            #[cfg(target_os = "android")]
            return Err(anyhow!("JPEG XL export requires desktop FFmpeg encoder"));
            #[cfg(not(target_os = "android"))]
            {
                let dist = ((100.0 - export.jpeg_quality.clamp(40, 100) as f32) / 100.0 * 4.0).clamp(0.0, 4.0);
                save_still_via_ffmpeg(
                    path,
                    linear_rec2020,
                    export.output_color_space,
                    "libjxl",
                    &["-distance", &format!("{dist:.2}"), "-effort", "5"],
                )?;
            }
        }
        ExportFormat::Exr => {
            use exr::prelude::*;
            let src = linear_rec2020;
            write_rgb_file(path, w as usize, h as usize, |x, y| {
                let px = src.get(x as u32, y as u32);
                let lin_2020 = [to_f64(px[0]), to_f64(px[1]), to_f64(px[2])];
                let lin_srgb = convert_rgb_linear(lin_2020, &REC2020_TO_XYZ_F64, &XYZ_TO_SRGB_F64);
                (
                    lin_srgb[0].max(0.0) as f32,
                    lin_srgb[1].max(0.0) as f32,
                    lin_srgb[2].max(0.0) as f32,
                )
            })
            .with_context(|| format!("OpenEXR write failed for {}", path.display()))?;
        }
        ExportFormat::Bmp => {
            let rgb8 = encode_linear_rec2020_to_u8_rgb(linear_rec2020, export.output_color_space);
            let mut bmp_buf = Vec::new();
            BmpEncoder::new(&mut bmp_buf)
                .encode(&rgb8, w, h, ExtendedColorType::Rgb8)
                .context("BMP encode failed")?;
            std::fs::write(path, bmp_buf)
                .with_context(|| format!("failed to write {}", path.display()))?;
        }
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn save_still_via_ffmpeg(
    path: &Path,
    linear_rec2020: &ImageBuf,
    space: WorkingColorSpace,
    codec: &str,
    extra: &[&str],
) -> Result<()> {
    use std::io::Write;
    let (ffmpeg, _) =
        discover_ffmpeg_pair().ok_or_else(|| anyhow!("FFmpeg not found for {codec} export"))?;
    let w = linear_rec2020.width;
    let h = linear_rec2020.height;
    let raw = encode_linear_rec2020_to_u16_le_bytes(linear_rec2020, space);
    let mut cmd = hidden_cmd(&ffmpeg);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb48le",
        "-s",
    ])
    .arg(format!("{w}x{h}"))
    .args(["-i", "pipe:0", "-frames:v", "1", "-c:v", codec]);
    for a in extra {
        cmd.arg(a);
    }
    cmd.arg(path)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to launch FFmpeg {codec} encoder"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&raw)
            .with_context(|| format!("failed piping image to FFmpeg {codec}"))?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(anyhow!(
            "FFmpeg {codec} export failed ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        ));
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

    #[test]
    fn universal_export_formats_roundtrip() {
        let mut img = ImageBuf::new(24, 16);
        for y in 0..16u32 {
            for x in 0..24u32 {
                img.set(
                    x,
                    y,
                    [
                        from_f64((x as f64) / 23.0),
                        from_f64((y as f64) / 15.0),
                        from_f64(0.35),
                    ],
                );
            }
        }
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let tmp_dir = std::env::temp_dir().join(format!("lm_io_roundtrip_{}", std::process::id()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let mut formats = vec![
            ExportFormat::Jpeg,
            ExportFormat::Png8,
            ExportFormat::Png16,
            ExportFormat::Tiff8,
            ExportFormat::Tiff16,
            ExportFormat::Webp,
            ExportFormat::WebpLossless,
            ExportFormat::Exr,
            ExportFormat::Bmp,
        ];
        if let Some((ff_bin, _)) = discover_ffmpeg_pair() {
            let enc_out = std::process::Command::new(ff_bin)
                .args(["-hide_banner", "-encoders"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .unwrap_or_default();
            if enc_out.contains("libaom-av1") {
                formats.push(ExportFormat::Avif);
            }
            if enc_out.contains("libjxl") {
                formats.push(ExportFormat::Jxl);
            }
        }
        for fmt in formats {
            let out_path = tmp_dir.join(format!("sample_{}.{}", fmt.cli_name(), fmt.extension()));
            let export = ExportParams {
                format: fmt,
                jpeg_quality: 90,
                output_color_space: WorkingColorSpace::Srgb,
                ..ExportParams::default()
            };
            save_image(&out_path, &img, &export, &data_dir, None)
                .unwrap_or_else(|e| panic!("save_image failed for {:?}: {e:#}", fmt));
            let loaded = load_image(&out_path, WorkingColorSpace::Srgb)
                .unwrap_or_else(|e| panic!("load_image failed for {:?}: {e:#}", fmt));
            assert_eq!(loaded.linear_rec2020.width, 24, "{:?}", fmt);
            assert_eq!(loaded.linear_rec2020.height, 16, "{:?}", fmt);
        }
        // Verify Display P3 ICC embed & round-trip detection
        let p3_path = tmp_dir.join("sample_p3.png");
        let p3_export = ExportParams {
            format: ExportFormat::Png8,
            output_color_space: WorkingColorSpace::DisplayP3,
            ..ExportParams::default()
        };
        save_image(&p3_path, &img, &p3_export, &data_dir, None).unwrap();
        let p3_loaded = load_image(&p3_path, WorkingColorSpace::Srgb).unwrap();
        assert_eq!(p3_loaded.metadata.detected_icc, Some(WorkingColorSpace::DisplayP3));
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
