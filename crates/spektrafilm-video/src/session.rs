//! Prepared video sessions: probe/timeline metadata, FFmpeg tools, clip-locked
//! auto exposure and the calibrated Studio look are set up once and reused
//! across all frames of a render or preview.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    FullFrameCoord, PreparedStudioRender, StudioEngine, StudioRecipe, UserStore, WorkflowMode,
};

use crate::ffmpeg::{
    AudioMode, FfmpegFrameEncoder, FfmpegFrameSource, FfmpegTools, VideoInfo, probe_video,
};
use crate::analog_video::AnalogVideoProcessor;
use crate::process::{VideoProgress, VideoRenderConfig, VideoRenderSummary, lock_summary};
use crate::shutter::blend_shutter_frames;
use crate::timeline::{FrameTime, TimelinePlan, scaled_dimensions};

enum EncodeMessage {
    Frame(ImageBuf),
    Abort,
}

/// Synchronous or threaded frame sink. In threaded mode frame conversion and
/// FFmpeg stdin writes overlap with the next frame's decode/render.
enum FrameSink {
    Direct(FfmpegFrameEncoder),
    Threaded {
        tx: Option<SyncSender<EncodeMessage>>,
        handle: Option<JoinHandle<Result<()>>>,
    },
}

impl FrameSink {
    fn new(encoder: FfmpegFrameEncoder, parallel: bool) -> Result<Self> {
        if !parallel {
            return Ok(Self::Direct(encoder));
        }
        let (tx, rx) = sync_channel::<EncodeMessage>(2);
        let handle = std::thread::Builder::new()
            .name("spektrafilm-video-encode".to_string())
            .spawn(move || -> Result<()> {
                let mut encoder = encoder;
                while let Ok(msg) = rx.recv() {
                    match msg {
                        EncodeMessage::Frame(frame) => {
                            if let Err(e) = encoder.write_frame(&frame) {
                                encoder.abort();
                                return Err(e);
                            }
                        }
                        EncodeMessage::Abort => {
                            encoder.abort();
                            return Ok(());
                        }
                    }
                }
                encoder.finish()
            })
            .context("failed to start video encoder worker thread")?;
        Ok(Self::Threaded {
            tx: Some(tx),
            handle: Some(handle),
        })
    }

    fn write_frame(&mut self, frame: ImageBuf) -> Result<()> {
        match self {
            Self::Direct(encoder) => encoder.write_frame(&frame),
            Self::Threaded { tx, handle } => {
                let send_ok = tx
                    .as_ref()
                    .is_some_and(|tx| tx.send(EncodeMessage::Frame(frame)).is_ok());
                if !send_ok {
                    if let Some(handle) = handle.take() {
                        let joined = handle
                            .join()
                            .map_err(|_| anyhow::anyhow!("video encoder thread panicked"))?;
                        if let Err(e) = joined {
                            return Err(e);
                        }
                    }
                    bail!("video encoder thread stopped unexpectedly");
                }
                Ok(())
            }
        }
    }

    fn finish(self) -> Result<()> {
        match self {
            Self::Direct(encoder) => encoder.finish(),
            Self::Threaded { tx, handle } => {
                drop(tx);
                let handle = handle
                    .ok_or_else(|| anyhow::anyhow!("video encoder thread missing"))?;
                handle
                    .join()
                    .map_err(|_| anyhow::anyhow!("video encoder thread panicked"))?
            }
        }
    }

    fn abort(mut self) {
        match &mut self {
            Self::Direct(encoder) => encoder.abort(),
            Self::Threaded { tx, handle } => {
                if let Some(tx) = tx.take() {
                    let _ = tx.send(EncodeMessage::Abort);
                }
                if let Some(handle) = handle.take() {
                    let _ = handle.join();
                }
            }
        }
    }
}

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
    analog_video: Option<AnalogVideoProcessor>,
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
        let analog_video = config
            .temporal
            .analog_video
            .is_active()
            .then(|| AnalogVideoProcessor::new(&config.temporal.analog_video));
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
            analog_video,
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
        let image = if let Some(processor) = &mut self.analog_video {
            processor.process(&image, frame_time.source_index)
        } else {
            image
        };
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
        let current = decode_frame_at(&self.input, &self.tools, &self.info, source_frame)?;
        let Some(current) = current else {
            bail!("could not decode source frame {source_frame}");
        };
        let shutter = &self.config.temporal.film_shutter;
        let native_frame = if shutter.is_active() {
            let prev = if source_frame > 0 {
                decode_frame_at(&self.input, &self.tools, &self.info, source_frame - 1)
                    .ok()
                    .flatten()
            } else {
                None
            };
            let next = if self
                .info
                .frame_count
                .is_none_or(|total| source_frame + 1 < total)
            {
                decode_frame_at(&self.input, &self.tools, &self.info, source_frame + 1)
                    .ok()
                    .flatten()
            } else {
                None
            };
            blend_shutter_frames(
                prev.as_ref(),
                &current,
                next.as_ref(),
                shutter.clamped_angle(),
            )
        } else {
            current
        };
        let frame_time = FrameTime {
            output_index: 0,
            source_index: source_frame,
            fps: self.info.fps.as_f64(),
        };
        if let Some(processor) = &mut self.analog_video {
            processor.reset();
        }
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

        let encoder = match FfmpegFrameEncoder::open(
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
        let mut writer = match FrameSink::new(encoder, self.config.parallel_encode) {
            Ok(w) => w,
            Err(e) => {
                source.abort();
                return Err(e);
            }
        };

        let mut output_index = 0u64;
        let mut backend_used: Option<String> = None;
        if let Some(processor) = &mut self.analog_video {
            processor.reset();
        }
        let shutter = self.config.temporal.film_shutter.clone();
        let shutter_angle = shutter.clamped_angle();
        let shutter_active = shutter.is_active();
        let mut pending_frame = None;
        let mut shutter_prev: Option<ImageBuf> = None;
        let mut shutter_curr: Option<ImageBuf> = None;
        let mut shutter_next: Option<ImageBuf> = None;
        if shutter_active {
            shutter_curr = Some(first_frame);
        } else {
            pending_frame = Some(first_frame);
        }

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
                let (native_frame, shutter_no_more) = if shutter_active {
                    if shutter_next.is_none() {
                        shutter_next = source.next_frame()?;
                    }
                    let curr = shutter_curr.as_ref().expect("shutter window current frame");
                    let blended = blend_shutter_frames(
                        shutter_prev.as_ref(),
                        curr,
                        shutter_next.as_ref(),
                        shutter_angle,
                    );
                    let no_more = shutter_next.is_none();
                    shutter_prev = shutter_curr.take();
                    shutter_curr = shutter_next.take();
                    (blended, no_more)
                } else {
                    let frame = match pending_frame.take() {
                        Some(frame) => frame,
                        None => match source.next_frame()? {
                            Some(frame) => frame,
                            None => break,
                        },
                    };
                    (frame, false)
                };
                let frame_time = self.plan.frame_time(output_index);
                let Some(rendered) = self.render_frame(&native_frame, frame_time, cancel)? else {
                    bail!("video render cancelled");
                };
                let used_backend = rendered.backend_used;
                writer.write_frame(rendered.image)?;
                backend_used = Some(used_backend);

                on_progress(VideoProgress {
                    output_frame: output_index,
                    total_frames: self.plan.frame_count,
                    source_frame: frame_time.source_index,
                    fps,
                });
                output_index += 1;
                if shutter_no_more && shutter_active {
                    break;
                }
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
            writer.abort();
            return Err(e);
        }

        let source_result = source.finish();
        let encoder_result = writer.finish();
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

fn decode_frame_at(
    input: &Path,
    tools: &FfmpegTools,
    info: &VideoInfo,
    source_frame: u64,
) -> Result<Option<ImageBuf>> {
    let mut source = FfmpegFrameSource::open(input, tools, info, source_frame, Some(1))?;
    let frame = match source.next_frame() {
        Ok(Some(frame)) => frame,
        Ok(None) => {
            source.abort();
            return Ok(None);
        }
        Err(e) => {
            source.abort();
            return Err(e);
        }
    };
    source.finish()?;
    Ok(Some(frame))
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
