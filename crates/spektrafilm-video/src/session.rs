//! Prepared video sessions: probe/timeline metadata, FFmpeg tools, clip-locked
//! auto exposure and the calibrated Studio look are set up once and reused
//! across all frames of a render or preview.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    FullFrameCoord, PreparedStudioRender, StudioEngine, StudioRecipe, UserStore, WorkflowMode,
};

use crate::ffmpeg::{
    AudioMode, FfmpegFrameEncoder, FfmpegFrameSource, FfmpegTools, VideoInfo, probe_video,
};
use crate::process::{VideoProgress, VideoRenderConfig, VideoRenderSummary, lock_summary};
use crate::timeline::{FrameTime, TimelinePlan, scaled_dimensions};

/// One rendered video frame after the Studio look and temporal film motion.
#[derive(Debug, Clone)]
pub struct PreparedVideoFrame {
    /// Source clip frame index (includes the session's trim start).
    pub source_frame: u64,
    /// Final linear ITU-R BT.2020 image after breath/weave/damage.
    pub image: ImageBuf,
    /// Backend reported by the engine for the look render.
    pub backend_used: String,
}

/// Reusable video render session.
///
/// Creating a session runs `ffprobe`, discovers FFmpeg tools, plans the
/// timeline, measures clip-locked auto exposure once on the first selected
/// frame and prepares a session-scoped Studio engine cache. Every frame then
/// reuses the same tools, video metadata, timeline plan, profiles, LUTs and
/// calibrated film pipeline instead of rebuilding them per frame.
pub struct PreparedVideoSession {
    input: PathBuf,
    tools: FfmpegTools,
    info: VideoInfo,
    plan: TimelinePlan,
    out_w: u32,
    out_h: u32,
    start_secs: f64,
    output_duration: Option<f64>,
    want_audio: bool,
    audio_mode: AudioMode,
    backend: spektrafilm_studio::ExportBackend,
    config: VideoRenderConfig,
    render_recipe: StudioRecipe,
    store: UserStore,
    prepared_render: PreparedStudioRender,
    locked_auto_exposure_ev: Option<f32>,
    prepare_elapsed_ms: u64,
}

impl PreparedVideoSession {
    /// Probe the input clip, plan trim/dimensions, prepare the Studio look cache
    /// and meter clip-locked auto exposure once when enabled.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        input: &Path,
        recipe: &StudioRecipe,
        config: &VideoRenderConfig,
        engine: &StudioEngine,
        store: &UserStore,
    ) -> Result<Self> {
        let started = Instant::now();
        if !input.is_file() {
            bail!("video input not found: {}", input.display());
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
        let locked_auto_exposure_ev =
            meter_locked_auto_exposure(input, &tools, &info, &plan, recipe, config)?;
        let prepared_render = engine.prepare_render();
        let prepare_elapsed_ms = started.elapsed().as_millis() as u64;

        Ok(Self {
            input: input.to_path_buf(),
            tools,
            info,
            plan,
            out_w,
            out_h,
            start_secs,
            output_duration,
            want_audio,
            audio_mode,
            backend,
            config: config.clone(),
            render_recipe: recipe.clone(),
            store: store.clone(),
            prepared_render,
            locked_auto_exposure_ev,
            prepare_elapsed_ms,
        })
    }

    pub fn info(&self) -> &VideoInfo {
        &self.info
    }

    pub fn plan(&self) -> &TimelinePlan {
        &self.plan
    }

    pub fn output_dimensions(&self) -> (u32, u32) {
        (self.out_w, self.out_h)
    }

    pub fn locked_auto_exposure_ev(&self) -> Option<f32> {
        self.locked_auto_exposure_ev
    }

    pub fn prepare_elapsed_ms(&self) -> u64 {
        self.prepare_elapsed_ms
    }

    /// Render one already-decoded linear Rec.2020 frame through the prepared
    /// look and temporal effects. Returns `Ok(None)` when `cancel` is raised.
    pub fn render_frame(
        &mut self,
        native_frame: &ImageBuf,
        frame_time: FrameTime,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<PreparedVideoFrame>> {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(None);
        }
        let frame_recipe = self
            .config
            .temporal
            .prepare_recipe(&self.render_recipe, frame_time);
        let rendered = match self.locked_auto_exposure_ev {
            Some(ae_ev) => self.prepared_render.render_image(
                native_frame,
                &frame_recipe,
                &self.store,
                self.config.max_dim,
                Some(self.backend),
                Some(ae_ev),
                cancel,
            ),
            None => self.prepared_render.render_image(
                native_frame,
                &frame_recipe,
                &self.store,
                self.config.max_dim,
                Some(self.backend),
                None,
                cancel,
            ),
        }
        .with_context(|| format!("failed rendering source frame {}", frame_time.source_index))?;
        let Some(rendered) = rendered else {
            return Ok(None);
        };
        let rendered_img = rendered.linear_rec2020;
        if rendered_img.width != self.out_w || rendered_img.height != self.out_h {
            bail!(
                "rendered frame is {}x{}, expected {}x{} (decoder/orientation mismatch?)",
                rendered_img.width,
                rendered_img.height,
                self.out_w,
                self.out_h
            );
        }
        let coord = FullFrameCoord::full(self.out_w, self.out_h);
        let motion = self
            .config
            .temporal
            .evaluate_for_size(frame_time, self.out_w, self.out_h);
        let image = motion.apply(&rendered_img, &self.config.temporal, coord);
        Ok(Some(PreparedVideoFrame {
            source_frame: frame_time.source_index,
            image,
            backend_used: rendered.backend_used,
        }))
    }

    /// Decode a single source frame by index and render it through this
    /// prepared session. Useful for scrubbing/poster previews that should use
    /// the same cached look and clip-locked AE as the final render.
    pub fn render_source_frame(
        &mut self,
        source_frame: u64,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<PreparedVideoFrame>> {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(None);
        }
        let mut source =
            FfmpegFrameSource::open(&self.input, &self.tools, &self.info, source_frame, Some(1))?;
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
            fps: self.info.fps.as_f64(),
        };
        self.render_frame(&native_frame, frame_time, cancel)
    }

    /// Render the planned clip range to `output`, reusing all prepared session
    /// state. Matches the previous `render_video_file` output and cleanup
    /// behavior, including progress reporting and partial-file removal.
    pub fn render_to_file<F>(
        &mut self,
        output: &Path,
        cancel: Option<&AtomicBool>,
        mut on_progress: F,
    ) -> Result<VideoRenderSummary>
    where
        F: FnMut(VideoProgress),
    {
        let started = Instant::now();
        let fps = self.info.fps.as_f64();
        if output.exists() && !self.config.overwrite {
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

        // Open decoder first so a missing/unsupported video never creates an
        // output file, then read the first frame before starting the encoder.
        let mut source = FfmpegFrameSource::open(
            &self.input,
            &self.tools,
            &self.info,
            self.plan.start_frame,
            self.plan.frame_count,
        )?;
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            source.abort();
            bail!("video render cancelled");
        }
        let first_frame = match source.next_frame() {
            Ok(Some(frame)) => frame,
            Ok(None) => {
                source.abort();
                bail!("no video frames were decoded from {}", self.input.display());
            }
            Err(e) => {
                source.abort();
                return Err(e);
            }
        };

        let mut encoder = match FfmpegFrameEncoder::open(
            &self.tools,
            &self.input,
            output,
            self.info.fps,
            self.out_w,
            self.out_h,
            self.start_secs,
            self.output_duration,
            self.audio_mode,
            &self.config.encode,
            self.config.overwrite,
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
                if let Some(total) = self.plan.frame_count {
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
                let frame_time = self.plan.frame_time(output_index);
                let Some(rendered) = self.render_frame(&native_frame, frame_time, cancel)? else {
                    bail!("video render cancelled");
                };
                encoder.write_frame(&rendered.image)?;
                backend_used = Some(rendered.backend_used);

                on_progress(VideoProgress {
                    output_frame: output_index,
                    total_frames: self.plan.frame_count,
                    source_frame: frame_time.source_index,
                    fps,
                });
                output_index += 1;
            }
            if output_index == 0 {
                bail!("no video frames were decoded from {}", self.input.display());
            }
            if let Some(total) = self.plan.frame_count {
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
            &self.input,
            output,
            &self.info,
            &self.plan,
            self.out_w,
            self.out_h,
            output_index,
            self.want_audio,
            self.audio_mode,
            &self.config,
            backend_used,
            self.locked_auto_exposure_ev,
            elapsed_ms,
        ))
    }
}

/// Meter clip-locked auto exposure once on the exact working resolution and
/// preconditioned image the engine feeds into its exposure stage.
fn meter_locked_auto_exposure(
    input: &Path,
    tools: &FfmpegTools,
    info: &VideoInfo,
    plan: &TimelinePlan,
    recipe: &StudioRecipe,
    config: &VideoRenderConfig,
) -> Result<Option<f32>> {
    if !(config.stabilize_auto_exposure
        && recipe.runtime.camera.auto_exposure
        && recipe.film_active
        && recipe.mode != WorkflowMode::LutPlusAnalogOptics)
    {
        return Ok(None);
    }
    let mut source = FfmpegFrameSource::open(input, tools, info, plan.start_frame, Some(1))?;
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
    source.finish()?;

    let resized = config
        .max_dim
        .filter(|m| *m > 0)
        .map(|m| spektrafilm_studio::engine::resize_max_dim(&first_frame, m));
    let working = resized.as_ref().unwrap_or(&first_frame);
    let conditioned =
        spektrafilm_studio::engine::apply_preconditioning(working, &recipe.preconditioning);
    let rgb_to_xyz = spektrafilm_core::stages::filming::input_colorspace_to_xyz("ITU-R BT.2020");
    let ae_ev = spektrafilm_core::stages::filming::measure_autoexposure_ev(
        &conditioned,
        &rgb_to_xyz,
        &recipe.runtime.camera.auto_exposure_method,
    );
    if ae_ev.is_finite() {
        Ok(Some(ae_ev))
    } else {
        Ok(None)
    }
}
