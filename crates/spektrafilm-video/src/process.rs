//! End-to-end clip rendering: FFmpeg decode → Studio look per frame → temporal
//! film motion → FFmpeg encode with optional audio copy.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    AnalogVideoParams, ExportBackend, FullFrameCoord, StudioEngine, StudioRecipe, UserStore,
};

use crate::ffmpeg::{
    AudioMode, EncodeConfig, FfmpegFrameSource, FfmpegTools, Rational, VideoInfo, probe_video,
};
use crate::motion::TemporalParams;
use crate::session::PreparedVideoSession;
use crate::timeline::{ClipRange, FrameTime, TimelinePlan};

/// Probe a local video file using discovered or explicitly configured FFmpeg tools.
pub fn probe_video_file(input: &Path, ffmpeg_dir: Option<&Path>) -> Result<VideoInfo> {
    let tools = FfmpegTools::discover(ffmpeg_dir)?;
    probe_video(input, &tools)
}

/// Resolve which analog-video parameters are active for a video render:
/// explicit `temporal.analog_video` (legacy `--motion` JSON) overrides
/// `recipe.analog_video` when enabled, otherwise `recipe.analog_video` wins.
pub(crate) fn resolve_analog_video<'a>(
    recipe: &'a StudioRecipe,
    temporal: &'a TemporalParams,
) -> &'a AnalogVideoParams {
    if temporal.analog_video.is_active() {
        &temporal.analog_video
    } else {
        &recipe.analog_video
    }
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
    /// Overlap FFmpeg encoding (CPU color conversion + stdin pipe write) with
    /// decoding/rendering of the next frame using a bounded worker queue.
    pub parallel_encode: bool,
    /// Explicit directory containing `ffmpeg` and `ffprobe`.
    pub ffmpeg_dir: Option<PathBuf>,
    /// Optional second exposure image for double exposure modes A/B/C on video.
    pub second_exposure: Option<Arc<ImageBuf>>,
    /// When true, apply crop/scale inside FFmpeg (`-vf crop/scale`) before piping
    /// `rgb48le` frames (greatly speeds up 4K preview & scrubbing). Default `false`
    /// keeps full linear-light cropping/downscaling for exports and parity tests.
    pub fast_decode_scale: bool,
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
            parallel_encode: true,
            ffmpeg_dir: None,
            second_exposure: None,
            fast_decode_scale: false,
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

pub(crate) fn lock_summary(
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
    on_progress: F,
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
    let mut session = PreparedVideoSession::prepare(input, recipe, config, engine, store)?;
    let mut summary = session.render_to_file(output, cancel, on_progress)?;
    summary.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(summary)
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
    let overlay_dir = store.spektrafilm_overlay_dir();
    let overlay_opt = overlay_dir.is_dir().then_some(overlay_dir.as_path());
    let (film_is_positive, film_is_bw) = engine.resolve_film_traits(recipe, overlay_opt);

    let mut frame_recipe = temporal.prepare_recipe(recipe, frame_time);
    frame_recipe.analog_video.enabled = false;
    frame_recipe.paper_frame.active = false;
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
    let img = motion.apply_with_film_info(&img, temporal, film_is_positive, film_is_bw, coord);
    let analog = resolve_analog_video(recipe, temporal);
    let img = crate::analog_video::apply_analog_video_frame(&img, analog, source_frame);
    if recipe.paper_frame.active {
        let paper_base = engine.resolve_paper_base_rec2020(recipe, overlay_opt);
        Ok(spektrafilm_studio::paper_frame::apply_paper_frame(
            &img,
            &recipe.paper_frame,
            paper_base,
        ))
    } else {
        Ok(img)
    }
}
