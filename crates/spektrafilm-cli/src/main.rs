mod mcp;

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::json;
use spektrafilm_core::params::RuntimeParams;
use spektrafilm_core::pipeline::Pipeline;
use spektrafilm_core::profile;
use spektrafilm_lut::LutColorSpace;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    DepthMapBuf, ExportBackend, ReferenceMatchOptions, ReferenceTransferControls, StudioEngine,
    StudioRecipe, UserStore, WorkingColorSpace, analyze_reference_image, compose_matched_recipe,
    inspect_image, load_image as studio_load_image, match_reference_look,
};
use spektrafilm_video::{
    AudioMode, ClipRange, EncodeConfig, TemporalParams, VideoRenderConfig, probe_video_file,
    render_video_file,
};

#[derive(Parser)]
#[command(
    name = "spektrafilm",
    about = "Physically-based spectral film emulation"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Process an image through the film simulation pipeline.
    Process {
        /// Input image (TIFF, EXR, or PNG).
        input: PathBuf,
        /// Output image path.
        #[arg(short, long)]
        output: PathBuf,
        /// Film stock name (e.g. kodak_portra_400).
        #[arg(long)]
        film: String,
        /// Paper stock name (e.g. fujifilm_crystal_archive_typeii).
        /// If omitted and --scan-film is not set, uses the film's target_print.
        #[arg(long)]
        paper: Option<String>,
        /// Scan film directly (skip printing stage).
        #[arg(long)]
        scan_film: bool,
        /// Print per-stage timing information.
        #[arg(long)]
        timings: bool,
        /// Path to JSON params file for overrides.
        #[arg(long)]
        params: Option<PathBuf>,
        /// Dump the raw f64 output buffer (HxWx3, row-major, channel-interleaved)
        /// before sRGB encoding/clipping. Used for bit-exact parity comparison.
        #[arg(long)]
        raw_out: Option<PathBuf>,
        /// Run the pipeline N times in the same process. Each iteration is
        /// timed individually so you can see cold-start vs warm-cache speed.
        /// Default: 1 (no repetition).
        #[arg(long, default_value = "1")]
        iters: usize,
        /// Path to the data directory.
        #[arg(long, default_value = "data")]
        data_dir: PathBuf,
    },
    /// List available film and paper profiles, saved presets, and imported LUTs.
    ListProfiles {
        /// Path to the data directory.
        #[arg(long, default_value = "data")]
        data_dir: PathBuf,
        /// Optional path to the portable user library directory.
        #[arg(long)]
        user_dir: Option<PathBuf>,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Inspect an image file (resolution, format, ICC profile, EXIF, clipping stats).
    Inspect {
        /// Path to input image (RAW, JPG, PNG, TIFF).
        input: PathBuf,
        /// Fallback color space when no ICC profile is embedded (adobe-rgb or srgb).
        #[arg(long, default_value = "adobe-rgb")]
        color_space: String,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Render a single image through a StudioRecipe JSON or saved preset (100% original resolution unless --max-dim is set).
    Render {
        /// Input image path (RAW, JPG, PNG, TIFF).
        #[arg(short, long)]
        input: PathBuf,
        /// Output image path.
        #[arg(short, long)]
        output: PathBuf,
        /// Path to a .sfrecipe.json file.
        #[arg(long)]
        recipe: Option<PathBuf>,
        /// Saved preset ID from the portable user library.
        #[arg(long)]
        preset: Option<String>,
        /// Override output color space (adobe-rgb or srgb).
        #[arg(long)]
        color_space: Option<String>,
        /// Override output format (jpeg, png8, png16, tiff16); defaults to inferring from --output extension.
        #[arg(long)]
        format: Option<String>,
        /// Override compute backend (gpu or cpu-f64).
        #[arg(long)]
        backend: Option<String>,
        /// Optional max long-edge dimension (preview mode; omit for 100% original resolution).
        #[arg(long)]
        max_dim: Option<u32>,
        /// Optional external grayscale depth map image (PNG/JPG/TIFF) for Vintage Bokeh `external_map` mode.
        #[arg(long)]
        depth_map: Option<PathBuf>,
        /// Optional second exposure image (RAW/JPG/PNG/TIFF) for physically accurate Double Exposure.
        #[arg(long)]
        second_exposure: Option<PathBuf>,
        /// Optional right-angle rotation applied before crop/film (0, 90, 180, 270, or -90).
        #[arg(long)]
        rotate: Option<i32>,
        /// Allow overwriting existing output file.
        #[arg(long)]
        overwrite: bool,
        /// Path to the data directory.
        #[arg(long, default_value = "data")]
        data_dir: PathBuf,
        /// Optional path to the portable user library directory.
        #[arg(long)]
        user_dir: Option<PathBuf>,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Batch-render a directory of images using a StudioRecipe or preset at 100% original resolution.
    Batch {
        /// Input folder of images.
        #[arg(long)]
        input_dir: PathBuf,
        /// Output folder.
        #[arg(long)]
        output_dir: PathBuf,
        /// Path to a .sfrecipe.json file.
        #[arg(long)]
        recipe: Option<PathBuf>,
        /// Saved preset ID from the portable user library.
        #[arg(long)]
        preset: Option<String>,
        /// Allow overwriting existing files in output-dir.
        #[arg(long)]
        overwrite: bool,
        /// Path to the data directory.
        #[arg(long, default_value = "data")]
        data_dir: PathBuf,
        /// Optional path to the portable user library directory.
        #[arg(long)]
        user_dir: Option<PathBuf>,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Export a StudioRecipe as a Lumix S9 / LUMIX Lab-compatible 33-point .cube LUT.
    ExportLumixLut {
        /// Path to a .sfrecipe.json file.
        #[arg(long)]
        recipe: Option<PathBuf>,
        /// Saved preset ID from the portable user library.
        #[arg(long)]
        preset: Option<String>,
        /// Input space expected by the camera/app: vlog, srgb (std), or adobe-rgb.
        #[arg(long, default_value = "vlog")]
        input_space: String,
        /// LUT cube grid size (default 33 for Lumix S9).
        #[arg(long, default_value = "33")]
        size: usize,
        /// Output .cube path.
        #[arg(short, long)]
        output: PathBuf,
        /// Path to the data directory.
        #[arg(long, default_value = "data")]
        data_dir: PathBuf,
        /// Optional path to the portable user library directory.
        #[arg(long)]
        user_dir: Option<PathBuf>,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Run a local stdio MCP (Model Context Protocol) server for AI agents.
    Mcp {
        /// Path to the data directory.
        #[arg(long, default_value = "data")]
        data_dir: PathBuf,
        /// Optional path to the portable user library directory.
        #[arg(long)]
        user_dir: Option<PathBuf>,
        /// Restrict agent image access to one or more allowed directories.
        #[arg(long = "allowed-dir")]
        allowed_dirs: Vec<PathBuf>,
    },
    /// Export a 3D CUBE LUT for use in other software.
    ExportLut {
        /// Film stock name.
        #[arg(long)]
        film: String,
        /// Paper stock name.
        #[arg(long)]
        paper: Option<String>,
        /// LUT cube size (e.g. 33, 65).
        #[arg(long, default_value = "33")]
        size: u32,
        /// Output .cube file path.
        #[arg(short, long)]
        output: PathBuf,
        /// Path to the data directory.
        #[arg(long, default_value = "data")]
        data_dir: PathBuf,
    },
    /// Analyze an analog reference photograph, find Top-3 matching Spektrafilm recipes,
    /// and optionally export a recipe JSON, Lumix S9 .cube LUT, and/or rendered target image.
    MatchReference {
        /// Path to the analog reference photograph (JPG, PNG, TIFF, RAW).
        #[arg(long)]
        reference: PathBuf,
        /// Optional digital target photograph (used for target-relative softness and --render-out).
        #[arg(short, long)]
        input: Option<PathBuf>,
        /// Residual color grade strength (0.0..=1.0, default 0.45).
        #[arg(long, default_value_t = 0.45)]
        color_fidelity: f32,
        /// Softness & optical blur multiplier (0.0..=1.5, default 1.0; 0 disables softness transfer).
        #[arg(long, default_value_t = 1.0)]
        softness: f32,
        /// Grain & halation multiplier (0.0..=1.5, default 1.0; 0 disables grain/halation).
        #[arg(long, default_value_t = 1.0)]
        grain_halation: f32,
        /// Candidate rank to compose/export (1, 2, or 3; default 1).
        #[arg(long, default_value_t = 1)]
        candidate: usize,
        /// Optional output path for the composed .sfrecipe.json file.
        #[arg(long)]
        out_recipe: Option<PathBuf>,
        /// Optional output path for a Lumix S9 33-point .cube 3D LUT.
        #[arg(long)]
        out_lut: Option<PathBuf>,
        /// Input color space for --out-lut (vlog, srgb, adobe-rgb; default srgb).
        #[arg(long, default_value = "srgb")]
        lut_input_space: String,
        /// Optional rendered output image path (requires --input).
        #[arg(long)]
        render_out: Option<PathBuf>,
        /// Allow overwriting existing output files.
        #[arg(long)]
        overwrite: bool,
        /// Emit machine-readable JSON summary.
        #[arg(long)]
        json: bool,
        /// Path to the data directory.
        #[arg(long, default_value = "data")]
        data_dir: PathBuf,
        /// Optional path to the portable user library directory.
        #[arg(long)]
        user_dir: Option<PathBuf>,
    },
    /// Inspect a video clip (dimensions after auto-rotation, frame rate, frames, audio, color tags).
    VideoProbe {
        /// Input video file.
        #[arg(short, long)]
        input: PathBuf,
        /// Optional directory containing ffmpeg and ffprobe.
        #[arg(long)]
        ffmpeg_dir: Option<PathBuf>,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Render a video clip through the Laterna Magica look + temporal film pipeline.
    RenderVideo {
        /// Input video file.
        #[arg(short, long)]
        input: PathBuf,
        /// Output video file (e.g. mp4, mov, mkv).
        #[arg(short, long)]
        output: PathBuf,
        /// Path to a .sfrecipe.json look recipe.
        #[arg(long)]
        recipe: Option<PathBuf>,
        /// Saved look preset ID from the portable user library.
        #[arg(long)]
        preset: Option<String>,
        /// Optional TemporalParams JSON file (film breath, gate weave, film damage, grain animation).
        #[arg(long)]
        motion: Option<PathBuf>,
        /// First source frame to render (default 0).
        #[arg(long, default_value_t = 0)]
        start_frame: u64,
        /// Number of frames to render (default: until end of clip).
        #[arg(long)]
        frame_count: Option<u64>,
        /// Optional max long-edge dimension for faster preview exports.
        #[arg(long)]
        max_dim: Option<u32>,
        /// Optional right-angle rotation applied before crop/film (0, 90, 180, 270, or -90).
        #[arg(long)]
        rotate: Option<i32>,
        /// Override compute backend (gpu or cpu-f64).
        #[arg(long)]
        backend: Option<String>,
        /// FFmpeg video encoder (default libx264; e.g. libx265, prores_ks).
        #[arg(long, default_value = "libx264")]
        video_codec: String,
        /// Use the platform hardware encoder (maps libx264→h264_nvenc, libx265→hevc_nvenc).
        #[arg(long)]
        hardware_encode: bool,
        /// Constant-rate-factor quality for codecs that support CRF.
        #[arg(long, default_value_t = 18)]
        crf: u32,
        /// Speed/efficiency preset for libx264/libx265.
        #[arg(long, default_value = "medium")]
        encoder_preset: String,
        /// Output pixel format (default yuv420p).
        #[arg(long, default_value = "yuv420p")]
        pixel_format: String,
        /// Export without copying the source audio stream.
        #[arg(long)]
        no_audio: bool,
        /// Meter camera auto-exposure on every frame instead of locking it to the first frame.
        #[arg(long)]
        per_frame_auto_exposure: bool,
        /// Allow overwriting an existing output file.
        #[arg(long)]
        overwrite: bool,
        /// Encode synchronously instead of overlapping encode with the next frame render.
        #[arg(long)]
        sequential_encode: bool,
        /// Optional directory containing ffmpeg and ffprobe.
        #[arg(long)]
        ffmpeg_dir: Option<PathBuf>,
        /// Path to the data directory.
        #[arg(long, default_value = "data")]
        data_dir: PathBuf,
        /// Optional path to the portable user library directory.
        #[arg(long)]
        user_dir: Option<PathBuf>,
        /// Emit machine-readable JSON summary.
        #[arg(long)]
        json: bool,
    },
}

fn resolve_data_dir(requested: &Path) -> PathBuf {
    if requested.join("profiles").is_dir() {
        return requested.to_path_buf();
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let near = dir.join("data");
            if near.join("profiles").is_dir() {
                return near;
            }
        }
    }
    requested.to_path_buf()
}

fn resolve_user_store(user_dir: Option<PathBuf>) -> UserStore {
    match user_dir {
        Some(dir) => UserStore::new(dir),
        None => UserStore::default_portable_near_exe(),
    }
}

fn load_cli_recipe(
    recipe_path: Option<&Path>,
    preset_id: Option<&str>,
    store: &UserStore,
) -> Result<StudioRecipe> {
    if let Some(p) = recipe_path {
        let text = std::fs::read_to_string(p)
            .with_context(|| format!("failed to read recipe '{}'", p.display()))?;
        return StudioRecipe::from_json_str(&text);
    }
    if let Some(id) = preset_id {
        return store.load_preset(id);
    }
    Ok(StudioRecipe::default())
}

fn parse_working_space(s: &str) -> Result<WorkingColorSpace> {
    match s.to_ascii_lowercase().as_str() {
        "adobe-rgb" | "adobe_rgb" | "adobergb" => Ok(WorkingColorSpace::AdobeRgb),
        "srgb" => Ok(WorkingColorSpace::Srgb),
        other => bail!("unknown color space '{other}' (expected adobe-rgb or srgb)"),
    }
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Process {
            input,
            output,
            film,
            paper,
            scan_film,
            timings,
            params: params_file,
            raw_out,
            iters,
            data_dir,
        } => {
            let data_dir = resolve_data_dir(&data_dir);
            cmd_process(
                &input,
                &output,
                &film,
                paper.as_deref(),
                scan_film,
                timings,
                params_file.as_deref(),
                raw_out.as_deref(),
                iters,
                &data_dir,
            )?;
        }
        Commands::ListProfiles {
            data_dir,
            user_dir,
            json: as_json,
        } => {
            let data_dir = resolve_data_dir(&data_dir);
            if as_json {
                let engine = StudioEngine::new(&data_dir)?;
                let store = resolve_user_store(user_dir);
                let out = json!({
                    "films": engine.list_film_profiles()?,
                    "papers": engine.list_print_profiles()?,
                    "presets": store.list_presets()?,
                    "luts": store.list_luts()?,
                    "gpu_available": engine.has_gpu(),
                });
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                cmd_list_profiles(&data_dir);
            }
        }
        Commands::Inspect {
            input,
            color_space,
            json: as_json,
        } => {
            let fallback = parse_working_space(&color_space)?;
            let info = inspect_image(&input, fallback)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&info)?);
            } else {
                println!(
                    "{}: {}x{} {} (ICC: {:?}, luma={:.3}, shadow_clip={:.1}%, highlight_clip={:.1}%)",
                    info.path,
                    info.width,
                    info.height,
                    info.format,
                    info.detected_icc,
                    info.mean_luma,
                    info.shadow_clip_pct,
                    info.highlight_clip_pct
                );
            }
        }
        Commands::Render {
            input,
            output,
            recipe,
            preset,
            color_space,
            format,
            backend,
            max_dim,
            depth_map,
            second_exposure,
            rotate,
            overwrite,
            data_dir,
            user_dir,
            json: as_json,
        } => {
            let data_dir = resolve_data_dir(&data_dir);
            let store = resolve_user_store(user_dir);
            let force_backend = match backend.as_deref() {
                Some("gpu") | Some("gpu_f32") => Some(ExportBackend::GpuF32),
                Some("cpu") | Some("cpu-f64") | Some("cpu_f64") => Some(ExportBackend::CpuF64),
                Some(other) => bail!("unknown backend '{other}' (expected gpu or cpu-f64)"),
                None => None,
            };
            let engine = if force_backend == Some(ExportBackend::CpuF64) {
                StudioEngine::new_cpu_only(&data_dir)?
            } else {
                StudioEngine::new(&data_dir)?
            };
            let mut rec = load_cli_recipe(recipe.as_deref(), preset.as_deref(), &store)?;
            if let Some(deg) = rotate {
                rec.rotation = spektrafilm_studio::Rotation90::from_degrees(deg).ok_or_else(|| {
                    anyhow::anyhow!("invalid --rotate '{deg}' (expected 0, 90, 180, 270, or -90)")
                })?;
            }
            if let Some(cs) = color_space {
                rec.export.output_color_space = parse_working_space(&cs)?;
            }
            if let Some(fmt_s) = format {
                rec.export.format = match fmt_s.to_ascii_lowercase().as_str() {
                    "jpg" | "jpeg" => spektrafilm_studio::ExportFormat::Jpeg,
                    "png" | "png8" => spektrafilm_studio::ExportFormat::Png8,
                    "png16" => spektrafilm_studio::ExportFormat::Png16,
                    "tif" | "tiff" | "tiff16" => spektrafilm_studio::ExportFormat::Tiff16,
                    other => bail!("unknown --format '{other}' (expected jpeg, png8, png16, tiff16)"),
                };
            } else {
                rec.export.format =
                    spektrafilm_studio::engine::infer_export_format(&output, rec.export.format);
            }
            let loaded_depth = match depth_map.as_deref() {
                Some(dp) => Some(DepthMapBuf::from_image_file(dp)?),
                None => None,
            };
            let summary = engine.render_file_to_file_with_context(
                &input,
                &output,
                &rec,
                &store,
                max_dim,
                force_backend,
                overwrite,
                loaded_depth.as_ref(),
                second_exposure.as_deref(),
            )?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                println!(
                    "Rendered {} -> {} ({}x{}, {:?}, {}, {} ms)",
                    summary.input_path,
                    summary.output_path,
                    summary.output_width,
                    summary.output_height,
                    summary.color_space,
                    summary.backend_used,
                    summary.elapsed_ms
                );
            }
        }
        Commands::Batch {
            input_dir,
            output_dir,
            recipe,
            preset,
            overwrite,
            data_dir,
            user_dir,
            json: as_json,
        } => {
            let data_dir = resolve_data_dir(&data_dir);
            let store = resolve_user_store(user_dir);
            let engine = StudioEngine::new(&data_dir)?;
            let rec = load_cli_recipe(recipe.as_deref(), preset.as_deref(), &store)?;
            let items =
                mcp::run_batch_dir(&engine, &store, &input_dir, &output_dir, &rec, overwrite)?;
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({ "count": items.len(), "items": items }))?
                );
            } else {
                println!("Batch rendered {} image(s) into {}", items.len(), output_dir.display());
            }
        }
        Commands::ExportLumixLut {
            recipe,
            preset,
            input_space,
            size,
            output,
            data_dir,
            user_dir,
            json: as_json,
        } => {
            let data_dir = resolve_data_dir(&data_dir);
            let store = resolve_user_store(user_dir);
            let engine = StudioEngine::new(&data_dir)?;
            let rec = load_cli_recipe(recipe.as_deref(), preset.as_deref(), &store)?;
            let space = match input_space.to_ascii_lowercase().as_str() {
                "vlog" | "v-log" => LutColorSpace::VLog,
                "srgb" | "std" | "standard" => LutColorSpace::Srgb,
                "adobe-rgb" | "adobe_rgb" | "adobergb" => LutColorSpace::AdobeRgb,
                other => bail!("unknown --input-space '{other}' (expected vlog, srgb/std, or adobe-rgb)"),
            };
            engine.bake_lumix_lut(&rec, &store, space, size, &output)?;
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "output": output.display().to_string(),
                        "size": size,
                        "input_space": space,
                        "photostyle": space.lumix_photostyle_tag(),
                    }))?
                );
            } else {
                println!(
                    "Exported Lumix {size}-point .cube ({}) -> {}",
                    space.lumix_photostyle_tag(),
                    output.display()
                );
            }
        }
        Commands::Mcp {
            data_dir,
            user_dir,
            allowed_dirs,
        } => {
            let data_dir = resolve_data_dir(&data_dir);
            let store = resolve_user_store(user_dir);
            mcp::run_mcp_stdio(&data_dir, &store, &allowed_dirs)?;
        }
        Commands::ExportLut {
            film,
            paper,
            size,
            output,
            data_dir,
        } => {
            let data_dir = resolve_data_dir(&data_dir);
            cmd_export_lut(&film, paper.as_deref(), size, &output, &data_dir)?;
        }
        Commands::MatchReference {
            reference,
            input,
            color_fidelity,
            softness,
            grain_halation,
            candidate,
            out_recipe,
            out_lut,
            lut_input_space,
            render_out,
            overwrite,
            json: as_json,
            data_dir,
            user_dir,
        } => {
            let data_dir = resolve_data_dir(&data_dir);
            let store = resolve_user_store(user_dir);
            let lut_space = match lut_input_space.to_ascii_lowercase().as_str() {
                "vlog" | "v-log" => LutColorSpace::VLog,
                "adobe-rgb" | "adobe_rgb" | "adobergb" => LutColorSpace::AdobeRgb,
                _ => LutColorSpace::Srgb,
            };
            let controls = ReferenceTransferControls {
                color_fidelity: color_fidelity.clamp(0.0, 1.0),
                apply_softness: softness > 0.001,
                softness_amount: softness.clamp(0.0, 1.5),
                apply_grain_halation: grain_halation > 0.001,
                grain_halation_amount: grain_halation.clamp(0.0, 1.5),
            };
            let payload = run_match_reference_cmd(
                &reference,
                input.as_deref(),
                &controls,
                candidate,
                out_recipe.as_deref(),
                out_lut.as_deref(),
                lut_space,
                render_out.as_deref(),
                overwrite,
                &data_dir,
                &store,
            )?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                println!("Matched analog reference: {}", reference.display());
                if let Some(cands) = payload.get("candidates").and_then(|v| v.as_array()) {
                    for c in cands {
                        println!(
                            "  #{} {} ({:.0}%)",
                            c["rank"].as_u64().unwrap_or(0),
                            c["film_name"].as_str().unwrap_or(""),
                            c["score_pct"].as_f64().unwrap_or(0.0)
                        );
                    }
                }
            }
        }
        Commands::VideoProbe {
            input,
            ffmpeg_dir,
            json: as_json,
        } => {
            let info = probe_video_file(&input, ffmpeg_dir.as_deref())?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&info)?);
            } else {
                println!(
                    "{}: {}x{} @ {} fps, {} frames, codec={:?}, rotation={}°, audio={} ({:?}), HDR={}",
                    input.display(),
                    info.width,
                    info.height,
                    info.fps,
                    info.frame_count
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "?".to_string()),
                    info.video_codec,
                    info.rotation_deg,
                    info.has_audio,
                    info.audio_codec,
                    info.is_hdr()
                );
            }
        }
        Commands::RenderVideo {
            input,
            output,
            recipe,
            preset,
            motion,
            start_frame,
            frame_count,
            max_dim,
            rotate,
            backend,
            video_codec,
            hardware_encode,
            crf,
            encoder_preset,
            pixel_format,
            no_audio,
            per_frame_auto_exposure,
            overwrite,
            sequential_encode,
            ffmpeg_dir,
            data_dir,
            user_dir,
            json: as_json,
        } => {
            let data_dir = resolve_data_dir(&data_dir);
            let store = resolve_user_store(user_dir);
            let force_backend = match backend.as_deref() {
                Some("gpu") | Some("gpu_f32") => Some(ExportBackend::GpuF32),
                Some("cpu") | Some("cpu-f64") | Some("cpu_f64") => Some(ExportBackend::CpuF64),
                Some(other) => bail!("unknown backend '{other}' (expected gpu or cpu-f64)"),
                None => None,
            };
            let engine = if force_backend == Some(ExportBackend::CpuF64) {
                StudioEngine::new_cpu_only(&data_dir)?
            } else {
                StudioEngine::new(&data_dir)?
            };
            let mut look = load_cli_recipe(recipe.as_deref(), preset.as_deref(), &store)?;
            if let Some(deg) = rotate {
                look.rotation = spektrafilm_studio::Rotation90::from_degrees(deg).ok_or_else(|| {
                    anyhow::anyhow!("invalid --rotate '{deg}' (expected 0, 90, 180, 270, or -90)")
                })?;
            }
            let video_codec = if hardware_encode {
                match video_codec.as_str() {
                    "libx264" => "h264_nvenc".to_string(),
                    "libx265" => "hevc_nvenc".to_string(),
                    other => other.to_string(),
                }
            } else {
                video_codec
            };
            let temporal = match motion.as_deref() {
                Some(path) => {
                    let text = std::fs::read_to_string(path).with_context(|| {
                        format!("failed to read motion file '{}'", path.display())
                    })?;
                    serde_json::from_str::<TemporalParams>(&text).with_context(|| {
                        format!("failed to parse TemporalParams JSON '{}'", path.display())
                    })?
                }
                None => TemporalParams::default(),
            };
            let config = VideoRenderConfig {
                temporal,
                range: ClipRange::new(start_frame, frame_count),
                max_dim,
                backend: force_backend,
                encode: EncodeConfig {
                    video_codec,
                    crf: Some(crf),
                    preset: Some(encoder_preset),
                    pixel_format,
                    extra_args: Vec::new(),
                },
                audio: if no_audio {
                    AudioMode::None
                } else {
                    AudioMode::Copy
                },
                overwrite,
                stabilize_auto_exposure: !per_frame_auto_exposure,
                parallel_encode: !sequential_encode,
                ffmpeg_dir,
                second_exposure: None,
                fast_decode_scale: false,
            };
            let summary = render_video_file(
                &input,
                &output,
                &look,
                &config,
                &engine,
                &store,
                None,
                |progress| {
                    if as_json {
                        return;
                    }
                    let done = progress.output_frame + 1;
                    let should_print = done == 1
                        || (done as usize) % 25 == 0
                        || progress.total_frames == Some(done);
                    if should_print {
                        match progress.total_frames {
                            Some(total) => eprintln!("video frame {done}/{total}"),
                            None => eprintln!("video frame {done}"),
                        }
                    }
                },
            )?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                println!(
                    "Rendered video {} -> {} ({}x{}, {} frames @ {} fps, audio_copied={}, {:.1} s, {} ms)",
                    summary.input,
                    summary.output,
                    summary.output_width,
                    summary.output_height,
                    summary.frames_rendered,
                    summary.fps,
                    summary.audio_copied,
                    summary.duration_secs,
                    summary.elapsed_ms
                );
            }
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn cmd_process(
    input: &Path,
    output: &Path,
    film_name: &str,
    paper_name: Option<&str>,
    scan_film: bool,
    show_timings: bool,
    params_file: Option<&Path>,
    raw_out: Option<&Path>,
    iters: usize,
    data_dir: &Path,
) -> Result<()> {
    let total_start = Instant::now();

    // Load profiles
    let t = Instant::now();
    let film = profile::load_profile_by_name(data_dir, film_name)
        .with_context(|| format!("loading film profile: {film_name}"))?;

    let print_stock = if scan_film {
        film_name.to_string()
    } else if let Some(p) = paper_name {
        p.to_string()
    } else if let Some(ref target) = film.info.target_print {
        target.clone()
    } else {
        bail!("no paper specified and film has no target_print — use --paper or --scan-film");
    };

    let print = profile::load_profile_by_name(data_dir, &print_stock)
        .with_context(|| format!("loading print profile: {print_stock}"))?;
    eprintln!("Profiles loaded: {} ms", t.elapsed().as_millis());

    // Load params (defaults + optional overrides)
    let mut params = if let Some(pf) = params_file {
        let f = std::fs::File::open(pf)
            .with_context(|| format!("opening params file: {}", pf.display()))?;
        serde_json::from_reader(std::io::BufReader::new(f))
            .with_context(|| "parsing params file")?
    } else {
        RuntimeParams::default()
    };
    params.io.scan_film = scan_film;

    // Auto-detect input color space from file extension
    let ext = input
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext == "png"
        || matches!(
            ext.as_str(),
            "dng"
                | "cr2"
                | "cr3"
                | "nef"
                | "nrw"
                | "arw"
                | "srf"
                | "sr2"
                | "raf"
                | "orf"
                | "rw2"
                | "pef"
                | "srw"
                | "x3f"
                | "iiq"
                | "3fr"
                | "crw"
                | "rwl"
                | "mrw"
                | "mef"
                | "kdc"
                | "ari"
                | "bay"
                | "dcr"
                | "drf"
                | "erf"
                | "fff"
                | "k25"
                | "mos"
                | "ptx"
        )
    {
        // PNG and RAW both deliver linear sRGB after our loader's
        // sRGB-decode (PNG) or disabled-basecurve+gamma (RAW) step.
        // Tell the pipeline so it doesn't decode gamma a second time.
        params.io.input_color_space = "sRGB".to_string();
        params.io.input_cctf_decoding = false;
    }

    // Load image
    let t = Instant::now();
    let image = load_image(input)?;
    eprintln!(
        "Image loaded: {}x{} ({} MP), {} ms",
        image.width,
        image.height,
        (image.pixel_count() as f64 / 1e6 * 10.0).round() / 10.0,
        t.elapsed().as_millis()
    );

    // Select backend
    let backend = spektrafilm_gpu::select_backend();
    eprintln!("Backend: {}", backend.name());

    // Run pipeline (with full Hanatos2025 spectral upsampling)
    let t = Instant::now();
    let pipeline = Pipeline::new_with_spectral(film, print, params, data_dir).unwrap_or_else(|e| {
        eprintln!("Warning: spectral LUT not available ({e}), using simplified path");
        Pipeline::new(
            profile::load_profile_by_name(data_dir, film_name).unwrap(),
            profile::load_profile_by_name(data_dir, &print_stock).unwrap(),
            {
                let mut p = RuntimeParams::default();
                p.io.scan_film = scan_film;
                if ext == "png" {
                    p.io.input_color_space = "sRGB".to_string();
                }
                p
            },
        )
    });
    let result = if iters > 1 {
        // Warm-cache bench: process the image `iters` times in the same backend
        // instance. The first iteration pays shader-compile cost; subsequent ones
        // hit the cache and reflect "GUI live preview" performance.
        let mut last = pipeline.process(image.clone(), backend.as_ref());
        let iter1_ms = t.elapsed().as_millis();
        eprintln!("Pipeline (iter 1): {} ms (cold)", iter1_ms);
        for i in 2..=iters {
            let ti = Instant::now();
            last = pipeline.process(image.clone(), backend.as_ref());
            eprintln!(
                "Pipeline (iter {}): {} ms (warm)",
                i,
                ti.elapsed().as_millis()
            );
        }
        last
    } else {
        let r = pipeline.process(image, backend.as_ref());
        eprintln!("Pipeline: {} ms", t.elapsed().as_millis());
        r
    };

    // Save output
    let t = Instant::now();
    save_image(&result, output)?;
    eprintln!(
        "Saved: {} ({}x{}), {} ms",
        output.display(),
        result.width,
        result.height,
        t.elapsed().as_millis()
    );

    // Optional raw f64 dump for bit-exact parity comparison.
    if let Some(p) = raw_out {
        use std::io::Write;
        let buf: Vec<f64> = result.data.iter().map(|&v| v as f64).collect();
        let bytes = bytemuck_cast_f64_to_bytes(&buf);
        let mut f = std::fs::File::create(p)
            .with_context(|| format!("creating raw_out file: {}", p.display()))?;
        f.write_all(bytes)?;
        eprintln!("raw f64 buffer: {} ({} values)", p.display(), buf.len());
    }

    if show_timings {
        eprintln!("Total: {} ms", total_start.elapsed().as_millis());
    }

    Ok(())
}

fn bytemuck_cast_f64_to_bytes(v: &[f64]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

fn cmd_list_profiles(data_dir: &Path) {
    let profiles_dir = data_dir.join("profiles");
    let mut names = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&profiles_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy().to_string();
            if name.ends_with(".json") {
                names.push(name.trim_end_matches(".json").to_string());
            }
        }
    } else {
        eprintln!("Profile directory not found: {}", profiles_dir.display());
        return;
    }
    names.sort();
    for name in &names {
        // Try to load and show the human-readable name
        if let Ok(p) = profile::load_profile_by_name(data_dir, name) {
            let display_name = p.info.name.as_deref().unwrap_or(name);
            let film_type = &p.info.film_type;
            let support = &p.info.support;
            println!("{name:<40} {display_name:<30} ({film_type}, {support})");
        } else {
            println!("{name}");
        }
    }
}

fn cmd_export_lut(
    film_name: &str,
    paper_name: Option<&str>,
    size: u32,
    output: &Path,
    data_dir: &Path,
) -> Result<()> {
    let film = profile::load_profile_by_name(data_dir, film_name)
        .with_context(|| format!("loading film profile: {film_name}"))?;

    let print_stock = if let Some(p) = paper_name {
        p.to_string()
    } else if let Some(ref target) = film.info.target_print {
        target.clone()
    } else {
        bail!("no paper specified and film has no target_print");
    };
    let print = profile::load_profile_by_name(data_dir, &print_stock)
        .with_context(|| format!("loading print profile: {print_stock}"))?;

    let mut params = RuntimeParams::default();
    params.film_render.grain.active = false;
    params.film_render.halation.active = false;
    params.film_render.dir_couplers.active = false;
    params.camera.auto_exposure = false;

    let backend = spektrafilm_gpu::select_backend();
    let pipeline = Pipeline::new(film, print, params);

    // Generate LUT: sample the pipeline on a uniform grid
    let s = size as usize;
    let mut cube_data = String::new();
    cube_data.push_str(&format!("# Created by spektrafilm-rs\n"));
    cube_data.push_str(&format!(
        "TITLE \"spektrafilm {film_name} → {print_stock}\"\n"
    ));
    cube_data.push_str(&format!("LUT_3D_SIZE {size}\n"));
    cube_data.push_str("\n");

    eprintln!("Generating {s}x{s}x{s} CUBE LUT...");

    for bi in 0..s {
        for gi in 0..s {
            for ri in 0..s {
                let r = ri as f32 / (s - 1) as f32;
                let g = gi as f32 / (s - 1) as f32;
                let b = bi as f32 / (s - 1) as f32;

                let img = ImageBuf::from_data(
                    1,
                    1,
                    vec![
                        spektrafilm_math::precision::from_f32(r),
                        spektrafilm_math::precision::from_f32(g),
                        spektrafilm_math::precision::from_f32(b),
                    ],
                );
                let out = pipeline.process(img, backend.as_ref());
                let px = out.get(0, 0);
                cube_data.push_str(&format!("{:.6} {:.6} {:.6}\n", px[0], px[1], px[2]));
            }
        }
    }

    std::fs::write(output, &cube_data)
        .with_context(|| format!("writing CUBE file: {}", output.display()))?;
    eprintln!("LUT saved: {}", output.display());
    Ok(())
}

/// Load an image from TIFF or PNG into an ImageBuf (f32, linear, [0-1]).
fn load_image(path: &Path) -> Result<ImageBuf> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "tif" | "tiff" => load_tiff(path),
        "png" => load_png(path),
        // Camera RAW formats — same set as the GUI's loader.
        "dng" | "cr2" | "cr3" | "nef" | "nrw" | "arw" | "srf" | "sr2" | "raf" | "orf" | "rw2"
        | "pef" | "srw" | "x3f" | "iiq" | "3fr" | "crw" | "rwl" | "mrw" | "mef" | "kdc" | "ari"
        | "bay" | "dcr" | "drf" | "erf" | "fff" | "k25" | "mos" | "ptx" => load_raw(path),
        _ => bail!("unsupported image format: .{ext} (supported: tiff, png, raw)"),
    }
}

/// Decode a camera RAW file via `rawler` — same code path the GUI uses
/// (`crates/spektrafilm-gui/src/main.rs::load_raw`). Earlier versions
/// used `imagepipe`+`rawloader` which produces DIFFERENT pixel values
/// for the same ORF (different demosaic algorithm, different camera
/// matrix), giving the f64 CPU export a visible warm/magenta cast vs
/// the GUI preview. They must share a decoder for the export to match
/// the preview byte-for-byte at the input boundary.
fn load_raw(path: &Path) -> Result<ImageBuf> {
    use rawler::{
        decode_file,
        imgop::develop::{ProcessingStep, RawDevelop},
    };
    let raw = decode_file(path).map_err(|e| anyhow::anyhow!("RAW decode failed: {e:?}"))?;
    let mut dev = RawDevelop::default();
    // Drop the sRGB gamma step — we want linear sRGB primaries; the
    // spektrafilm pipeline applies its own sRGB OETF at the very end.
    dev.steps.retain(|s| !matches!(s, ProcessingStep::SRgb));
    let intermediate = dev
        .develop_intermediate(&raw)
        .map_err(|e| anyhow::anyhow!("RAW develop failed: {e:?}"))?;
    rawler_intermediate_to_image_buf(intermediate)
}

fn rawler_intermediate_to_image_buf(
    intermediate: rawler::imgop::develop::Intermediate,
) -> Result<ImageBuf> {
    use rayon::prelude::*;
    use rawler::imgop::develop::Intermediate;

    let floor = |v: f32| spektrafilm_math::precision::from_f32(v.max(0.0));
    match intermediate {
        Intermediate::Monochrome(pixels) => {
            let scalars: Vec<spektrafilm_math::precision::Scalar> = pixels
                .data
                .par_iter()
                .flat_map_iter(|&v| {
                    let v = floor(v);
                    [v, v, v]
                })
                .collect();
            Ok(ImageBuf::from_data(
                pixels.width as u32,
                pixels.height as u32,
                scalars,
            ))
        }
        Intermediate::ThreeColor(pixels) => {
            let scalars: Vec<spektrafilm_math::precision::Scalar> = pixels
                .data
                .par_iter()
                .flat_map_iter(|px| [floor(px[0]), floor(px[1]), floor(px[2])])
                .collect();
            Ok(ImageBuf::from_data(
                pixels.width as u32,
                pixels.height as u32,
                scalars,
            ))
        }
        Intermediate::FourColor(pixels) => {
            let scalars: Vec<spektrafilm_math::precision::Scalar> = pixels
                .data
                .par_iter()
                .flat_map_iter(|px| [floor(px[0]), floor(px[1]), floor(px[2])])
                .collect();
            Ok(ImageBuf::from_data(
                pixels.width as u32,
                pixels.height as u32,
                scalars,
            ))
        }
    }
}

/// Decode an image with the decoder's memory limits disabled. The
/// `image` crate caps allocation at 512 MiB by default, which rejects
/// large float TIFFs (a 60 MP 32-bit RGB frame alone is ~720 MiB). We
/// trust local files, so lift the cap.
fn decode_no_limits(path: &Path) -> Result<image::DynamicImage> {
    let mut reader = image::ImageReader::open(path)
        .with_context(|| format!("opening image: {}", path.display()))?
        .with_guessed_format()
        .with_context(|| format!("detecting image format: {}", path.display()))?;
    reader.no_limits();
    reader
        .decode()
        .with_context(|| format!("decoding image: {}", path.display()))
}

fn load_tiff(path: &Path) -> Result<ImageBuf> {
    let img = decode_no_limits(path)?;
    let rgb = img.to_rgb32f();
    let (w, h) = (rgb.width(), rgb.height());
    let data: Vec<f32> = rgb.into_raw();
    let scalars: Vec<spektrafilm_math::precision::Scalar> = data
        .into_iter()
        .map(spektrafilm_math::precision::from_f32)
        .collect();
    Ok(ImageBuf::from_data(w, h, scalars))
}

fn load_png(path: &Path) -> Result<ImageBuf> {
    let img = decode_no_limits(path)?;
    let rgb = img.to_rgb32f();
    let (w, h) = (rgb.width(), rgb.height());
    let data: Vec<f32> = rgb.into_raw();
    // PNG is sRGB gamma-encoded — promote to Scalar then decode to linear
    let scalars: Vec<spektrafilm_math::precision::Scalar> = data
        .into_iter()
        .map(|v| spektrafilm_math::precision::srgb_decode(spektrafilm_math::precision::from_f32(v)))
        .collect();
    Ok(ImageBuf::from_data(w, h, scalars))
}

/// Save an ImageBuf to TIFF (16-bit) or PNG (8-bit).
fn save_image(img: &ImageBuf, path: &Path) -> Result<()> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "tif" | "tiff" => save_tiff(img, path),
        "png" => save_png(img, path),
        "jpg" | "jpeg" => save_jpeg(img, path),
        _ => bail!("unsupported output format: .{ext} (supported: tiff, png, jpg)"),
    }
}

fn save_tiff(img: &ImageBuf, path: &Path) -> Result<()> {
    // Convert to 16-bit
    let data_u16: Vec<u16> = img
        .data
        .iter()
        .map(|&v| ((v.clamp(0.0, 1.0) * 65535.0).round_ties_even()) as u16)
        .collect();

    let buf: image::ImageBuffer<image::Rgb<u16>, Vec<u16>> =
        image::ImageBuffer::from_raw(img.width, img.height, data_u16)
            .context("creating image buffer")?;

    buf.save(path)
        .with_context(|| format!("saving TIFF: {}", path.display()))?;
    Ok(())
}

fn save_jpeg(img: &ImageBuf, path: &Path) -> Result<()> {
    // Same 8-bit quantize as PNG; round_ties_even keeps the pre-encode
    // pixel values numpy-identical. Quality 95 — defending the f64
    // export path against silent quality loss; `image`'s default of 75
    // would defeat the point of running the pipeline at f64.
    use image::ImageEncoder;
    let data_u8: Vec<u8> = img
        .data
        .iter()
        .map(|&v| ((v.clamp(0.0, 1.0) * 255.0).round_ties_even()) as u8)
        .collect();
    let mut file = std::io::BufWriter::new(
        std::fs::File::create(path)
            .with_context(|| format!("creating JPEG: {}", path.display()))?,
    );
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 95)
        .write_image(
            &data_u8,
            img.width,
            img.height,
            image::ExtendedColorType::Rgb8,
        )
        .with_context(|| format!("saving JPEG: {}", path.display()))?;
    Ok(())
}

fn save_png(img: &ImageBuf, path: &Path) -> Result<()> {
    // Python: `np.round(x * 255).astype(np.uint8)`. Numpy uses
    // round-half-to-even (banker's rounding), *not* round-half-up.
    // `f64::round()` in Rust is round-half-away-from-zero so it
    // disagrees with numpy at exact x.5 inputs — a rare but real
    // diff that prevented the bare-chain output from being
    // bit-identical with Python. `round_ties_even` (stable since
    // Rust 1.77) matches numpy literally.
    let data_u8: Vec<u8> = img
        .data
        .iter()
        .map(|&v| ((v.clamp(0.0, 1.0) * 255.0).round_ties_even()) as u8)
        .collect();

    let buf: image::ImageBuffer<image::Rgb<u8>, Vec<u8>> =
        image::ImageBuffer::from_raw(img.width, img.height, data_u8)
            .context("creating image buffer")?;

    buf.save(path)
        .with_context(|| format!("saving PNG: {}", path.display()))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_match_reference_cmd(
    reference: &Path,
    input: Option<&Path>,
    controls: &ReferenceTransferControls,
    candidate_rank: usize,
    out_recipe: Option<&Path>,
    out_lut: Option<&Path>,
    lut_input_space: LutColorSpace,
    render_out: Option<&Path>,
    overwrite: bool,
    data_dir: &Path,
    store: &UserStore,
) -> Result<serde_json::Value> {
    if render_out.is_some() && input.is_none() {
        bail!("--render-out requires --input <TARGET_IMAGE>");
    }
    for out_path in [out_recipe, out_lut, render_out].into_iter().flatten() {
        if out_path.exists() && !overwrite {
            bail!(
                "output file already exists (pass --overwrite to replace): {}",
                out_path.display()
            );
        }
    }

    let engine = StudioEngine::new_cpu_only(data_dir)?;
    let ref_loaded = studio_load_image(reference, WorkingColorSpace::Srgb)
        .with_context(|| format!("failed to load reference image '{}'", reference.display()))?;
    let ref_name = reference
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("reference")
        .to_string();
    let ref_sig = analyze_reference_image(&ref_loaded.linear_rec2020, &ref_name);
    drop(ref_loaded);

    let target_loaded = match input {
        Some(p) => Some(
            studio_load_image(p, WorkingColorSpace::AdobeRgb)
                .with_context(|| format!("failed to load target image '{}'", p.display()))?,
        ),
        None => None,
    };

    let report = match_reference_look(
        &engine,
        store,
        &ref_sig,
        target_loaded.as_ref().map(|t| &t.linear_rec2020),
        &ReferenceMatchOptions::default(),
    )?;
    if report.candidates.is_empty() {
        bail!("no matching analog film candidates found");
    }
    let idx = candidate_rank
        .saturating_sub(1)
        .min(report.candidates.len() - 1);
    let chosen = &report.candidates[idx];
    let composed = compose_matched_recipe(chosen, controls, &StudioRecipe::neutral_original());

    if let Some(p) = out_recipe {
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(p, composed.to_json_pretty()?)
            .with_context(|| format!("failed to write recipe '{}'", p.display()))?;
    }

    if let Some(p) = out_lut {
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        engine.bake_lumix_lut(&composed, store, lut_input_space, 33, p)?;
    }

    let render_summary = if let (Some(inp), Some(outp)) = (input, render_out) {
        let mut render_rec = composed.clone();
        render_rec.export.format =
            spektrafilm_studio::engine::infer_export_format(outp, render_rec.export.format);
        Some(engine.render_file_to_file(
            inp,
            outp,
            &render_rec,
            store,
            None,
            Some(ExportBackend::CpuF64),
            overwrite,
        )?)
    } else {
        None
    };

    let cand_summaries: Vec<serde_json::Value> = report
        .candidates
        .iter()
        .map(|c| {
            json!({
                "rank": c.rank,
                "film_id": c.film_id,
                "film_name": c.film_name,
                "print_profile": c.print_profile,
                "print_name": c.print_name,
                "scan_film": c.scan_film,
                "score_pct": c.score_pct,
                "is_bw": c.is_bw,
                "is_positive": c.is_positive,
            })
        })
        .collect();

    Ok(json!({
        "reference": reference.display().to_string(),
        "selected_rank": chosen.rank,
        "selected_film_id": chosen.film_id,
        "elapsed_ms": report.elapsed_ms,
        "signature": report.signature,
        "target_sharpness_score": report.target_sharpness_score,
        "candidates": cand_summaries,
        "recipe": composed,
        "out_recipe": out_recipe.map(|p| p.display().to_string()),
        "out_lut": out_lut.map(|p| p.display().to_string()),
        "render": render_summary,
    }))
}

#[cfg(test)]
mod match_reference_tests {
    use super::*;
    use spektrafilm_lut::Lut3D;

    fn write_test_png(path: &Path, w: u32, h: u32, warm: bool) {
        let mut img = image::RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let u = (x as f32 / w.max(1) as f32 * 200.0) as u8;
                let v = (y as f32 / h.max(1) as f32 * 200.0) as u8;
                let px = if warm {
                    image::Rgb([u.saturating_add(45), v.saturating_add(25), 50])
                } else {
                    image::Rgb([40, u.saturating_add(40), v.saturating_add(30)])
                };
                img.put_pixel(x, y, px);
            }
        }
        img.save(path).expect("save test png");
    }

    #[test]
    fn test_cli_match_reference_writes_recipe_lut_and_render() {
        let tmp = std::env::temp_dir().join(format!("lm_cli_match_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let ref_png = tmp.join("ref.png");
        let tgt_png = tmp.join("target.png");
        write_test_png(&ref_png, 64, 48, true);
        write_test_png(&tgt_png, 64, 48, false);

        let out_recipe = tmp.join("matched.sfrecipe.json");
        let out_lut = tmp.join("matched.cube");
        let render_out = tmp.join("rendered.png");
        let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("data");
        let store = UserStore::new(tmp.join("user"));

        let summary = run_match_reference_cmd(
            &ref_png,
            Some(&tgt_png),
            &ReferenceTransferControls::default(),
            1,
            Some(&out_recipe),
            Some(&out_lut),
            LutColorSpace::Srgb,
            Some(&render_out),
            true,
            &data_dir,
            &store,
        )
        .expect("cli match-reference should succeed");

        assert_eq!(summary["candidates"].as_array().map(|a| a.len()), Some(3));
        let rec = StudioRecipe::from_json_str(&std::fs::read_to_string(&out_recipe).unwrap())
            .expect("parse written recipe");
        assert!(rec.film_active);
        assert!(rec.reference_grade.active);
        let lut = Lut3D::from_file(&out_lut).expect("parse written lut");
        assert_eq!(lut.size, 33);
        let rendered = image::open(&render_out).expect("open rendered output");
        assert_eq!((rendered.width(), rendered.height()), (64, 48));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
