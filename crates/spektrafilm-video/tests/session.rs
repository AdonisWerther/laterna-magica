//! Integration tests for `PreparedVideoSession` parity, reuse and cancellation.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{
    ExportBackend, FullFrameCoord, StudioEngine, StudioRecipe, UserStore, WorkingColorSpace,
};
use spektrafilm_video::{
    AnalogVideoModel, AnalogVideoParams, AnalogVideoProcessor, AudioMode, ClipRange, CrtParams,
    FfmpegFrameEncoder, FfmpegFrameSource, FfmpegTools, FilmBreathParams, FrameTime,
    GateWeaveParams, PreparedVideoSession, ShutterParams, TapePreset, TapeSignalParams, TapeSpeed,
    TemporalParams, TubeKind, VideoRenderConfig, VhsPhysParams, VhsPhysPreset, VhsPhysStandard,
    apply_analog_video_frame, blend_shutter_frames, probe_video, render_video_file,
};

fn tools_or_skip() -> Option<FfmpegTools> {
    match FfmpegTools::discover(None) {
        Ok(tools) => Some(tools),
        Err(e) => {
            eprintln!("skipping FFmpeg session test: {e}");
            None
        }
    }
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("data")
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "spektrafilm-video-session-{tag}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_clip(tools: &FfmpegTools, path: &Path, frames: u32) {
    let out = Command::new(&tools.ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x240:rate=24",
            "-frames:v",
            &frames.to_string(),
            "-vf",
            "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "16",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(path)
        .output()
        .expect("spawn ffmpeg");
    assert!(
        out.status.success(),
        "ffmpeg failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn neutral_recipe() -> StudioRecipe {
    let mut recipe = StudioRecipe::neutral_original();
    recipe.export.backend = ExportBackend::CpuF64;
    recipe.export.output_color_space = WorkingColorSpace::Srgb;
    recipe
}

fn decode_all(tools: &FfmpegTools, path: &Path) -> Vec<ImageBuf> {
    let info = probe_video(path, tools).expect("probe rendered output");
    let mut src =
        FfmpegFrameSource::open(path, tools, &info, 0, None).expect("open rendered output");
    let mut frames = Vec::new();
    while let Some(frame) = src.next_frame().expect("decode rendered frame") {
        frames.push(frame);
    }
    src.finish().expect("finish reading rendered output");
    frames
}

fn max_abs_diff(a: &ImageBuf, b: &ImageBuf) -> f64 {
    assert_eq!(a.data.len(), b.data.len());
    a.data
        .iter()
        .zip(b.data.iter())
        .map(|(x, y)| {
            (spektrafilm_math::precision::to_f64(*x) - spektrafilm_math::precision::to_f64(*y))
                .abs()
        })
        .fold(0.0_f64, f64::max)
}

#[test]
fn prepared_session_reuses_state_and_matches_direct_engine_frame() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("reuse");
    let input = dir.join("input.mp4");
    make_clip(&tools, &input, 8);

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let mut recipe = StudioRecipe::default();
    recipe.export.backend = ExportBackend::CpuF64;
    recipe.export.output_color_space = WorkingColorSpace::Srgb;
    recipe.runtime.film_render.grain.active = true;
    assert!(recipe.runtime.camera.auto_exposure);

    let temporal = TemporalParams {
        seed: 20261229,
        animate_grain: true,
        grain_hold_frames: 1,
        film_breath: FilmBreathParams {
            enabled: true,
            period: 2,
            length: 12,
            exposure: 30.0,
            contrast: 10.0,
            color: 20.0,
            impact: 100.0,
        },
        gate_weave: GateWeaveParams {
            enabled: true,
            auto_zoom: true,
            period: 3,
            length: 12,
            translate_curve_x: 20.0,
            translate_curve_y: 20.0,
            rotate_curve: 10.0,
            ..GateWeaveParams::default()
        },
        ..TemporalParams::default()
    };
    let config = VideoRenderConfig {
        temporal: temporal.clone(),
        range: ClipRange::new(2, Some(4)),
        max_dim: Some(160),
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        stabilize_auto_exposure: true,
        ..VideoRenderConfig::default()
    };

    let mut session =
        PreparedVideoSession::prepare(&input, &recipe, &config, &engine, &store).expect("prepare");
    assert_eq!(session.info().frame_count, Some(8));
    assert_eq!(session.plan().start_frame, 2);
    assert_eq!(session.plan().frame_count, Some(4));
    assert_eq!(session.output_dimensions(), (160, 120));
    let locked_ev = session.locked_auto_exposure_ev();
    assert!(locked_ev.is_some());
    assert!(session.prepare_elapsed_ms() < 60_000);

    // Render the trimmed range twice through the same prepared session.
    let out1 = dir.join("out1.mp4");
    let mut progress = Vec::new();
    let summary1 = session
        .render_to_file(&out1, None, |p| progress.push(p))
        .expect("first session render");
    assert_eq!(summary1.frames_rendered, 4);
    assert_eq!(summary1.start_frame, 2);
    assert_eq!((summary1.output_width, summary1.output_height), (160, 120));
    assert_eq!(summary1.locked_auto_exposure_ev, locked_ev);
    assert_eq!(
        progress.iter().map(|p| p.source_frame).collect::<Vec<_>>(),
        vec![2, 3, 4, 5]
    );

    let out2 = dir.join("out2.mp4");
    let summary2 = session
        .render_to_file(&out2, None, |_| {})
        .expect("second session render");
    assert_eq!(summary2.frames_rendered, 4);
    assert_eq!(summary2.locked_auto_exposure_ev, locked_ev);
    let frames1 = decode_all(&tools, &out1);
    let frames2 = decode_all(&tools, &out2);
    assert_eq!(frames1.len(), 4);
    assert_eq!(frames2.len(), 4);
    for (i, (a, b)) in frames1.iter().zip(frames2.iter()).enumerate() {
        let diff = max_abs_diff(a, b);
        assert!(diff < 1e-4, "session reuse drifted at frame {i}: {diff}");
    }

    // Wrapper must produce the same rendered clip as the session path.
    let out3 = dir.join("out3.mp4");
    render_video_file(
        &input,
        &out3,
        &recipe,
        &config,
        &engine,
        &store,
        None,
        |_| {},
    )
    .expect("wrapper render");
    let frames3 = decode_all(&tools, &out3);
    assert_eq!(frames3.len(), 4);
    for (i, (a, b)) in frames1.iter().zip(frames3.iter()).enumerate() {
        let diff = max_abs_diff(a, b);
        assert!(diff < 1e-4, "wrapper drifted at frame {i}: {diff}");
    }

    // Direct single-frame preview must match a fresh uncached engine render
    // using the same clip-locked EV, recipe seed and temporal motion.
    let preview = session
        .render_source_frame(3, None)
        .expect("preview frame")
        .expect("not cancelled");
    assert_eq!(preview.source_frame, 3);

    let info = probe_video(&input, &tools).unwrap();
    let mut source = FfmpegFrameSource::open(&input, &tools, &info, 3, Some(1)).unwrap();
    let native = source.next_frame().unwrap().unwrap();
    source.finish().unwrap();
    let frame_time = FrameTime {
        output_index: 0,
        source_index: 3,
        fps: 24.0,
    };
    let frame_recipe = temporal.prepare_recipe(&recipe, frame_time);
    let rendered = engine
        .render_image_with_locked_ae(
            &native,
            &frame_recipe,
            &store,
            Some(160),
            Some(ExportBackend::CpuF64),
            locked_ev.unwrap(),
            None,
        )
        .unwrap()
        .unwrap()
        .linear_rec2020;
    let motion = temporal.evaluate_for_size(frame_time, 160, 120);
    let expected = motion.apply(&rendered, &temporal, FullFrameCoord::full(160, 120));
    let diff = max_abs_diff(&preview.image, &expected);
    assert!(
        diff <= 1e-12,
        "prepared preview must match direct engine render (diff {diff})"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn prepared_session_reports_out_of_range_preview_frame() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("preview-range");
    let input = dir.join("input.mp4");
    make_clip(&tools, &input, 4);

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let mut recipe = StudioRecipe::default();
    recipe.export.backend = ExportBackend::CpuF64;
    let config = VideoRenderConfig {
        range: ClipRange::new(0, None),
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        ..VideoRenderConfig::default()
    };
    let mut session =
        PreparedVideoSession::prepare(&input, &recipe, &config, &engine, &store).unwrap();
    let err = session
        .render_source_frame(999, None)
        .expect_err("out-of-range source frame must fail");
    assert!(
        err.to_string().contains("outside the source clip")
            || err.to_string().contains("decoder ended")
            || err.to_string().contains("could not decode"),
        "unexpected error: {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shutter_integration_blends_neighbour_frames_into_export_and_preview() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("shutter");
    let input = dir.join("input.mp4");
    make_clip(&tools, &input, 3);
    let source_frames = decode_all(&tools, &input);
    assert_eq!(source_frames.len(), 3);

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let recipe = neutral_recipe();
    let config = VideoRenderConfig {
        temporal: TemporalParams {
            film_shutter: ShutterParams {
                enabled: true,
                angle_deg: 180.0,
            },
            ..TemporalParams::default()
        },
        range: ClipRange::new(0, None),
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        ..VideoRenderConfig::default()
    };
    let mut session =
        PreparedVideoSession::prepare(&input, &recipe, &config, &engine, &store).expect("prepare");

    // Preview of the middle frame must integrate both neighbours in linear light.
    let expected_mid = blend_shutter_frames(
        Some(&source_frames[0]),
        &source_frames[1],
        Some(&source_frames[2]),
        180.0,
    );
    let preview = session
        .render_source_frame(1, None)
        .expect("preview frame")
        .expect("not cancelled");
    assert_eq!(
        preview.image.data, expected_mid.data,
        "neutral passthrough preview must equal the linear-light shutter blend"
    );

    // Full export must emit all three frames with edge-folded first/last frames.
    let out = dir.join("shutter.mp4");
    let mut seen = Vec::new();
    let summary = session
        .render_to_file(&out, None, |p| seen.push(p.output_frame))
        .expect("shutter render");
    assert_eq!(summary.frames_rendered, 3);
    assert_eq!(seen, vec![0, 1, 2]);
    let rendered = decode_all(&tools, &out);
    assert_eq!(rendered.len(), 3);
    let expected_first =
        blend_shutter_frames(None, &source_frames[0], Some(&source_frames[1]), 180.0);
    let expected_last =
        blend_shutter_frames(Some(&source_frames[1]), &source_frames[2], None, 180.0);
    // Encode the expected blends through the same FFmpeg settings as the
    // reference; both outputs must match frame-for-frame.
    let reference = dir.join("reference.mp4");
    let info = probe_video(&input, &tools).unwrap();
    let (w, h) = session.output_dimensions();
    let mut encoder = FfmpegFrameEncoder::open(
        &tools,
        &input,
        &reference,
        info.fps,
        w,
        h,
        0.0,
        None,
        AudioMode::None,
        &config.encode,
        true,
    )
    .expect("open reference encoder");
    for frame in [&expected_first, &expected_mid, &expected_last] {
        encoder.write_frame(frame).expect("encode reference frame");
    }
    encoder.finish().expect("finish reference encode");
    let reference_frames = decode_all(&tools, &reference);
    assert_eq!(reference_frames.len(), 3);
    for (i, (actual, expected)) in rendered.iter().zip(reference_frames.iter()).enumerate() {
        let diff = max_abs_diff(actual, expected);
        assert!(diff < 1e-4, "shutter export mismatch at frame {i}: {diff}");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn parallel_encode_matches_sequential_output_frame_for_frame() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("parallel");
    let input = dir.join("input.mp4");
    make_clip(&tools, &input, 6);

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let recipe = neutral_recipe();
    let mut config = VideoRenderConfig {
        temporal: TemporalParams::default(),
        range: ClipRange::new(0, Some(6)),
        max_dim: Some(160),
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        parallel_encode: true,
        ..VideoRenderConfig::default()
    };

    let sequential_out = dir.join("sequential.mp4");
    config.parallel_encode = false;
    let mut sequential = PreparedVideoSession::prepare(&input, &recipe, &config, &engine, &store)
        .expect("prepare sequential");
    let mut seq_progress = Vec::new();
    let seq_summary = sequential
        .render_to_file(&sequential_out, None, |p| seq_progress.push(p.output_frame))
        .expect("sequential render");
    assert_eq!(seq_summary.frames_rendered, 6);
    assert_eq!(seq_progress, vec![0, 1, 2, 3, 4, 5]);

    let parallel_out = dir.join("parallel.mp4");
    config.parallel_encode = true;
    let mut parallel = PreparedVideoSession::prepare(&input, &recipe, &config, &engine, &store)
        .expect("prepare parallel");
    let mut par_progress = Vec::new();
    let par_summary = parallel
        .render_to_file(&parallel_out, None, |p| par_progress.push(p.output_frame))
        .expect("parallel render");
    assert_eq!(par_summary.frames_rendered, 6);
    assert_eq!(par_progress, vec![0, 1, 2, 3, 4, 5]);

    let seq_frames = decode_all(&tools, &sequential_out);
    let par_frames = decode_all(&tools, &parallel_out);
    assert_eq!(seq_frames.len(), 6);
    assert_eq!(par_frames.len(), 6);
    for (i, (a, b)) in seq_frames.iter().zip(par_frames.iter()).enumerate() {
        let diff = max_abs_diff(a, b);
        assert!(
            diff <= 1e-9,
            "parallel encoder drifted from sequential at frame {i}: {diff}"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn analog_video_preview_and_export_are_deterministic() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("analog");
    let input = dir.join("input.mp4");
    make_clip(&tools, &input, 3);
    let source_frames = decode_all(&tools, &input);
    assert_eq!(source_frames.len(), 3);

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let recipe = neutral_recipe();
    let analog = AnalogVideoParams {
        enabled: true,
        tape: TapeSignalParams {
            enabled: true,
            preset: TapePreset::VhsWorn,
            seed: 42,
            tape_speed: TapeSpeed::Lp,
            wear: 1.2,
        },
        crt: CrtParams {
            enabled: true,
            curvature: 0.12,
            scanline_strength: 0.25,
            scanline_count: 180.0,
            aperture_grille: 0.25,
            triad_columns: 160.0,
            bloom: 0.2,
            bloom_radius: 0.015,
            vignette: 0.18,
            phosphor_persistence: 0.3,
        },
        ..AnalogVideoParams::default()
    };
    let config = VideoRenderConfig {
        temporal: TemporalParams {
            analog_video: analog.clone(),
            ..TemporalParams::default()
        },
        range: ClipRange::new(0, Some(3)),
        max_dim: None,
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        ..VideoRenderConfig::default()
    };
    let mut session =
        PreparedVideoSession::prepare(&input, &recipe, &config, &engine, &store).expect("prepare");

    let expected_mid = apply_analog_video_frame(&source_frames[1], &analog, 1);
    let preview_a = session
        .render_source_frame(1, None)
        .expect("analog preview")
        .expect("not cancelled");
    let preview_b = session
        .render_source_frame(1, None)
        .expect("analog preview repeated")
        .expect("not cancelled");
    assert_eq!(preview_a.source_frame, 1);
    assert_eq!(
        preview_a.image.data, expected_mid.data,
        "prepared analog preview must match one-shot analog frame processing"
    );
    assert_eq!(preview_a.image.data, preview_b.image.data);
    let changed = max_abs_diff(&preview_a.image, &source_frames[1]);
    assert!(
        changed > 1e-3,
        "analog video chain should visibly change the frame (diff {changed})"
    );

    let out = dir.join("analog.mp4");
    let summary = session
        .render_to_file(&out, None, |_| {})
        .expect("analog export");
    assert_eq!(summary.frames_rendered, 3);
    assert_eq!((summary.output_width, summary.output_height), (320, 240));
    let rendered = decode_all(&tools, &out);
    assert_eq!(rendered.len(), 3);
    let frame_diff = max_abs_diff(&rendered[0], &rendered[1]);
    assert!(
        frame_diff > 1e-4,
        "consecutive analog frames should not collapse to identical pixels: {frame_diff}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn vhs_phys_streaming_export_and_preview_are_deterministic() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("vhsphys");
    let input = dir.join("input.mp4");
    make_clip(&tools, &input, 6);
    let source_frames = decode_all(&tools, &input);
    assert_eq!(source_frames.len(), 6);

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let recipe = neutral_recipe();
    let vhs_params = VhsPhysParams {
        preset: VhsPhysPreset::DirtyHeads,
        standard: VhsPhysStandard::Ntsc,
        seed: 11,
        camera_tube: TubeKind::Off,
        extra_toml: "[tape]\npasses = 2".to_string(),
    };
    let analog = AnalogVideoParams {
        enabled: true,
        model: AnalogVideoModel::VhsPhys,
        vhs_phys: vhs_params.clone(),
        ..AnalogVideoParams::default()
    };
    let config = VideoRenderConfig {
        temporal: TemporalParams {
            analog_video: analog.clone(),
            ..TemporalParams::default()
        },
        range: ClipRange::new(0, Some(6)),
        max_dim: None,
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        ..VideoRenderConfig::default()
    };
    let mut session =
        PreparedVideoSession::prepare(&input, &recipe, &config, &engine, &store).expect("prepare");

    // Reference stream built directly from the neutral source frames.
    let mut stream = AnalogVideoProcessor::try_new(&analog).expect("init vhs-phys");
    let mut expected: Vec<(u64, ImageBuf)> = Vec::new();
    for (idx, frame) in source_frames.iter().enumerate() {
        expected.extend(
            stream
                .push_sequential(frame, idx as u64)
                .expect("stream push"),
        );
    }
    expected.extend(stream.finish_sequential().expect("stream finish"));
    assert_eq!(expected.len(), 6);
    assert_eq!(
        expected.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
        vec![0, 1, 2, 3, 4, 5]
    );
    let expected_frame3 = &expected[3].1;
    let changed = max_abs_diff(expected_frame3, &source_frames[3]);
    assert!(
        changed > 1e-3,
        "vhs-phys must visibly change the frame (diff {changed})"
    );

    let preview = session
        .render_source_frame(3, None)
        .expect("vhs-phys preview")
        .expect("not cancelled");
    assert_eq!(preview.source_frame, 3);
    let diff = max_abs_diff(&preview.image, expected_frame3);
    assert!(
        diff <= 1e-12,
        "vhs-phys preview must match the streaming reference frame (diff {diff})"
    );
    let preview_again = session
        .render_source_frame(3, None)
        .expect("vhs-phys preview repeated")
        .expect("not cancelled");
    assert_eq!(preview.image.data, preview_again.image.data);

    let out = dir.join("vhsphys.mp4");
    let mut progress = Vec::new();
    let summary = session
        .render_to_file(&out, None, |p| progress.push((p.output_frame, p.source_frame)))
        .expect("vhs-phys export");
    assert_eq!(summary.frames_rendered, 6);
    assert_eq!((summary.output_width, summary.output_height), (320, 240));
    assert_eq!(
        progress,
        vec![(0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5)]
    );
    let rendered = decode_all(&tools, &out);
    assert_eq!(rendered.len(), 6);
    let frame_diff = max_abs_diff(&rendered[0], &rendered[3]);
    assert!(
        frame_diff > 1e-4,
        "consecutive vhs-phys frames should differ: {frame_diff}"
    );

    // No extra frames may leak from lookahead buffering.
    let out_trim = dir.join("vhsphys-trim.mp4");
    let trim_config = VideoRenderConfig {
        range: ClipRange::new(1, Some(3)),
        ..config.clone()
    };
    let mut trimmed =
        PreparedVideoSession::prepare(&input, &recipe, &trim_config, &engine, &store)
            .expect("prepare trimmed");
    let trimmed_summary = trimmed
        .render_to_file(&out_trim, None, |_| {})
        .expect("trimmed vhs-phys export");
    assert_eq!(trimmed_summary.frames_rendered, 3);
    assert_eq!(decode_all(&tools, &out_trim).len(), 3);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn render_sequence_matches_single_frame_preview_and_stops_early() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("sequence");
    let input = dir.join("input.mp4");
    make_clip(&tools, &input, 6);

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let recipe = neutral_recipe();
    let config = VideoRenderConfig {
        temporal: TemporalParams::default(),
        range: ClipRange::new(0, Some(6)),
        max_dim: None,
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        ..VideoRenderConfig::default()
    };
    let mut session =
        PreparedVideoSession::prepare(&input, &recipe, &config, &engine, &store).expect("prepare");

    // Sequential playback of frames 1..=4 (end exclusive) must emit exactly
    // those source frames in order and match the single-frame preview path.
    let mut frames: Vec<(u64, ImageBuf)> = Vec::new();
    let emitted = session
        .render_sequence(1, Some(5), None, |frame| {
            frames.push((frame.source_frame, frame.image));
            true
        })
        .expect("sequence render");
    assert_eq!(emitted, 4);
    assert_eq!(
        frames.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    for (index, image) in &frames {
        assert_eq!((image.width, image.height), (320, 240));
        let preview = session
            .render_source_frame(*index, None)
            .expect("preview")
            .expect("not cancelled");
        let diff = max_abs_diff(image, &preview.image);
        assert!(
            diff <= 1e-9,
            "sequence frame {index} drifted from single-frame preview: {diff}"
        );
    }

    // Returning false from the callback stops early and aborts the decoder.
    let mut seen = 0u64;
    let emitted_early = session
        .render_sequence(0, Some(6), None, |_| {
            seen += 1;
            false
        })
        .expect("early stop sequence");
    assert_eq!(emitted_early, 1);
    assert_eq!(seen, 1);

    // A pre-raised cancellation flag emits nothing.
    let cancel = std::sync::atomic::AtomicBool::new(true);
    let emitted_cancelled = session
        .render_sequence(0, Some(6), Some(&cancel), |_| true)
        .expect("cancelled sequence");
    assert_eq!(emitted_cancelled, 0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn filtered_decode_update_look_and_xpan_crop_export() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("crop-filter-update");
    let input = dir.join("input.mp4");
    make_clip(&tools, &input, 6);

    let info = probe_video(&input, &tools).expect("probe input");
    // 1. Direct FfmpegFrameSource::open_filtered with crop + scale
    let filter = spektrafilm_video::DecodeFilter {
        rotation: spektrafilm_studio::Rotation90::Deg0,
        crop: Some((20, 40, 260, 100)),
        scale: Some((130, 50)),
    };
    let mut src =
        FfmpegFrameSource::open_filtered(&input, &tools, &info, 0, Some(2), filter)
            .expect("open filtered");
    assert_eq!(src.decode_dimensions(), (130, 50));
    let f0 = src.next_frame().unwrap().unwrap();
    assert_eq!((f0.width, f0.height), (130, 50));
    let f1 = src.next_frame().unwrap().unwrap();
    assert_eq!((f1.width, f1.height), (130, 50));
    src.finish().unwrap();

    // 2. PreparedVideoSession with fast_decode_scale=true + update_look keeps parity
    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let mut recipe = neutral_recipe();
    recipe.crop = spektrafilm_studio::CropParams::centered_for_aspect(
        info.width,
        info.height,
        spektrafilm_studio::CropAspectPreset::XPan,
        spektrafilm_studio::CropOrientation::Landscape,
    );
    let preview_cfg = VideoRenderConfig {
        range: ClipRange::new(0, Some(6)),
        max_dim: Some(160),
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        fast_decode_scale: true,
        ..VideoRenderConfig::default()
    };
    let mut session =
        PreparedVideoSession::prepare(&input, &recipe, &preview_cfg, &engine, &store)
            .expect("prepare preview session");
    session.set_post_film_cache(true);
    let (pw, ph) = session.output_dimensions();
    assert_eq!(pw % 2, 0);
    assert_eq!(ph % 2, 0);
    let p_ar = pw as f64 / ph as f64;
    assert!((p_ar - 65.0 / 24.0).abs() < 0.15, "preview XPan ar={p_ar:.3} ({pw}x{ph})");
    let frame_a = session
        .render_source_frame(2, None)
        .unwrap()
        .unwrap();
    assert_eq!((frame_a.image.width, frame_a.image.height), (pw, ph));

    // update_look toggling post-film analog FX reuses decoded frame cache cleanly
    let mut vhs_recipe = recipe.clone();
    vhs_recipe.analog_video.enabled = true;
    vhs_recipe.analog_video.model = AnalogVideoModel::NtscRs;
    session
        .update_look(&vhs_recipe, &preview_cfg, &engine, &store)
        .expect("update_look");
    let frame_b = session
        .render_source_frame(2, None)
        .unwrap()
        .unwrap();
    assert_eq!((frame_b.image.width, frame_b.image.height), (pw, ph));
    assert!(max_abs_diff(&frame_a.image, &frame_b.image) > 1e-3);

    // 3. Full linear-light yuv420p export with XPan crop produces valid even dims & ~65:24 ratio
    let export_cfg = VideoRenderConfig {
        range: ClipRange::new(0, Some(3)),
        max_dim: None,
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        fast_decode_scale: false,
        ..VideoRenderConfig::default()
    };
    let out_mp4 = dir.join("xpan_crop.mp4");
    let summary = render_video_file(
        &input,
        &out_mp4,
        &recipe,
        &export_cfg,
        &engine,
        &store,
        None,
        |_| {},
    )
    .expect("xpan crop video export");
    assert_eq!(summary.frames_rendered, 3);
    assert_eq!(summary.output_width % 2, 0);
    assert_eq!(summary.output_height % 2, 0);
    let exp_ar = summary.output_width as f64 / summary.output_height as f64;
    assert!(
        (exp_ar - 65.0 / 24.0).abs() < 0.08,
        "export XPan ar={exp_ar:.3} ({}x{})",
        summary.output_width,
        summary.output_height
    );
    assert_eq!(decode_all(&tools, &out_mp4).len(), 3);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rotation_90_180_270_video_parity_and_crop_export() {
    use spektrafilm_studio::{CropAspectPreset, CropOrientation, CropParams, Rotation90};
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("rot-parity");
    let input = dir.join("quadrants.mp4");
    // Build a 160x100 clip with 4 distinct quadrant colors:
    // TL = red, TR = green, BL = blue, BR = yellow.
    let status = std::process::Command::new(&tools.ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=80x50:r=24:d=0.25",
            "-f",
            "lavfi",
            "-i",
            "color=c=lime:s=80x50:r=24:d=0.25",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=80x50:r=24:d=0.25",
            "-f",
            "lavfi",
            "-i",
            "color=c=yellow:s=80x50:r=24:d=0.25",
            "-filter_complex",
            "[0:v][1:v]hstack=inputs=2[top];[2:v][3:v]hstack=inputs=2[bot];[top][bot]vstack=inputs=2[v]",
            "-map",
            "[v]",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&input)
        .status()
        .expect("spawn ffmpeg quadrant clip");
    assert!(status.success(), "failed to build quadrant test clip");

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));

    // Sample the 4 reference quadrant colors directly from the unrotated Deg0 frame
    // so color-matrix differences (BT.601/BT.709/BT.2020) never cause false mismatches.
    let base_cfg = VideoRenderConfig {
        range: ClipRange::new(0, Some(3)),
        max_dim: None,
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        fast_decode_scale: false,
        ..VideoRenderConfig::default()
    };
    let mut sess_ref =
        PreparedVideoSession::prepare(&input, &neutral_recipe(), &base_cfg, &engine, &store)
            .expect("prepare unrotated reference session");
    let f_ref = sess_ref.render_source_frame(1, None).unwrap().unwrap().image;
    let (rw0, rh0) = (f_ref.width, f_ref.height);
    let (rx0, ry0) = (rw0 / 5, rh0 / 5);
    let ref_tl = f_ref.get(rx0, ry0);
    let ref_tr = f_ref.get(rw0 - 1 - rx0, ry0);
    let ref_bl = f_ref.get(rx0, rh0 - 1 - ry0);
    let ref_br = f_ref.get(rw0 - 1 - rx0, rh0 - 1 - ry0);
    let l2_dist = |a: [f32; 3], b: [f32; 3]| -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };
    let assert_quadrant = |px: [f32; 3], expect: [f32; 3], label: &str| {
        let d_expect = l2_dist(px, expect);
        assert!(d_expect < 0.05, "{label}: expected {expect:?}, got {px:?} (d={d_expect:.4})");
        for other in [ref_tl, ref_tr, ref_bl, ref_br] {
            if l2_dist(other, expect) > 0.1 {
                let d_other = l2_dist(px, other);
                assert!(
                    d_other > 0.3,
                    "{label}: too close to wrong quadrant {other:?} (got {px:?}, d={d_other:.4})"
                );
            }
        }
    };

    for (rot, expect_dims, expect_tl, expect_tr, expect_bl, expect_br) in [
        (Rotation90::Deg90, (100u32, 160u32), ref_bl, ref_tl, ref_br, ref_tr),
        (Rotation90::Deg180, (160u32, 100u32), ref_br, ref_bl, ref_tr, ref_tl),
        (Rotation90::Deg270, (100u32, 160u32), ref_tr, ref_br, ref_tl, ref_bl),
    ] {
        let mut recipe = neutral_recipe();
        recipe.rotation = rot;

        let cfg_fast = VideoRenderConfig {
            range: ClipRange::new(0, Some(3)),
            max_dim: None,
            backend: Some(ExportBackend::CpuF64),
            audio: AudioMode::None,
            overwrite: true,
            fast_decode_scale: true,
            ..VideoRenderConfig::default()
        };
        let cfg_rust = VideoRenderConfig {
            fast_decode_scale: false,
            ..cfg_fast.clone()
        };

        let mut sess_fast =
            PreparedVideoSession::prepare(&input, &recipe, &cfg_fast, &engine, &store)
                .expect("prepare fast rotated session");
        let mut sess_rust =
            PreparedVideoSession::prepare(&input, &recipe, &cfg_rust, &engine, &store)
                .expect("prepare rust rotated session");
        assert_eq!(sess_fast.output_dimensions(), expect_dims);
        assert_eq!(sess_rust.output_dimensions(), expect_dims);

        let f_fast = sess_fast.render_source_frame(1, None).unwrap().unwrap().image;
        let f_rust = sess_rust.render_source_frame(1, None).unwrap().unwrap().image;
        assert_eq!((f_fast.width, f_fast.height), expect_dims);
        assert_eq!((f_rust.width, f_rust.height), expect_dims);
        assert!(
            max_abs_diff(&f_fast, &f_rust) < 1e-5,
            "FFmpeg vs Rust rotation mismatch for {rot:?}: max_diff={}",
            max_abs_diff(&f_fast, &f_rust)
        );

        let (w, h) = expect_dims;
        let (mx, my) = (w / 5, h / 5);
        assert_quadrant(f_fast.get(mx, my), expect_tl, &format!("{rot:?} TL"));
        assert_quadrant(f_fast.get(w - 1 - mx, my), expect_tr, &format!("{rot:?} TR"));
        assert_quadrant(f_fast.get(mx, h - 1 - my), expect_bl, &format!("{rot:?} BL"));
        assert_quadrant(f_fast.get(w - 1 - mx, h - 1 - my), expect_br, &format!("{rot:?} BR"));
    }

    // Export Deg90 + XPan crop to yuv420p MP4
    let mut recipe = neutral_recipe();
    recipe.rotation = Rotation90::Deg90;
    recipe.crop = CropParams::centered_for_aspect(
        100,
        160,
        CropAspectPreset::XPan,
        CropOrientation::Landscape,
    );
    let export_cfg = VideoRenderConfig {
        range: ClipRange::new(0, Some(3)),
        max_dim: None,
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        fast_decode_scale: false,
        ..VideoRenderConfig::default()
    };
    let out_mp4 = dir.join("rot90_xpan.mp4");
    let summary = render_video_file(&input, &out_mp4, &recipe, &export_cfg, &engine, &store, None, |_| {})
        .expect("rot90 xpan video export");
    assert_eq!(summary.frames_rendered, 3);
    assert_eq!(summary.output_width, 100);
    assert_eq!(summary.output_height % 2, 0);
    assert_eq!(decode_all(&tools, &out_mp4).len(), 3);

    let _ = std::fs::remove_dir_all(&dir);
}
