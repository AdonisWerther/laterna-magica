//! End-to-end clip rendering: FFmpeg decode → Studio look per frame → temporal
//! film motion → FFmpeg encode with optional audio copy.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    ExportBackend, FullFrameCoord, StudioEngine, StudioRecipe, UserStore, WorkflowMode,
};

use crate::ffmpeg::{
    AudioMode, EncodeConfig, FfmpegFrameEncoder, FfmpegFrameSource, FfmpegTools, Rational,
    VideoInfo, probe_video,
};
use crate::motion::TemporalParams;
use crate::timeline::{ClipRange, FrameTime, TimelinePlan, scaled_dimensions};

/// Probe a local video file using discovered or explicitly configured FFmpeg tools.
pub fn probe_video_file(input: &Path, ffmpeg_dir: Option<&Path>) -> Result<VideoInfo> {
    let tools = FfmpegTools::discover(ffmpeg_dir)?;
    probe_video(input, &tools)
}

/// Configuration for a video render job.
#[derive(Debug, Clone)]
pub struct VideoRenderConfig {
    /// Video-only temporal effects (film breath, gate weave, film damage,
    /// animated grain seeding). Static film/LUT/optics parameters stay in the
    /// `StudioRecipe` passed alongside this config.
    pub temporal: TemporalParams,
    /// Frame-exact trim range in source frames.
    pub range: ClipRange,
    /// Optional preview/export downscale limit on the long edge.
    pub max_dim: Option<u32>,
    /// Override the backend from the recipe (`GpuF32` or `CpuF64`).
    pub backend: Option<ExportBackend>,
    pub encode: EncodeConfig,
    pub audio: AudioMode,
    pub overwrite: bool,
    /// When the look recipe enables camera auto-exposure, meter it once on the
    /// first selected frame and hold that EV for the whole clip (prevents
    /// frame-to-frame exposure pumping). Set `false` for per-frame auto
    /// exposure.
    pub stabilize_auto_exposure: bool,
    /// Explicit directory containing `ffmpeg` and `ffprobe`.
    pub ffmpeg_dir: Option<PathBuf>,
}

impl Default for VideoRenderConfig {
    fn default() -> Self {
        Self {
            temporal: TemporalParams::default(),
            range: ClipRange::default(),
            max_dim: None,
            backend: None,
            encode: EncodeConfig::default(),
            audio: AudioMode::default(),
            overwrite: false,
            stabilize_auto_exposure: true,
            ffmpeg_dir: None,
        }
    }
}

/// Progress callback payload delivered after each successfully encoded frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoProgress {
    /// Zero-based index of the frame just encoded.
    pub output_frame: u64,
    /// Total frames expected, if known.
    pub total_frames: Option<u64>,
    /// Source clip frame index (includes `ClipRange::start_frame`).
    pub source_frame: u64,
    pub fps: f64,
}

/// Result summary of a finished video render.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoRenderSummary {
    pub input: String,
    pub output: String,
    pub source_width: u32,
    pub source_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub fps: Rational,
    pub start_frame: u64,
    pub frames_rendered: u64,
    pub duration_secs: f64,
    pub audio_copied: bool,
    pub audio_mode: AudioMode,
    pub video_codec: String,
    pub pixel_format: String,
    pub backend_used: Option<String>,
    pub locked_auto_exposure_ev: Option<f32>,
    pub elapsed_ms: u64,
}

fn lock_summary(
    input: &Path,
    output: &Path,
    info: &VideoInfo,
    plan: &TimelinePlan,
    out_w: u32,
    out_h: u32,
    frames_rendered: u64,
    audio_copied: bool,
    audio_mode: AudioMode,
    config: &VideoRenderConfig,
    backend_used: Option<String>,
    locked_auto_exposure_ev: Option<f32>,
    elapsed_ms: u64,
) -> VideoRenderSummary {
    VideoRenderSummary {
        input: input.to_string_lossy().into_owned(),
        output: output.to_string_lossy().into_owned(),
        source_width: info.width,
        source_height: info.height,
        output_width: out_w,
        output_height: out_h,
        fps: info.fps,
        start_frame: plan.start_frame,
        frames_rendered,
        duration_secs: frames_rendered as f64 / info.fps.as_f64().max(1e-9),
        audio_copied,
        audio_mode,
        video_codec: config.encode.video_codec.clone(),
        pixel_format: config.encode.pixel_format.clone(),
        backend_used,
        locked_auto_exposure_ev,
        elapsed_ms,
    }
}

/// Render a video clip through the full pipeline.
///
/// `recipe` supplies the complete static still-photo look (film/LUT/optics),
/// `config.temporal` adds video-only motion and grain-seed animation. Each
/// frame is rendered independently by the shared `StudioEngine`, then temporal
/// effects are applied (`film_breath` → `gate_weave` → `film_damage`).
///
/// Returns an error and removes partial output on cancellation or failure.
#[allow(clippy::too_many_arguments)]
pub fn render_video_file<F>(
    input: &Path,
    output: &Path,
    recipe: &StudioRecipe,
    config: &VideoRenderConfig,
    engine: &StudioEngine,
    store: &UserStore,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<VideoRenderSummary>
where
    F: FnMut(VideoProgress),
{
    let started = Instant::now();
    if !input.is_file() {
        bail!("video input not found: {}", input.display());
    }
    if output.exists() && !config.overwrite {
        bail!(
            "output file already exists: {} (enable overwrite to replace it)",
            output.display()
        );
    }
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).with_context(|| {
                format!("failed to create output directory {}", parent.display())
            })?;
        }
    }

    let tools = FfmpegTools::discover(config.ffmpeg_dir.as_deref())?;
    let info = probe_video(input, &tools)?;
    if info.is_hdr() {
        bail!(
            "HDR video (transfer {:?}) is not supported yet; transcode the clip to SDR BT.709 first",
            info.color_transfer
        );
    }
    let fps = info.fps.as_f64();
    let plan = TimelinePlan::new(config.range, fps, info.frame_count)?;
    let (out_w, out_h) = scaled_dimensions(info.width, info.height, config.max_dim);
    let start_secs = plan.start_secs();
    let output_duration = plan.duration_secs().or_else(|| {
        info.duration_secs
            .map(|d| (d - start_secs).max(0.0))
            .filter(|d| *d > 0.0)
    });
    let want_audio = matches!(config.audio, AudioMode::Copy) && info.has_audio;
    let audio_mode = if want_audio {
        AudioMode::Copy
    } else {
        AudioMode::None
    };
    let backend = config.backend.unwrap_or(recipe.export.backend);

    // Open decoder first so a missing/unsupported video never creates an
    // output file. Read the first frame up front to meter clip-locked
    // auto-exposure before starting the encoder.
    let mut source =
        FfmpegFrameSource::open(input, &tools, &info, plan.start_frame, plan.frame_count)?;
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        source.abort();
        bail!("video render cancelled");
    }
    let first_frame = match source.next_frame() {
        Ok(Some(frame)) => frame,
        Ok(None) => {
            source.abort();
            bail!("no video frames were decoded from {}", input.display());
        }
        Err(e) => {
            source.abort();
            return Err(e);
        }
    };

    let render_recipe = recipe.clone();
    let mut locked_auto_exposure_ev = None;
    if config.stabilize_auto_exposure
        && recipe.runtime.camera.auto_exposure
        && recipe.film_active
        && recipe.mode != WorkflowMode::LutPlusAnalogOptics
    {
        // Meter on the exact same working resolution and preconditioned image
        // that `StudioEngine` feeds into its exposure stage (important when a
        // preview/export downscale via `max_dim` is active).
        let resized = config
            .max_dim
            .filter(|m| *m > 0)
            .map(|m| spektrafilm_studio::engine::resize_max_dim(&first_frame, m));
        let working = resized.as_ref().unwrap_or(&first_frame);
        let conditioned =
            spektrafilm_studio::engine::apply_preconditioning(working, &recipe.preconditioning);
        let rgb_to_xyz =
            spektrafilm_core::stages::filming::input_colorspace_to_xyz("ITU-R BT.2020");
        let ae_ev = spektrafilm_core::stages::filming::measure_autoexposure_ev(
            &conditioned,
            &rgb_to_xyz,
            &recipe.runtime.camera.auto_exposure_method,
        );
        if ae_ev.is_finite() {
            locked_auto_exposure_ev = Some(ae_ev);
        }
    }

    let mut encoder = match FfmpegFrameEncoder::open(
        &tools,
        input,
        output,
        info.fps,
        out_w,
        out_h,
        start_secs,
        output_duration,
        audio_mode,
        &config.encode,
        config.overwrite,
    ) {
        Ok(enc) => enc,
        Err(e) => {
            source.abort();
            return Err(e);
        }
    };

    let mut output_index = 0u64;
    let mut backend_used: Option<String> = None;
    let mut pending_frame = Some(first_frame);

    let frame_loop: Result<()> = (|| {
        loop {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                bail!("video render cancelled");
            }
            if let Some(total) = plan.frame_count {
                if output_index >= total {
                    break;
                }
            }
            let native_frame = match pending_frame.take() {
                Some(frame) => frame,
                None => match source.next_frame()? {
                    Some(frame) => frame,
                    None => break,
                },
            };
            let frame_time = plan.frame_time(output_index);
            let frame_recipe = config.temporal.prepare_recipe(&render_recipe, frame_time);
            let rendered = match locked_auto_exposure_ev {
                Some(ae_ev) => engine.render_image_with_locked_ae(
                    &native_frame,
                    &frame_recipe,
                    store,
                    config.max_dim,
                    Some(backend),
                    ae_ev,
                    cancel,
                ),
                None => engine.render_image_cancellable(
                    &native_frame,
                    &frame_recipe,
                    store,
                    config.max_dim,
                    Some(backend),
                    None,
                    None,
                    cancel,
                ),
            }
            .with_context(|| {
                format!(
                    "failed rendering output frame {} (source frame {})",
                    output_index, frame_time.source_index
                )
            })?;
            let Some(rendered) = rendered else {
                bail!("video render cancelled");
            };
            let rendered_img = rendered.linear_rec2020;
            if rendered_img.width != out_w || rendered_img.height != out_h {
                bail!(
                    "rendered frame is {}x{}, expected {}x{} (decoder/orientation mismatch?)",
                    rendered_img.width,
                    rendered_img.height,
                    out_w,
                    out_h
                );
            }
            let coord = FullFrameCoord::full(out_w, out_h);
            let motion = config.temporal.evaluate_for_size(frame_time, out_w, out_h);
            let final_img = motion.apply(&rendered_img, &config.temporal, coord);
            encoder.write_frame(&final_img)?;
            backend_used = Some(rendered.backend_used);

            on_progress(VideoProgress {
                output_frame: output_index,
                total_frames: plan.frame_count,
                source_frame: frame_time.source_index,
                fps,
            });
            output_index += 1;
        }
        if output_index == 0 {
            bail!("no video frames were decoded from {}", input.display());
        }
        if let Some(total) = plan.frame_count {
            if output_index < total {
                bail!(
                    "decoder ended after {output_index} frames, expected {total} (corrupt or truncated input)"
                );
            }
        }
        Ok(())
    })();

    if let Err(e) = frame_loop {
        source.abort();
        encoder.abort();
        return Err(e);
    }

    let source_result = source.finish();
    let encoder_result = encoder.finish();
    if let Err(e) = source_result {
        let _ = std::fs::remove_file(output);
        return Err(e);
    }
    if let Err(e) = encoder_result {
        let _ = std::fs::remove_file(output);
        return Err(e);
    }

    let elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(lock_summary(
        input,
        output,
        &info,
        &plan,
        out_w,
        out_h,
        output_index,
        want_audio,
        audio_mode,
        config,
        backend_used,
        locked_auto_exposure_ev,
        elapsed_ms,
    ))
}

/// Decode, render and temporally process a single source frame in linear
/// Rec.2020 form. Useful for scrubbing/preview UIs and first-frame tests.
#[allow(clippy::too_many_arguments)]
pub fn render_video_frame_linear(
    input: &Path,
    source_frame: u64,
    recipe: &StudioRecipe,
    temporal: &TemporalParams,
    max_dim: Option<u32>,
    backend: Option<ExportBackend>,
    engine: &StudioEngine,
    store: &UserStore,
    ffmpeg_dir: Option<&Path>,
) -> Result<ImageBuf> {
    let tools = FfmpegTools::discover(ffmpeg_dir)?;
    let info = probe_video(input, &tools)?;
    if info.is_hdr() {
        bail!(
            "HDR video (transfer {:?}) is not supported yet; transcode the clip to SDR BT.709 first",
            info.color_transfer
        );
    }
    if let Some(total) = info.frame_count {
        if source_frame >= total {
            bail!("source_frame {source_frame} is outside the clip ({total} frames)");
        }
    }
    let fps = info.fps.as_f64();
    let mut source = FfmpegFrameSource::open(input, &tools, &info, source_frame, Some(1))?;
    let native_frame = match source.next_frame() {
        Ok(Some(frame)) => frame,
        Ok(None) => {
            source.abort();
            bail!("could not decode source frame {source_frame}");
        }
        Err(e) => {
            source.abort();
            return Err(e);
        }
    };
    source.finish()?;

    let frame_time = FrameTime {
        output_index: 0,
        source_index: source_frame,
        fps,
    };
    let frame_recipe = temporal.prepare_recipe(recipe, frame_time);
    let rendered = engine.render_image(
        &native_frame,
        &frame_recipe,
        store,
        max_dim,
        Some(backend.unwrap_or(recipe.export.backend)),
    )?;
    let img = rendered.linear_rec2020;
    let coord = FullFrameCoord::full(img.width, img.height);
    let motion = temporal.evaluate_for_size(frame_time, img.width, img.height);
    Ok(motion.apply(&img, temporal, coord))
}
