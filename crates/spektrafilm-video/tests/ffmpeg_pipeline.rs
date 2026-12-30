//! End-to-end FFmpeg integration tests. They auto-skip when ffmpeg/ffprobe are
//! not installed or not on PATH; set `SPEKTRAFILM_FFMPEG_DIR` (or put FFmpeg on
//! PATH) to exercise them.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use spektrafilm_math::image::ImageBuf;
use spektrafilm_studio::{ExportBackend, StudioEngine, StudioRecipe, UserStore, WorkingColorSpace};
use spektrafilm_video::{
    AudioMode, ClipRange, DamageLayerParams, FfmpegFrameSource, FfmpegTools, FilmBreathParams,
    FilmDamageParams, GateWeaveParams, ShutterParams, TemporalParams, TransportDefectParams,
    VideoRenderConfig, probe_video, render_video_file,
};

fn tools_or_skip() -> Option<FfmpegTools> {
    match FfmpegTools::discover(None) {
        Ok(tools) => Some(tools),
        Err(e) => {
            eprintln!("skipping FFmpeg integration test: {e}");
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
        "spektrafilm-video-test-{tag}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run_ffmpeg(tools: &FfmpegTools, args: &[&str]) {
    let output = Command::new(&tools.ffmpeg)
        .args(args)
        .output()
        .expect("spawn ffmpeg");
    assert!(
        output.status.success(),
        "ffmpeg failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn make_test_clip(tools: &FfmpegTools, path: &Path, seconds: f64, with_audio: bool) {
    let path_s = path.to_string_lossy().into_owned();
    let src = format!("testsrc2=size=320x240:rate=24:duration={seconds}");
    let audio = format!("sine=frequency=440:sample_rate=48000:duration={seconds}");
    let mut args = vec![
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
        &src,
    ];
    if with_audio {
        args.extend(["-f", "lavfi", "-i", &audio]);
    }
    args.extend([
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
    ]);
    if with_audio {
        args.extend(["-c:a", "aac", "-shortest"]);
    }
    args.push(&path_s);
    run_ffmpeg(tools, &args);
}

fn make_gray_clip(tools: &FfmpegTools, path: &Path) {
    let path_s = path.to_string_lossy().into_owned();
    let args = [
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "lavfi",
        "-i",
        "color=c=0x808080:s=160x120:r=24:d=0.5",
        "-vf",
        "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv",
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-crf",
        "12",
        "-pix_fmt",
        "yuv420p",
        &path_s,
    ];
    run_ffmpeg(tools, &args);
}

fn neutral_recipe() -> StudioRecipe {
    let mut recipe = StudioRecipe::neutral_original();
    recipe.export.backend = ExportBackend::CpuF64;
    recipe.export.output_color_space = WorkingColorSpace::Srgb;
    recipe
}

fn active_motion() -> TemporalParams {
    TemporalParams {
        seed: 20261229,
        animate_grain: true,
        grain_hold_frames: 1,
        film_shutter: Default::default(),
        analog_video: Default::default(),
        film_breath: FilmBreathParams {
            enabled: true,
            period: 2,
            length: 24,
            exposure: 60.0,
            contrast: 30.0,
            color: 50.0,
            impact: 100.0,
        },
        gate_weave: GateWeaveParams {
            enabled: true,
            auto_zoom: true,
            period: 3,
            length: 24,
            scale: 1.0,
            translate_x: 0.0,
            translate_y: 0.0,
            rotate_deg: 0.0,
            translate_curve_x: 60.0,
            translate_curve_y: 60.0,
            rotate_curve: 50.0,
            impact: 100.0,
        },
        film_damage: FilmDamageParams {
            enabled: true,
            opacity: 100.0,
            chromaticity: 100.0,
            total_amount: 0.0,
            period: 1,
            length: 24,
            period_jitter: true,
            amount_jitter: true,
            freeze: false,
            polarity: Default::default(),
            transport: Default::default(),
            dust: DamageLayerParams {
                enabled: true,
                amount: 24.0,
                opacity: 100.0,
                ..DamageLayerParams::default()
            },
            hairs: DamageLayerParams {
                enabled: true,
                amount: 24.0,
                opacity: 100.0,
                ..DamageLayerParams::default()
            },
            scratches: DamageLayerParams {
                enabled: true,
                amount: 24.0,
                opacity: 100.0,
                scale: 40.0,
                ..DamageLayerParams::default()
            },
        },
    }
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
fn render_trim_motion_audio_and_determinism() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("pipeline");
    let input = dir.join("input.mp4");
    make_test_clip(&tools, &input, 1.0, true);

    let info = probe_video(&input, &tools).unwrap();
    assert_eq!((info.width, info.height), (320, 240));
    assert_eq!(info.fps.num, 24);
    assert_eq!(info.fps.den, 1);
    assert_eq!(info.frame_count, Some(24));
    assert!(info.has_audio);

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let recipe = neutral_recipe();
    let out1 = dir.join("out1.mp4");
    let out2 = dir.join("out2.mp4");
    let mut base_config = VideoRenderConfig {
        temporal: active_motion(),
        range: ClipRange::new(5, Some(12)),
        max_dim: Some(160),
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::Copy,
        overwrite: true,
        stabilize_auto_exposure: true,
        ..VideoRenderConfig::default()
    };
    base_config.encode.preset = Some("veryfast".into());

    let mut seen_progress = Vec::new();
    let summary = render_video_file(
        &input,
        &out1,
        &recipe,
        &base_config,
        &engine,
        &store,
        None,
        |p| seen_progress.push(p),
    )
    .expect("render out1");
    assert_eq!(summary.output_width, 160);
    assert_eq!(summary.output_height, 120);
    assert_eq!(summary.start_frame, 5);
    assert_eq!(summary.frames_rendered, 12);
    assert!(summary.audio_copied);
    assert!((summary.duration_secs - 0.5).abs() < 1e-9);
    assert_eq!(seen_progress.len(), 12);
    assert_eq!(seen_progress[0].source_frame, 5);
    assert_eq!(seen_progress[11].source_frame, 16);
    assert_eq!(seen_progress[11].total_frames, Some(12));

    let out_info = probe_video(&out1, &tools).unwrap();
    assert_eq!((out_info.width, out_info.height), (160, 120));
    assert_eq!(out_info.frame_count, Some(12));
    assert!(out_info.has_audio);
    assert_eq!(out_info.color_space.as_deref(), Some("bt709"));
    assert_eq!(out_info.color_primaries.as_deref(), Some("bt709"));
    assert_eq!(out_info.color_transfer.as_deref(), Some("bt709"));
    assert_eq!(out_info.color_range.as_deref(), Some("tv"));

    // Identical inputs/options must produce visually identical frames.
    render_video_file(
        &input,
        &out2,
        &recipe,
        &base_config,
        &engine,
        &store,
        None,
        |_| {},
    )
    .expect("render out2");
    let frames1 = decode_all(&tools, &out1);
    let frames2 = decode_all(&tools, &out2);
    assert_eq!(frames1.len(), 12);
    assert_eq!(frames2.len(), 12);
    for (i, (a, b)) in frames1.iter().zip(frames2.iter()).enumerate() {
        let diff = max_abs_diff(a, b);
        assert!(
            diff < 1e-4,
            "render is not deterministic at frame {i}: {diff}"
        );
    }
    // Motion effects must actually vary between consecutive frames.
    let motion_diff = max_abs_diff(&frames1[0], &frames1[1]);
    assert!(
        motion_diff > 1e-3,
        "motion effects produced no frame-to-frame change (max diff {motion_diff})"
    );

    // Cancellation must not create an output file.
    let cancelled_out = dir.join("cancelled.mp4");
    let cancel = AtomicBool::new(true);
    let err = render_video_file(
        &input,
        &cancelled_out,
        &recipe,
        &base_config,
        &engine,
        &store,
        Some(&cancel),
        |_| {},
    )
    .expect_err("cancelled render must fail");
    assert!(
        err.to_string().contains("cancelled"),
        "unexpected error: {err}"
    );
    assert!(!cancelled_out.exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn neutral_gray_survives_color_roundtrip() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("gray");
    let input = dir.join("gray.mp4");
    make_gray_clip(&tools, &input);
    let info = probe_video(&input, &tools).unwrap();
    let mut src =
        FfmpegFrameSource::open(&input, &tools, &info, 0, Some(1)).expect("open gray clip");
    let frame_in = src.next_frame().unwrap().unwrap();
    let _ = src.finish();

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let out = dir.join("gray-out.mp4");
    let config = VideoRenderConfig {
        temporal: TemporalParams::default(),
        range: ClipRange::new(0, Some(1)),
        max_dim: None,
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        ..VideoRenderConfig::default()
    };
    let summary = render_video_file(
        &input,
        &out,
        &neutral_recipe(),
        &config,
        &engine,
        &store,
        None,
        |_| {},
    )
    .expect("render gray frame");
    assert_eq!((summary.output_width, summary.output_height), (160, 120));

    let frames = decode_all(&tools, &out);
    assert_eq!(frames.len(), 1);
    let frame_out = &frames[0];
    let cx = 80u32;
    let cy = 60u32;
    let pin = frame_in.get(cx, cy);
    let pout = frame_out.get(cx, cy);
    for c in 0..3 {
        let a = spektrafilm_math::precision::to_f64(pin[c]);
        let b = spektrafilm_math::precision::to_f64(pout[c]);
        assert!(
            (a - b).abs() < 0.025,
            "neutral gray drifted on channel {c}: in={a} out={b}"
        );
    }
    let g = spektrafilm_math::precision::to_f64(pout[1]);
    assert!(g > 0.15 && g < 0.30, "unexpected mid-gray linear value {g}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn full_spectral_clip_uses_locked_auto_exposure_and_grain_seed() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("film");
    let input = dir.join("input.mp4");
    make_test_clip(&tools, &input, 0.5, false);

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let mut recipe = StudioRecipe::default();
    recipe.export.backend = ExportBackend::CpuF64;
    recipe.export.output_color_space = WorkingColorSpace::Srgb;
    recipe.runtime.film_render.grain.active = true;
    assert!(recipe.runtime.camera.auto_exposure);

    let config = VideoRenderConfig {
        temporal: TemporalParams {
            seed: 77,
            animate_grain: true,
            grain_hold_frames: 1,
            film_shutter: Default::default(),
            ..TemporalParams::default()
        },
        range: ClipRange::new(0, Some(2)),
        max_dim: Some(64),
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        stabilize_auto_exposure: true,
        ..VideoRenderConfig::default()
    };
    let out = dir.join("film.mp4");
    let summary = render_video_file(
        &input,
        &out,
        &recipe,
        &config,
        &engine,
        &store,
        None,
        |_| {},
    )
    .expect("render film clip");
    assert_eq!(summary.frames_rendered, 2);
    assert_eq!((summary.output_width, summary.output_height), (64, 48));
    assert!(summary.locked_auto_exposure_ev.is_some());
    let ev = summary.locked_auto_exposure_ev.unwrap();
    assert!(ev.is_finite());
    assert!(out.is_file());
    let out_info = probe_video(&out, &tools).unwrap();
    assert_eq!(out_info.frame_count, Some(2));

    // Locked AE must match normal per-frame auto exposure exactly on frame 0
    // in raw linear space (same EV, no print-compensation side effects).
    let info2 = probe_video(&input, &tools).unwrap();
    let mut src2 = FfmpegFrameSource::open(&input, &tools, &info2, 0, Some(1)).unwrap();
    let native = src2.next_frame().unwrap().unwrap();
    let _ = src2.finish();
    let ft = spektrafilm_video::FrameTime {
        output_index: 0,
        source_index: 0,
        fps: 24.0,
    };
    let fr = config.temporal.prepare_recipe(&recipe, ft);
    let normal = engine
        .render_image_cancellable(
            &native,
            &fr,
            &store,
            Some(64),
            Some(ExportBackend::CpuF64),
            None,
            None,
            None,
        )
        .unwrap()
        .unwrap()
        .linear_rec2020;
    let resized = spektrafilm_studio::engine::resize_max_dim(&native, 64);
    let cond = spektrafilm_studio::engine::apply_preconditioning(&resized, &recipe.preconditioning);
    let rgb_to_xyz = spektrafilm_core::stages::filming::input_colorspace_to_xyz("ITU-R BT.2020");
    let raw_ev = spektrafilm_core::stages::filming::measure_autoexposure_ev(
        &cond,
        &rgb_to_xyz,
        &recipe.runtime.camera.auto_exposure_method,
    );
    let locked = engine
        .render_image_with_locked_ae(
            &native,
            &fr,
            &store,
            Some(64),
            Some(ExportBackend::CpuF64),
            raw_ev,
            None,
        )
        .unwrap()
        .unwrap()
        .linear_rec2020;
    let raw_diff = max_abs_diff(&normal, &locked);
    assert!(
        raw_diff < 1e-4,
        "locked AE must match auto exposure on frame 0 in raw pixels (max diff {raw_diff})"
    );

    // Per-frame AE mode still renders the clip and reports no locked EV.
    let mut unlocked_config = config.clone();
    unlocked_config.stabilize_auto_exposure = false;
    let out_unlocked = dir.join("film-unlocked.mp4");
    let summary_unlocked = render_video_file(
        &input,
        &out_unlocked,
        &recipe,
        &unlocked_config,
        &engine,
        &store,
        None,
        |_| {},
    )
    .expect("render film clip with per-frame AE");
    assert!(summary_unlocked.locked_auto_exposure_ev.is_none());
    assert_eq!(decode_all(&tools, &out_unlocked).len(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn phase_b_clip_renders_with_shutter_direct_scan_and_transport_damage() {
    let Some(tools) = tools_or_skip() else {
        return;
    };
    let dir = temp_dir("phaseb");
    let input = dir.join("input.mp4");
    make_test_clip(&tools, &input, 0.5, false);

    let engine = StudioEngine::new_cpu_only(data_dir()).unwrap();
    let store = UserStore::new(dir.join("user"));
    let mut recipe = StudioRecipe::default();
    recipe.film_profile = "kodak_vision3_250d".to_string();
    recipe.direct_negative_scan = true;
    recipe.export.backend = ExportBackend::CpuF64;
    recipe.export.output_color_space = WorkingColorSpace::Srgb;
    recipe.runtime.film_render.grain.active = true;

    let temporal = TemporalParams {
        seed: 20261230,
        animate_grain: true,
        grain_hold_frames: 1,
        film_shutter: ShutterParams {
            enabled: true,
            angle_deg: 180.0,
        },
        analog_video: Default::default(),
        film_breath: FilmBreathParams::default(),
        gate_weave: GateWeaveParams::default(),
        film_damage: FilmDamageParams {
            enabled: true,
            opacity: 100.0,
            chromaticity: 100.0,
            total_amount: 0.0,
            period: 1,
            length: 24,
            period_jitter: true,
            amount_jitter: true,
            freeze: false,
            polarity: Default::default(),
            transport: TransportDefectParams {
                enabled: true,
                scratch_lifetime_frames: 4,
                dust_lifetime_frames: 1,
            },
            dust: DamageLayerParams {
                enabled: true,
                amount: 24.0,
                opacity: 100.0,
                ..DamageLayerParams::default()
            },
            hairs: DamageLayerParams {
                enabled: true,
                amount: 24.0,
                opacity: 100.0,
                ..DamageLayerParams::default()
            },
            scratches: DamageLayerParams {
                enabled: true,
                amount: 24.0,
                opacity: 100.0,
                scale: 40.0,
                ..DamageLayerParams::default()
            },
        },
    };
    let config = VideoRenderConfig {
        temporal,
        range: ClipRange::new(0, Some(4)),
        max_dim: Some(160),
        backend: Some(ExportBackend::CpuF64),
        audio: AudioMode::None,
        overwrite: true,
        stabilize_auto_exposure: true,
        ..VideoRenderConfig::default()
    };
    let out = dir.join("phaseb.mp4");
    let summary = render_video_file(
        &input,
        &out,
        &recipe,
        &config,
        &engine,
        &store,
        None,
        |_| {},
    )
    .expect("phase B clip render");
    assert_eq!(summary.frames_rendered, 4);
    assert!(summary.locked_auto_exposure_ev.is_some());
    let frames = decode_all(&tools, &out);
    assert_eq!(frames.len(), 4);
    assert!(
        max_abs_diff(&frames[0], &frames[1]) > 1e-3,
        "shutter/damage/grain must vary between frames"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
