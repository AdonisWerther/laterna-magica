//! Prepared video sessions: probe/timeline metadata, FFmpeg tools, clip-locked
//! auto exposure and the calibrated Studio look are set up once and reused
//! across all frames of a render or preview.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    DoubleExposureContext, FullFrameCoord, PreparedStudioRender, StudioEngine, StudioRecipe,
    UserStore, WorkflowMode,
};

use crate::ffmpeg::{
    AudioMode, FfmpegFrameEncoder, FfmpegFrameSource, FfmpegTools, VideoInfo, probe_video,
};
use crate::analog_video::AnalogVideoProcessor;
use crate::process::{
    VideoProgress, VideoRenderConfig, VideoRenderSummary, lock_summary, resolve_analog_video,
};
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
    inner_w: u32,
    inner_h: u32,
    out_w: u32,
    out_h: u32,
    film_is_positive: bool,
    film_is_bw: bool,
    paper_base_rec2020: Option<[f64; 3]>,
    even_frame_dims: bool,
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
        let (inner_w, inner_h) = scaled_dimensions(info.width, info.height, config.max_dim);
        let even_frame_dims = config.encode.pixel_format.starts_with("yuv420");
        let (out_w, out_h) = if recipe.paper_frame.active {
            spektrafilm_studio::paper_frame::framed_dimensions(
                inner_w,
                inner_h,
                &recipe.paper_frame,
                even_frame_dims,
            )
        } else {
            (inner_w, inner_h)
        };
        let overlay_dir = store.spektrafilm_overlay_dir();
        let overlay_opt = overlay_dir.is_dir().then_some(overlay_dir.as_path());
        let (film_is_positive, film_is_bw) = engine.resolve_film_traits(recipe, overlay_opt);
        let paper_base_rec2020 = if recipe.paper_frame.active {
            engine.resolve_paper_base_rec2020(recipe, overlay_opt)
        } else {
            None
        };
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
        let active_analog = resolve_analog_video(recipe, &config.temporal);
        let analog_video = active_analog
            .is_active()
            .then(|| AnalogVideoProcessor::try_new(active_analog))
            .transpose()
            .map_err(|e| anyhow!("failed to initialize analog video: {e}"))?;
        let prepare_elapsed_ms = started.elapsed().as_millis() as u64;

        Ok(Self {
            input: input.to_path_buf(),
            tools,
            info,
            plan,
            inner_w,
            inner_h,
            out_w,
            out_h,
            film_is_positive,
            film_is_bw,
            paper_base_rec2020,
            even_frame_dims,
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

    /// Apply optional final paper frame once after temporal motion and analog video.
    fn finalize_frame(&self, img: ImageBuf) -> ImageBuf {
        if self.render_recipe.paper_frame.active {
            spektrafilm_studio::paper_frame::apply_paper_frame_with_options(
                &img,
                &self.render_recipe.paper_frame,
                self.paper_base_rec2020,
                self.even_frame_dims,
            )
        } else {
            img
        }
    }

    /// Render one already-decoded linear Rec.2020 frame through the prepared
    /// look and temporal effects. Returns `Ok(None)` when `cancel` is raised.
    pub fn render_frame(
        &mut self,
        native_frame: &ImageBuf,
        frame_time: FrameTime,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<PreparedVideoFrame>> {
        let Some(mut looked) = self.render_look_frame(native_frame, frame_time, cancel)? else {
            return Ok(None);
        };
        if let Some(processor) = &mut self.analog_video {
            looked.image = processor.process(&looked.image, frame_time.source_index);
        }
        looked.image = self.finalize_frame(looked.image);
        Ok(Some(looked))
    }

    /// Render one frame through the Studio look and temporal film motion,
    /// stopping before the analog-video stage. Used by the streaming export
    /// path so `vhs-phys` can receive frames in timeline order with lookahead.
    fn render_look_frame(
        &mut self,
        native_frame: &ImageBuf,
        frame_time: FrameTime,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<PreparedVideoFrame>> {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(None);
        }
        let mut frame_recipe = self
            .config
            .temporal
            .prepare_recipe(&self.render_recipe, frame_time);
        // Disable whole-frame stages inside StudioEngine so analog video runs
        // once through the streaming AnalogVideoProcessor and paper_frame runs
        // once afterwards at the final output stage.
        frame_recipe.analog_video.enabled = false;
        frame_recipe.paper_frame.active = false;
        let de_ctx = self
            .config
            .second_exposure
            .as_deref()
            .map(DoubleExposureContext::new);
        let rendered = self
            .prepared_render
            .render_image_with_double_exposure(
                native_frame,
                &frame_recipe,
                &self.store,
                self.config.max_dim,
                Some(self.backend),
                de_ctx.as_ref(),
                self.locked_auto_exposure_ev,
                cancel,
            )
            .with_context(|| format!("failed rendering source frame {}", frame_time.source_index))?;
        let Some(rendered) = rendered else {
            return Ok(None);
        };
        let rendered_img = rendered.linear_rec2020;
        if rendered_img.width != self.inner_w || rendered_img.height != self.inner_h {
            bail!(
                "rendered frame is {}x{}, expected {}x{} (decoder/orientation mismatch?)",
                rendered_img.width,
                rendered_img.height,
                self.inner_w,
                self.inner_h
            );
        }
        let coord = FullFrameCoord::full(self.inner_w, self.inner_h);
        let motion = self
            .config
            .temporal
            .evaluate_for_size(frame_time, self.inner_w, self.inner_h);
        let image = motion.apply_with_film_info(
            &rendered_img,
            &self.config.temporal,
            self.film_is_positive,
            self.film_is_bw,
            coord,
        );
        Ok(Some(PreparedVideoFrame {
            source_frame: frame_time.source_index,
            image,
            backend_used: rendered.backend_used,
        }))
    }

    fn decode_native_frame(&self, source_frame: u64) -> Result<Option<ImageBuf>> {
        let current = decode_frame_at(&self.input, &self.tools, &self.info, source_frame)?;
        let Some(current) = current else {
            return Ok(None);
        };
        let shutter = &self.config.temporal.film_shutter;
        if !shutter.is_active() {
            return Ok(Some(current));
        }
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
        Ok(Some(blend_shutter_frames(
            prev.as_ref(),
            &current,
            next.as_ref(),
            shutter.clamped_angle(),
        )))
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
        if self
            .analog_video
            .as_ref()
            .is_some_and(|p| p.is_streaming())
        {
            return self.render_source_frame_streaming_analog(source_frame, cancel);
        }
        let Some(native_frame) = self.decode_native_frame(source_frame)? else {
            bail!("could not decode source frame {source_frame}");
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

    fn render_source_frame_streaming_analog(
        &mut self,
        source_frame: u64,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<PreparedVideoFrame>> {
        // vhs-phys needs a finite lookbehind/lookahead window around the
        // requested frame. A fresh session started three frames before the
        // target reproduces the same tape/timebase state as a full render;
        // frames past the clip end are handled by flushing the lookahead tail.
        //
        // Decode the whole window with ONE ffmpeg process instead of one
        // process per frame: this keeps preview scrubbing responsive and
        // avoids spawning a console window for every frame of the window.
        if let Some(processor) = &mut self.analog_video {
            processor.reset();
        }
        let fps = self.info.fps.as_f64();
        let window_start = source_frame.saturating_sub(3);
        let window_end = source_frame.saturating_add(2);
        let shutter = self.config.temporal.film_shutter.clone();
        let shutter_active = shutter.is_active();
        let shutter_angle = shutter.clamped_angle();
        let decode_start = if shutter_active {
            window_start.saturating_sub(1)
        } else {
            window_start
        };
        let decode_end = if shutter_active {
            window_end.saturating_add(1)
        } else {
            window_end
        };
        let decode_count = decode_end.saturating_sub(decode_start).saturating_add(1);
        let mut source = FfmpegFrameSource::open(
            &self.input,
            &self.tools,
            &self.info,
            decode_start,
            Some(decode_count),
        )?;
        let mut decoded: Vec<ImageBuf> = Vec::new();
        let read_result: Result<()> = (|| {
            while let Some(frame) = source.next_frame()? {
                decoded.push(frame);
            }
            Ok(())
        })();
        if let Err(err) = read_result {
            source.abort();
            return Err(err);
        }
        source.finish()?;
        let frame_at = |index: u64| -> Option<&ImageBuf> {
            if index < decode_start {
                return None;
            }
            let offset = usize::try_from(index - decode_start).ok()?;
            decoded.get(offset)
        };

        let mut last_backend = String::new();
        let mut pushed_any = false;
        for index in window_start..=window_end {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Ok(None);
            }
            let Some(current) = frame_at(index) else {
                break;
            };
            let native = if shutter_active {
                let previous = index.checked_sub(1).and_then(frame_at);
                let next = frame_at(index.saturating_add(1));
                blend_shutter_frames(previous, current, next, shutter_angle)
            } else {
                current.clone()
            };
            let frame_time = FrameTime {
                output_index: index.saturating_sub(window_start),
                source_index: index,
                fps,
            };
            let Some(look) = self.render_look_frame(&native, frame_time, cancel)? else {
                return Ok(None);
            };
            last_backend = look.backend_used.clone();
            let emitted = self
                .analog_video
                .as_mut()
                .expect("streaming analog processor")
                .push_sequential(&look.image, index)
                .map_err(|e| anyhow!("vhs-phys: {e}"))?;
            pushed_any = true;
            for (source_index, image) in emitted {
                if source_index == source_frame {
                    let image = self.finalize_frame(image);
                    return Ok(Some(PreparedVideoFrame {
                        source_frame,
                        image,
                        backend_used: last_backend,
                    }));
                }
            }
        }
        let tail = self
            .analog_video
            .as_mut()
            .expect("streaming analog processor")
            .finish_sequential()
            .map_err(|e| anyhow!("vhs-phys: {e}"))?;
        for (source_index, image) in tail {
            if source_index == source_frame {
                let image = self.finalize_frame(image);
                return Ok(Some(PreparedVideoFrame {
                    source_frame,
                    image,
                    backend_used: last_backend,
                }));
            }
        }
        if !pushed_any {
            bail!("could not decode source frame {source_frame}");
        }
        bail!("vhs-phys did not produce source frame {source_frame}")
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

        let mut input_index = 0u64;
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
                    if input_index >= total {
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
                let frame_time = self.plan.frame_time(input_index);
                let Some(looked) = self.render_look_frame(&native_frame, frame_time, cancel)?
                else {
                    bail!("video render cancelled");
                };
                if let Some(processor) = &mut self.analog_video {
                    let emitted = processor
                        .push_sequential(&looked.image, frame_time.source_index)
                        .map_err(|e| anyhow!("analog video: {e}"))?;
                    for (source_index, image) in emitted {
                        let image = if self.render_recipe.paper_frame.active {
                            spektrafilm_studio::paper_frame::apply_paper_frame_with_options(
                                &image,
                                &self.render_recipe.paper_frame,
                                self.paper_base_rec2020,
                                self.even_frame_dims,
                            )
                        } else {
                            image
                        };
                        writer.write_frame(image)?;
                        backend_used = Some(looked.backend_used.clone());
                        on_progress(VideoProgress {
                            output_frame: output_index,
                            total_frames: self.plan.frame_count,
                            source_frame: source_index,
                            fps,
                        });
                        output_index += 1;
                    }
                } else {
                    let image = if self.render_recipe.paper_frame.active {
                        spektrafilm_studio::paper_frame::apply_paper_frame_with_options(
                            &looked.image,
                            &self.render_recipe.paper_frame,
                            self.paper_base_rec2020,
                            self.even_frame_dims,
                        )
                    } else {
                        looked.image
                    };
                    writer.write_frame(image)?;
                    backend_used = Some(looked.backend_used);
                    on_progress(VideoProgress {
                        output_frame: output_index,
                        total_frames: self.plan.frame_count,
                        source_frame: frame_time.source_index,
                        fps,
                    });
                    output_index += 1;
                }
                input_index += 1;
                if shutter_no_more && shutter_active {
                    break;
                }
            }
            if let Some(processor) = &mut self.analog_video {
                let tail = processor
                    .finish_sequential()
                    .map_err(|e| anyhow!("analog video: {e}"))?;
                for (source_index, image) in tail {
                    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                        bail!("video render cancelled");
                    }
                    let image = if self.render_recipe.paper_frame.active {
                        spektrafilm_studio::paper_frame::apply_paper_frame_with_options(
                            &image,
                            &self.render_recipe.paper_frame,
                            self.paper_base_rec2020,
                            self.even_frame_dims,
                        )
                    } else {
                        image
                    };
                    writer.write_frame(image)?;
                    on_progress(VideoProgress {
                        output_frame: output_index,
                        total_frames: self.plan.frame_count,
                        source_frame: source_index,
                        fps,
                    });
                    output_index += 1;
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

    /// Render frames sequentially from `start_frame` (inclusive) to
    /// `end_frame_exclusive` (exclusive; `None` = clip end) through the same
    /// look, shutter, temporal-motion and analog-video pipeline used by
    /// `render_to_file`, without encoding to disk.
    ///
    /// `on_frame` receives every finished frame (including lookahead output
    /// from streaming analog models); returning `false` stops playback early.
    /// Returns the number of emitted frames. Intended for interactive preview
    /// playback: one decoder process and one prepared session serve a whole
    /// playback run, unlike [`Self::render_source_frame`] which seeks per
    /// requested frame.
    pub fn render_sequence<F>(
        &mut self,
        start_frame: u64,
        end_frame_exclusive: Option<u64>,
        cancel: Option<&AtomicBool>,
        mut on_frame: F,
    ) -> Result<u64>
    where
        F: FnMut(PreparedVideoFrame) -> bool,
    {
        if let Some(total) = self.info.frame_count {
            if start_frame >= total {
                bail!("start_frame {start_frame} is outside the source clip ({total} frames)");
            }
        }
        let end = end_frame_exclusive
            .unwrap_or_else(|| self.info.frame_count.unwrap_or(u64::MAX));
        if end <= start_frame {
            return Ok(0);
        }
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(0);
        }
        let decode_limit = end_frame_exclusive.map(|e| e.saturating_sub(start_frame));
        let fps = self.info.fps.as_f64();
        let mut source = FfmpegFrameSource::open(
            &self.input,
            &self.tools,
            &self.info,
            start_frame,
            decode_limit,
        )?;
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            source.abort();
            return Ok(0);
        }
        let first_frame = match source.next_frame() {
            Ok(Some(frame)) => frame,
            Ok(None) => {
                source.finish()?;
                return Ok(0);
            }
            Err(e) => {
                source.abort();
                return Err(e);
            }
        };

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

        let mut input_index = 0u64;
        let mut emitted = 0u64;
        let mut stopped = false;
        let frame_loop: Result<()> = (|| {
            loop {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    stopped = true;
                    break;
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
                let source_index = start_frame + input_index;
                let frame_time = FrameTime {
                    output_index: input_index,
                    source_index,
                    fps,
                };
                let Some(looked) = self.render_look_frame(&native_frame, frame_time, cancel)?
                else {
                    stopped = true;
                    break;
                };
                if let Some(processor) = &mut self.analog_video {
                    let outputs = processor
                        .push_sequential(&looked.image, frame_time.source_index)
                        .map_err(|e| anyhow!("analog video: {e}"))?;
                    for (emitted_index, image) in outputs {
                        let image = if self.render_recipe.paper_frame.active {
                            spektrafilm_studio::paper_frame::apply_paper_frame_with_options(
                                &image,
                                &self.render_recipe.paper_frame,
                                self.paper_base_rec2020,
                                self.even_frame_dims,
                            )
                        } else {
                            image
                        };
                        let keep_going = on_frame(PreparedVideoFrame {
                            source_frame: emitted_index,
                            image,
                            backend_used: looked.backend_used.clone(),
                        });
                        emitted += 1;
                        if !keep_going {
                            stopped = true;
                            break;
                        }
                    }
                } else {
                    let image = if self.render_recipe.paper_frame.active {
                        spektrafilm_studio::paper_frame::apply_paper_frame_with_options(
                            &looked.image,
                            &self.render_recipe.paper_frame,
                            self.paper_base_rec2020,
                            self.even_frame_dims,
                        )
                    } else {
                        looked.image
                    };
                    let keep_going = on_frame(PreparedVideoFrame {
                        source_frame: frame_time.source_index,
                        image,
                        backend_used: looked.backend_used,
                    });
                    emitted += 1;
                    if !keep_going {
                        stopped = true;
                    }
                }
                if stopped {
                    break;
                }
                input_index += 1;
                if shutter_no_more && shutter_active {
                    break;
                }
            }
            if !stopped {
                if let Some(processor) = &mut self.analog_video {
                    let tail = processor
                        .finish_sequential()
                        .map_err(|e| anyhow!("analog video: {e}"))?;
                    for (emitted_index, image) in tail {
                        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                            stopped = true;
                            break;
                        }
                        let image = if self.render_recipe.paper_frame.active {
                            spektrafilm_studio::paper_frame::apply_paper_frame_with_options(
                                &image,
                                &self.render_recipe.paper_frame,
                                self.paper_base_rec2020,
                                self.even_frame_dims,
                            )
                        } else {
                            image
                        };
                        let keep_going = on_frame(PreparedVideoFrame {
                            source_frame: emitted_index,
                            image,
                            backend_used: String::new(),
                        });
                        emitted += 1;
                        if !keep_going {
                            stopped = true;
                            break;
                        }
                    }
                }
            }
            Ok(())
        })();

        if let Some(processor) = &mut self.analog_video {
            processor.reset();
        }
        if let Err(err) = frame_loop {
            source.abort();
            return Err(err);
        }
        if stopped {
            source.abort();
            return Ok(emitted);
        }
        source.finish()?;
        Ok(emitted)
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
