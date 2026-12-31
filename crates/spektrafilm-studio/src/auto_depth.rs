//! Automatic AI monocular depth estimation for Vintage Bokeh (`Depth Anything V2 Small`, Apache-2.0).
//!
//! Uses `ort` (ONNX Runtime) with `load-dynamic` so Windows MinGW (`x86_64-pc-windows-gnu`) links
//! cleanly without MSVC `.lib` stubs and loads DirectML / CUDA / CoreML dynamically at runtime.
//! Gated behind Cargo feature `auto-depth` so Android (`spektrafilm-ffi`) stays untouched.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use spektrafilm_math::image::ImageBuf;

#[cfg(feature = "auto-depth")]
use crate::vintage_bokeh::DepthEstimator;
use crate::vintage_bokeh::DepthMapBuf;

pub const DEPTH_MODEL_FILENAME: &str = "depth_anything_v2_small_fp16.onnx";
pub const DEPTH_MODEL_URL: &str =
    "https://huggingface.co/onnx-community/depth-anything-v2-small/resolve/main/onnx/model_fp16.onnx";
pub const DEPTH_MODEL_LICENSE: &str = "Apache-2.0 (Depth Anything V2 Small)";

/// Location of the local AI depth model under `<user_dir>/models/`.
pub fn depth_model_path(user_dir: &Path) -> PathBuf {
    user_dir.join("models").join(DEPTH_MODEL_FILENAME)
}

/// Check if the ONNX Runtime shared library (`onnxruntime.dll` / `libonnxruntime.dylib` / `.so`) is discoverable.
pub fn discover_onnxruntime_dylib(user_dir: &Path) -> Option<PathBuf> {
    let lib_name = if cfg!(windows) {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    };

    if let Some(p) = std::env::var_os("ORT_DYLIB_PATH").filter(|v| !v.is_empty()) {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            #[cfg(target_os = "macos")]
            {
                let fw = dir.join("..").join("Frameworks").join(lib_name);
                if fw.is_file() {
                    return Some(fw);
                }
            }
            for cand in [
                dir.join(lib_name),
                dir.join("onnxruntime").join(lib_name),
                dir.join("..").join("Resources").join(lib_name),
            ] {
                if cand.is_file() {
                    return Some(cand);
                }
            }
            let mut anc = dir.to_path_buf();
            for _ in 0..4 {
                let cand = anc.join("packaging").join("onnxruntime").join(lib_name);
                if cand.is_file() {
                    return Some(cand);
                }
                if !anc.pop() {
                    break;
                }
            }
        }
    }

    let user_cand = user_dir.join("models").join(lib_name);
    if user_cand.is_file() {
        return Some(user_cand);
    }
    None
}

/// Ensure the Apache-2.0 Depth Anything V2 Small FP16 ONNX model exists locally, downloading via OS `curl` if missing.
pub fn ensure_depth_model_ready(user_dir: &Path) -> Result<PathBuf> {
    let dst = depth_model_path(user_dir);
    if dst.is_file() && std::fs::metadata(&dst).map(|m| m.len() > 10_000_000).unwrap_or(false) {
        return Ok(dst);
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create model dir {}", parent.display()))?;
    }
    let tmp = dst.with_extension("onnx.part");
    let mut cmd = std::process::Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let status = cmd
        .args(["-fL", "--retry", "3", "--retry-delay", "2", "-sS", "-o"])
        .arg(&tmp)
        .arg(DEPTH_MODEL_URL)
        .status()
        .context("failed to launch curl for Depth Anything V2 Small download")?;
    if !status.success() {
        let _ = std::fs::remove_file(&tmp);
        bail!("failed downloading depth model ({status}) from {DEPTH_MODEL_URL}");
    }
    let len = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
    if len < 10_000_000 {
        let _ = std::fs::remove_file(&tmp);
        bail!("downloaded depth model is unexpectedly small ({len} bytes)");
    }
    std::fs::rename(&tmp, &dst).context("failed moving downloaded depth model into place")?;
    Ok(dst)
}

/// Prepare a normalized NCHW `[1, 3, h, w]` ImageNet tensor with dims snapped to multiples of 14 (`<= 518 px`).
pub fn preprocess_for_depth_anything(linear_rec2020: &ImageBuf, max_edge: u32) -> (usize, usize, Vec<f32>) {
    use spektrafilm_math::colorspace::{
        REC2020_TO_XYZ_F64, XYZ_TO_SRGB_F64, convert_rgb_linear, srgb_encode_f64,
    };
    use spektrafilm_math::precision::to_f64;

    let src_w = linear_rec2020.width.max(1);
    let src_h = linear_rec2020.height.max(1);
    let scale = (max_edge as f32 / src_w.max(src_h) as f32).min(1.0);
    let snap14 = |v: f32| -> usize { ((v / 14.0).round().max(1.0) as usize * 14).max(14) };
    let dst_w = snap14(src_w as f32 * scale);
    let dst_h = snap14(src_h as f32 * scale);

    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const STD: [f32; 3] = [0.229, 0.224, 0.225];
    let plane = dst_w * dst_h;
    let mut tensor = vec![0.0f32; 3 * plane];

    for y in 0..dst_h {
        let sy = ((y as f32 + 0.5) / dst_h as f32 * src_h as f32 - 0.5)
            .clamp(0.0, (src_h - 1) as f32);
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(src_h - 1);
        let fy = sy - y0 as f32;
        for x in 0..dst_w {
            let sx = ((x as f32 + 0.5) / dst_w as f32 * src_w as f32 - 0.5)
                .clamp(0.0, (src_w - 1) as f32);
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(src_w - 1);
            let fx = sx - x0 as f32;
            let p00 = linear_rec2020.get(x0, y0);
            let p10 = linear_rec2020.get(x1, y0);
            let p01 = linear_rec2020.get(x0, y1);
            let p11 = linear_rec2020.get(x1, y1);
            let mut lin = [0.0f64; 3];
            for c in 0..3 {
                let top = to_f64(p00[c]) * (1.0 - fx as f64) + to_f64(p10[c]) * fx as f64;
                let bot = to_f64(p01[c]) * (1.0 - fx as f64) + to_f64(p11[c]) * fx as f64;
                lin[c] = (top * (1.0 - fy as f64) + bot * fy as f64).max(0.0);
            }
            let srgb_lin = convert_rgb_linear(lin, &REC2020_TO_XYZ_F64, &XYZ_TO_SRGB_F64);
            let idx = y * dst_w + x;
            for c in 0..3 {
                let s = srgb_encode_f64(srgb_lin[c].clamp(0.0, 1.0)) as f32;
                tensor[c * plane + idx] = (s - MEAN[c]) / STD[c];
            }
        }
    }
    (dst_w, dst_h, tensor)
}

#[cfg(feature = "auto-depth")]
mod inner {
    use super::*;
    use std::sync::{Mutex, OnceLock};

    use ort::session::Session;
    use ort::value::Tensor;

    static ORT_INIT: OnceLock<std::result::Result<String, String>> = OnceLock::new();

    fn ensure_ort_initialized(dylib_path: Option<&Path>) -> Result<()> {
        let res = ORT_INIT.get_or_init(|| {
            let init_res = if let Some(p) = dylib_path {
                ort::init_from(p)
                    .map_err(|e| e.to_string())
                    .map(|b| b.with_name("laterna_magica").commit())
            } else {
                Ok(ort::init().with_name("laterna_magica").commit())
            };
            match init_res {
                Ok(_) => Ok(dylib_path
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "system".to_string())),
                Err(e) => Err(e),
            }
        });
        match res {
            Ok(_) => Ok(()),
            Err(e) => bail!("ONNX Runtime initialization failed: {e}"),
        }
    }

    pub struct OnnxDepthEstimator {
        session: Mutex<Session>,
        provider_label: String,
    }

    impl OnnxDepthEstimator {
        pub fn load(model_path: &Path, user_dir: &Path) -> Result<Self> {
            let dylib = discover_onnxruntime_dylib(user_dir);
            ensure_ort_initialized(dylib.as_deref())?;

            #[cfg(windows)]
            let try_build = || -> Result<(Session, String)> {
                // Prefer DirectML (NVIDIA/AMD/Intel on Windows), then CUDA, then CPU.
                match (|| -> Result<Session> {
                    let mut b = Session::builder()
                        .map_err(|e| anyhow::anyhow!("{e}"))?
                        .with_execution_providers([
                            ort::execution_providers::DirectMLExecutionProvider::default().build(),
                        ])
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    b.commit_from_file(model_path).map_err(|e| anyhow::anyhow!("{e}"))
                })() {
                    Ok(s) => return Ok((s, "DirectML (GPU)".to_string())),
                    Err(e) => eprintln!("DirectML depth EP unavailable: {e}"),
                }
                match (|| -> Result<Session> {
                    let mut b = Session::builder()
                        .map_err(|e| anyhow::anyhow!("{e}"))?
                        .with_execution_providers([
                            ort::execution_providers::CUDAExecutionProvider::default().build(),
                        ])
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    b.commit_from_file(model_path).map_err(|e| anyhow::anyhow!("{e}"))
                })() {
                    Ok(s) => return Ok((s, "CUDA (GPU)".to_string())),
                    Err(e) => eprintln!("CUDA depth EP unavailable: {e}"),
                }
                let s = Session::builder()
                    .map_err(|e| anyhow::anyhow!("ORT session builder failed: {e}"))?
                    .commit_from_file(model_path)
                    .map_err(|e| anyhow::anyhow!("ORT load model failed: {e}"))?;
                Ok((s, "CPU".to_string()))
            };

            #[cfg(target_os = "macos")]
            let try_build = || -> Result<(Session, String)> {
                match (|| -> Result<Session> {
                    let mut b = Session::builder()
                        .map_err(|e| anyhow::anyhow!("{e}"))?
                        .with_execution_providers([
                            ort::execution_providers::CoreMLExecutionProvider::default().build(),
                        ])
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    b.commit_from_file(model_path).map_err(|e| anyhow::anyhow!("{e}"))
                })() {
                    Ok(s) => return Ok((s, "CoreML (ANE/GPU)".to_string())),
                    Err(e) => eprintln!("CoreML depth EP unavailable: {e}"),
                }
                let s = Session::builder()
                    .map_err(|e| anyhow::anyhow!("ORT session builder failed: {e}"))?
                    .commit_from_file(model_path)
                    .map_err(|e| anyhow::anyhow!("ORT load model failed: {e}"))?;
                Ok((s, "CPU".to_string()))
            };

            #[cfg(all(not(windows), not(target_os = "macos")))]
            let try_build = || -> Result<(Session, String)> {
                let s = Session::builder()
                    .map_err(|e| anyhow::anyhow!("ORT session builder failed: {e}"))?
                    .commit_from_file(model_path)
                    .map_err(|e| anyhow::anyhow!("ORT load model failed: {e}"))?;
                Ok((s, "CPU".to_string()))
            };

            let (session, provider_label) = try_build()?;
            tracing::info!(
                provider = %provider_label,
                model = %model_path.display(),
                "OnnxDepthEstimator initialized"
            );
            Ok(Self {
                session: Mutex::new(session),
                provider_label,
            })
        }

        pub fn provider_label(&self) -> &str {
            &self.provider_label
        }

        pub fn estimate_depth_raw(&self, linear_rec2020: &ImageBuf) -> Result<DepthMapBuf> {
            let (dw, dh, input_vec) = preprocess_for_depth_anything(linear_rec2020, 518);
            let input_tensor = Tensor::from_array(([1usize, 3, dh, dw], input_vec))
                .map_err(|e| anyhow::anyhow!("failed creating ONNX input tensor: {e}"))?;

            let mut sess = self
                .session
                .lock()
                .map_err(|e| anyhow::anyhow!("depth session poisoned: {e}"))?;
            let outputs = sess
                .run(ort::inputs![input_tensor])
                .map_err(|e| anyhow::anyhow!("depth inference failed: {e}"))?;

            let (_name, val) = outputs
                .iter()
                .next()
                .ok_or_else(|| anyhow::anyhow!("depth model produced no output tensor"))?;
            let (shape, data) = val
                .try_extract_tensor::<f32>()
                .map_err(|e| anyhow::anyhow!("failed extracting depth f32 tensor: {e}"))?;

            // Depth Anything outputs `[1, H, W]` or `[1, 1, H, W]`
            let (out_h, out_w) = match shape.len() {
                2 => (shape[0] as usize, shape[1] as usize),
                3 => (shape[1] as usize, shape[2] as usize),
                4 => (shape[2] as usize, shape[3] as usize),
                _ => (dh, dw),
            };
            if out_w == 0 || out_h == 0 || data.len() < out_w * out_h {
                bail!("unexpected depth output shape {:?}", shape);
            }

            let slice = &data[..out_w * out_h];
            let mut min_v = f32::INFINITY;
            let mut max_v = f32::NEG_INFINITY;
            for &v in slice {
                if v.is_finite() {
                    if v < min_v {
                        min_v = v;
                    }
                    if v > max_v {
                        max_v = v;
                    }
                }
            }
            let span = (max_v - min_v).max(1e-6);
            let norm: Vec<f32> = slice
                .iter()
                .map(|&v| {
                    if v.is_finite() {
                        ((v - min_v) / span).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                })
                .collect();

            Ok(DepthMapBuf {
                width: out_w as u32,
                height: out_h as u32,
                data: norm,
            })
        }
    }

    impl DepthEstimator for OnnxDepthEstimator {
        fn estimate_depth(&self, linear_rec2020: &ImageBuf) -> Result<DepthMapBuf> {
            self.estimate_depth_raw(linear_rec2020)
        }
    }
}

#[cfg(feature = "auto-depth")]
pub use inner::OnnxDepthEstimator;

/// True when this binary was compiled with ONNX Runtime AI depth support (`auto-depth` feature).
pub fn is_auto_depth_compiled() -> bool {
    cfg!(feature = "auto-depth")
}

/// High-level helper used by desktop frontends: downloads the Depth Anything V2 Small FP16 model
/// if absent, initializes ONNX Runtime (DirectML/CUDA on Windows, CoreML on macOS, CPU fallback),
/// and returns `(DepthMapBuf, provider_label)`.
pub fn estimate_auto_depth_with_onnx(user_dir: &Path, linear_rec2020: &ImageBuf) -> Result<(DepthMapBuf, String)> {
    #[cfg(feature = "auto-depth")]
    {
        let model_path = ensure_depth_model_ready(user_dir)?;
        let est = OnnxDepthEstimator::load(&model_path, user_dir)?;
        let provider = est.provider_label().to_string();
        let depth = est.estimate_depth_raw(linear_rec2020)?;
        Ok((depth, provider))
    }
    #[cfg(not(feature = "auto-depth"))]
    {
        let _ = (user_dir, linear_rec2020);
        bail!("AI auto-depth feature is not enabled in this build.");
    }
}

/// Convert a `DepthMapBuf` into a clean RGBA heatmap/grayscale preview buffer (`magma`-inspired violet→amber→white).
pub fn depth_map_to_preview_rgba(depth: &DepthMapBuf) -> Vec<u8> {
    let mut out = Vec::with_capacity(depth.data.len() * 4);
    for &v in &depth.data {
        let t = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        // Indigo -> Magenta -> Orange -> Warm White
        let (r, g, b) = if t < 0.35 {
            let k = t / 0.35;
            (0.08 + 0.44 * k, 0.06 + 0.06 * k, 0.22 + 0.44 * k)
        } else if t < 0.72 {
            let k = (t - 0.35) / 0.37;
            (0.52 + 0.44 * k, 0.12 + 0.38 * k, 0.66 - 0.38 * k)
        } else {
            let k = (t - 0.72) / 0.28;
            (0.96 + 0.04 * k, 0.50 + 0.46 * k, 0.28 + 0.64 * k)
        };
        out.push((r * 255.0).round().clamp(0.0, 255.0) as u8);
        out.push((g * 255.0).round().clamp(0.0, 255.0) as u8);
        out.push((b * 255.0).round().clamp(0.0, 255.0) as u8);
        out.push(220);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preprocess_snaps_to_multiple_of_14() {
        let img = ImageBuf::new(2304, 1728);
        let (w, h, data) = preprocess_for_depth_anything(&img, 518);
        assert_eq!(w % 14, 0);
        assert_eq!(h % 14, 0);
        assert!(w <= 518 && h <= 518);
        assert_eq!(data.len(), 3 * w * h);
    }

    #[cfg(feature = "auto-depth")]
    #[test]
    fn real_onnx_depth_inference_if_staged() {
        let model = std::path::PathBuf::from(
            r"C:\Users\LarsJ\.gemini\antigravity\brain\81a5db36-cfd7-4aae-882d-8849670419b2\scratch\models\depth_anything_v2_small_fp16.onnx",
        );
        let photo = std::path::PathBuf::from(
            r"C:\Users\LarsJ\Desktop\Gemini_Generated_Image_82b80ac8c5b0c354.jpeg",
        );
        if !model.is_file() || !photo.is_file() {
            eprintln!("SKIP real_onnx_depth_inference_if_staged: model or photo missing");
            return;
        }
        let pkg_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/onnxruntime");
        let ort_dll = pkg_dir.join("onnxruntime.dll");
        if ort_dll.is_file() {
            unsafe {
                std::env::set_var("ORT_DYLIB_PATH", &ort_dll);
            }
        }
        let loaded = crate::io::load_image(&photo, crate::recipe::WorkingColorSpace::Srgb).unwrap();
        let est = OnnxDepthEstimator::load(&model, Path::new(".")).expect("load OnnxDepthEstimator");
        let depth = est.estimate_depth(&loaded.linear_rec2020).expect("estimate depth");
        let min_v = depth.data.iter().copied().fold(f32::INFINITY, f32::min);
        let max_v = depth.data.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mean_v = depth.data.iter().copied().sum::<f32>() / depth.data.len() as f32;
        eprintln!(
            "AUTO_DEPTH provider={} dims={}x{} min={min_v:.3} max={max_v:.3} mean={mean_v:.3}",
            est.provider_label(),
            depth.width,
            depth.height
        );
        assert!(depth.width >= 100 && depth.height >= 100);
        assert!((max_v - min_v) > 0.5, "degenerate depth map!");
        // Save depth heatmap PNG into scratch for visual inspection
        let rgba = depth_map_to_preview_rgba(&depth);
        let img = image::RgbaImage::from_raw(depth.width, depth.height, rgba).unwrap();
        let _ = img.save(
            r"C:\Users\LarsJ\.gemini\antigravity\brain\81a5db36-cfd7-4aae-882d-8849670419b2\scratch\ai_depth_preview.png",
        );
    }
}
