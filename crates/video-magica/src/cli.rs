//! Command-line entry points for `VideoMagica.exe`.
//!
//! Besides opening the GUI (with an optional clip path), the executable ships
//! two headless modes that exercise the same bundled runtime:
//! * `--self-test`: generates a tiny synthetic clip with the bundled FFmpeg,
//!   renders it through the film look, temporal effects and physical VHS model
//!   and verifies the encoded output.
//! * `--export`: renders a clip headlessly (handy for smoke tests and batch
//!   automation).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use serde::Serialize;
use spektrafilm_studio::{
    ExportBackend, StudioEngine, StudioRecipe, UserStore, apply_stock_physical_defaults,
};
use spektrafilm_video::{
    AnalogVideoModel, AnalogVideoParams, AudioMode, ClipRange, EncodeConfig, FilmBreathParams,
    FilmDamageParams, FfmpegTools, GateWeaveParams, PreparedVideoSession, TemporalParams,
    TransportDefectParams, VhsPhysParams, VhsPhysPreset, VhsPhysStandard, VideoRenderConfig,
    probe_video, render_video_file,
};

use crate::payload::{APP_VERSION, Runtime};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Keep helper FFmpeg invocations (self-test clip synthesis, version probe)
/// from flashing console windows when the GUI-subsystem executable runs them.
fn hidden_command(program: &Path) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExportOptions {
    pub input: PathBuf,
    pub output: PathBuf,
    pub motion: Option<PathBuf>,
    pub recipe: Option<PathBuf>,
    pub max_dim: Option<u32>,
    pub start_frame: u64,
    pub frame_count: Option<u64>,
    pub codec: String,
    pub hardware_encode: bool,
    pub crf: u32,
    pub preset: String,
    pub no_audio: bool,
    pub sequential_encode: bool,
    pub overwrite: bool,
    pub backend: Option<String>,
    pub json: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LaunchMode {
    Gui {
        initial_file: Option<PathBuf>,
    },
    SelfTest {
        report: Option<PathBuf>,
        output: Option<PathBuf>,
    },
    Export(Box<ExportOptions>),
    Help,
    Version,
}

pub const HELP_TEXT: &str = "\
Video Magica - standalone portable video film lab (based on Laterna Magica)

USAGE:
    VideoMagica.exe [VIDEO]
    VideoMagica.exe --self-test [--report <file.json>] [--output <clip.mp4>]
    VideoMagica.exe --export <input> --output <output> [OPTIONS]
    VideoMagica.exe --help | --version

GUI:
    VideoMagica.exe                     Launch the desktop app
    VideoMagica.exe <clip>              Launch and open a clip

SELF-TEST:
    --self-test                         Verify runtime, film look, temporal effects,
                                        VHS-Phys, preview and export end-to-end
    --report <file.json>                Also write the JSON report to a file
    --output <clip.mp4>                 Keep the rendered self-test clip at this path

EXPORT OPTIONS:
    --input <clip>                      Input video clip
    --output <clip>                     Output video path
    --motion <temporal.json>            TemporalParams JSON (breath, weave, analog, ...)
    --recipe <recipe.json>              StudioRecipe JSON (film, print, grain, ...)
    --max-dim <pixels>                  Maximum output edge
    --start-frame <n>                   First source frame (default 0)
    --frame-count <n>                   Number of source frames (default: all)
    --codec <name>                      libx264 (default), libx265, prores_ks, nvenc codecs
    --hardware-encode                   Map libx264/libx265 to h264_nvenc/hevc_nvenc
    --crf <n>                           Quality CRF/CQ (default 18)
    --preset <name>                     Encoder preset (default medium)
    --no-audio                          Export without audio stream copy
    --sequential-encode                 Disable the overlapping encoder thread
    --overwrite                         Replace an existing output file
    --backend <gpu|cpu>                 Force GPU (wgpu) or CPU f64 rendering
    --json                              Print the render summary as JSON
";

/// Parse command-line arguments (without the program name).
pub fn parse_args<I>(args: I) -> Result<LaunchMode, String>
where
    I: IntoIterator<Item = OsString>,
{
    let args: Vec<OsString> = args.into_iter().collect();
    if args.is_empty() {
        return Ok(LaunchMode::Gui { initial_file: None });
    }
    let first = args[0].to_string_lossy().to_string();
    match first.as_str() {
        "-h" | "--help" => return Ok(LaunchMode::Help),
        "-V" | "--version" => return Ok(LaunchMode::Version),
        "--self-test" => {
            let mut report = None;
            let mut output = None;
            let mut iter = args[1..].iter();
            while let Some(arg) = iter.next() {
                match arg.to_string_lossy().as_ref() {
                    "--report" => {
                        report = Some(PathBuf::from(
                            next_value(&mut iter, "--report").map_err(|e| e)?,
                        ));
                    }
                    "--output" => {
                        output = Some(PathBuf::from(
                            next_value(&mut iter, "--output").map_err(|e| e)?,
                        ));
                    }
                    other => return Err(format!("unknown --self-test option '{other}'")),
                }
            }
            return Ok(LaunchMode::SelfTest { report, output });
        }
        "--export" => return parse_export(&args[1..]),
        "-" => return Err("unexpected argument '-'".to_string()),
        other if other.starts_with('-') => {
            return Err(format!(
                "unknown option '{other}' (use --help for usage)"
            ));
        }
        _ => {
            if args.len() > 1 {
                return Err("only one clip path can be passed for the GUI".to_string());
            }
            return Ok(LaunchMode::Gui {
                initial_file: Some(PathBuf::from(&args[0])),
            });
        }
    }
}

fn next_value(iter: &mut std::slice::Iter<'_, OsString>, flag: &str) -> Result<OsString, String> {
    iter.next()
        .cloned()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn parse_u32(value: &str, flag: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .map_err(|_| format!("invalid integer '{value}' for {flag}"))
}

fn parse_u64(value: &str, flag: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("invalid integer '{value}' for {flag}"))
}

fn parse_export(args: &[OsString]) -> Result<LaunchMode, String> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut motion = None;
    let mut recipe = None;
    let mut max_dim = None;
    let mut start_frame = 0u64;
    let mut frame_count = None;
    let mut codec = "libx264".to_string();
    let mut hardware_encode = false;
    let mut crf = 18u32;
    let mut preset = "medium".to_string();
    let mut no_audio = false;
    let mut sequential_encode = false;
    let mut overwrite = false;
    let mut backend = None;
    let mut json = false;

    let mut i = 0usize;
    while i < args.len() {
        let flag = args[i].to_string_lossy().to_string();
        let take_value = |i: &mut usize| -> Result<String, String> {
            *i += 1;
            args.get(*i)
                .map(|v| v.to_string_lossy().to_string())
                .ok_or_else(|| format!("missing value for {flag}"))
        };
        match flag.as_str() {
            "--input" | "-i" => input = Some(PathBuf::from(take_value(&mut i)?)),
            "--output" | "-o" => output = Some(PathBuf::from(take_value(&mut i)?)),
            "--motion" => motion = Some(PathBuf::from(take_value(&mut i)?)),
            "--recipe" => recipe = Some(PathBuf::from(take_value(&mut i)?)),
            "--max-dim" => max_dim = Some(parse_u32(&take_value(&mut i)?, "--max-dim")?),
            "--start-frame" => start_frame = parse_u64(&take_value(&mut i)?, "--start-frame")?,
            "--frame-count" => {
                frame_count = Some(parse_u64(&take_value(&mut i)?, "--frame-count")?)
            }
            "--codec" => codec = take_value(&mut i)?,
            "--crf" => crf = parse_u32(&take_value(&mut i)?, "--crf")?,
            "--preset" => preset = take_value(&mut i)?,
            "--backend" => {
                let value = take_value(&mut i)?;
                match value.as_str() {
                    "gpu" | "gpu_f32" => backend = Some("gpu".to_string()),
                    "cpu" | "cpu-f64" | "cpu_f64" => backend = Some("cpu".to_string()),
                    other => return Err(format!("unknown backend '{other}' (expected gpu or cpu)")),
                }
            }
            "--hardware-encode" => hardware_encode = true,
            "--no-audio" => no_audio = true,
            "--sequential-encode" => sequential_encode = true,
            "--overwrite" => overwrite = true,
            "--json" => json = true,
            other => return Err(format!("unknown --export option '{other}'")),
        }
        i += 1;
    }
    let input = input.ok_or_else(|| "--export requires --input <clip>".to_string())?;
    let output = output.ok_or_else(|| "--export requires --output <clip>".to_string())?;
    Ok(LaunchMode::Export(Box::new(ExportOptions {
        input,
        output,
        motion,
        recipe,
        max_dim,
        start_frame,
        frame_count,
        codec,
        hardware_encode,
        crf,
        preset,
        no_audio,
        sequential_encode,
        overwrite,
        backend,
        json,
    })))
}

#[derive(Debug, Serialize)]
pub struct SelfTestReport {
    pub ok: bool,
    pub app_version: String,
    pub platform: String,
    pub bundled: bool,
    pub payload_id: String,
    pub runtime_dir: Option<String>,
    pub data_dir: String,
    pub ffmpeg_dir: Option<String>,
    pub ffmpeg_version: String,
    pub film_profile: String,
    pub source_frames: u64,
    pub frames_rendered: u64,
    pub output_width: u32,
    pub output_height: u32,
    pub output_codec: String,
    pub output_audio: bool,
    pub output_bytes: u64,
    pub output_path: Option<String>,
    pub export_elapsed_ms: u64,
    pub preview_elapsed_ms: u64,
    pub backend_used: String,
    pub errors: Vec<String>,
}

impl SelfTestReport {
    fn empty(runtime: &Runtime) -> Self {
        Self {
            ok: false,
            app_version: APP_VERSION.to_string(),
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            bundled: runtime.bundled,
            payload_id: runtime.payload_id.clone(),
            runtime_dir: runtime
                .runtime_dir
                .as_ref()
                .map(|p| p.display().to_string()),
            data_dir: runtime.data_dir.display().to_string(),
            ffmpeg_dir: runtime.ffmpeg_dir().map(|p| p.display().to_string()),
            ffmpeg_version: String::new(),
            film_profile: String::new(),
            source_frames: 0,
            frames_rendered: 0,
            output_width: 0,
            output_height: 0,
            output_codec: String::new(),
            output_audio: false,
            output_bytes: 0,
            output_path: None,
            export_elapsed_ms: 0,
            preview_elapsed_ms: 0,
            backend_used: String::new(),
            errors: Vec::new(),
        }
    }
}

/// End-to-end portable runtime verification. Never panics on rendering errors;
/// failures are recorded in `report.errors` and `ok` stays `false`.
pub fn run_self_test(
    runtime: &Runtime,
    keep_output: Option<&Path>,
) -> Result<SelfTestReport, String> {
    let mut report = SelfTestReport::empty(runtime);

    let work = std::env::temp_dir().join(format!(
        "video-magica-selftest-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let result = run_self_test_inner(runtime, &work, keep_output, &mut report);
    if let Err(err) = result {
        report.errors.push(format!("{err:#}"));
        report.ok = false;
    } else {
        report.ok = report.errors.is_empty();
    }
    let _ = std::fs::remove_dir_all(&work);
    Ok(report)
}

fn run_self_test_inner(
    runtime: &Runtime,
    work: &Path,
    keep_output: Option<&Path>,
    report: &mut SelfTestReport,
) -> Result<()> {
    std::fs::create_dir_all(work)
        .with_context(|| format!("failed to create self-test workdir {}", work.display()))?;
    let ffmpeg_dir = runtime
        .ffmpeg_dir()
        .ok_or_else(|| anyhow::anyhow!("FFmpeg tools not found for this runtime"))?;
    let tools = FfmpegTools::from_dir(ffmpeg_dir)?;

    // 1. Bundled FFmpeg version.
    let version = hidden_command(&tools.ffmpeg)
        .arg("-version")
        .output()
        .with_context(|| format!("failed to run {}", tools.ffmpeg.display()))?;
    if !version.status.success() {
        bail!("ffmpeg -version failed: {}", version.status);
    }
    report.ffmpeg_version = String::from_utf8_lossy(&version.stdout)
        .lines()
        .next()
        .unwrap_or("unknown")
        .to_string();

    // 2. Synthesize a small 6-frame clip with audio using the bundled FFmpeg.
    let input = work.join("selftest-input.mp4");
    let generated = hidden_command(&tools.ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x180:rate=24",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000",
            "-t",
            "0.25",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "26",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "64k",
            "-shortest",
        ])
        .arg(&input)
        .output()
        .context("failed to run ffmpeg to synthesize the self-test clip")?;
    if !generated.status.success() {
        bail!(
            "failed to synthesize self-test clip: {}",
            String::from_utf8_lossy(&generated.stderr).trim()
        );
    }
    let info = probe_video(&input, &tools)?;
    report.source_frames = info.frame_count.unwrap_or(0);
    if report.source_frames == 0 {
        bail!("self-test clip has no frame count metadata");
    }
    if !info.has_audio {
        bail!("self-test clip was generated without an audio stream");
    }

    // 3. Engine + a real film stock from the bundled data tree.
    let engine = StudioEngine::new(&runtime.data_dir)
        .with_context(|| format!("failed to initialize StudioEngine ({})", runtime.data_dir.display()))?;
    let summaries = engine.list_film_profile_summaries(None)?;
    let summary = summaries
        .iter()
        .find(|s| s.id == "kodak_portra_400")
        .or_else(|| summaries.iter().find(|s| !s.is_positive && !s.is_bw))
        .or_else(|| summaries.first())
        .ok_or_else(|| anyhow::anyhow!("no film profiles found in data directory"))?;
    report.film_profile = summary.id.clone();
    let mut recipe = StudioRecipe::neutral_original();
    apply_stock_physical_defaults(&mut recipe, summary);

    // 4. Exercise every temporal layer + the physical VHS model.
    let temporal = TemporalParams {
        film_breath: FilmBreathParams {
            enabled: true,
            exposure: 40.0,
            contrast: 40.0,
            color: 40.0,
            ..FilmBreathParams::default()
        },
        gate_weave: GateWeaveParams {
            enabled: true,
            translate_curve_x: 20.0,
            translate_curve_y: 20.0,
            rotate_curve: 10.0,
            ..GateWeaveParams::default()
        },
        film_damage: FilmDamageParams {
            enabled: true,
            transport: TransportDefectParams {
                enabled: true,
                ..TransportDefectParams::default()
            },
            ..FilmDamageParams::default()
        },
        analog_video: AnalogVideoParams {
            enabled: true,
            model: AnalogVideoModel::VhsPhys,
            vhs_phys: VhsPhysParams {
                preset: VhsPhysPreset::Worn,
                standard: VhsPhysStandard::Ntsc,
                seed: 7,
                ..VhsPhysParams::default()
            },
            ..AnalogVideoParams::default()
        },
        ..TemporalParams::default()
    };

    let input_frames = report.source_frames;
    let config = VideoRenderConfig {
        temporal,
        range: ClipRange::new(0, Some(input_frames)),
        max_dim: Some(320),
        backend: None,
        encode: EncodeConfig {
            video_codec: "libx264".to_string(),
            crf: Some(22),
            preset: Some("veryfast".to_string()),
            pixel_format: "yuv420p".to_string(),
            extra_args: Vec::new(),
        },
        audio: AudioMode::Copy,
        overwrite: true,
        stabilize_auto_exposure: true,
        parallel_encode: true,
        ffmpeg_dir: Some(ffmpeg_dir.to_path_buf()),
    };

    let output = match keep_output {
        Some(path) => {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).ok();
                }
            }
            path.to_path_buf()
        }
        None => work.join("selftest-output.mp4"),
    };

    let store = UserStore::new(work.join("user"));
    let mut session = PreparedVideoSession::prepare(&input, &recipe, &config, &engine, &store)?;
    let summary_out = session.render_to_file(&output, None, |_| {})?;
    report.frames_rendered = summary_out.frames_rendered;
    report.output_width = summary_out.output_width;
    report.output_height = summary_out.output_height;
    report.output_codec = summary_out.video_codec.clone();
    report.export_elapsed_ms = summary_out.elapsed_ms;
    report.backend_used = summary_out.backend_used.clone().unwrap_or_default();

    // 5. Preview path (single frame render through the prepared session).
    let preview_started = Instant::now();
    let preview = session
        .render_source_frame(report.source_frames / 2, None)?
        .ok_or_else(|| anyhow::anyhow!("preview was cancelled unexpectedly"))?;
    report.preview_elapsed_ms = preview_started.elapsed().as_millis() as u64;
    if preview.image.width != 320 || preview.image.height != 180 {
        bail!(
            "preview dimensions {}x{}, expected 320x180",
            preview.image.width,
            preview.image.height
        );
    }

    // 6. Probe and validate the encoded output.
    let out_info = probe_video(&output, &tools)?;
    if out_info.frame_count != Some(report.frames_rendered) {
        bail!(
            "encoded output has {:?} frames, expected {}",
            out_info.frame_count,
            report.frames_rendered
        );
    }
    if out_info.width != report.output_width || out_info.height != report.output_height {
        bail!(
            "encoded output dimensions {}x{} do not match {}x{}",
            out_info.width,
            out_info.height,
            report.output_width,
            report.output_height
        );
    }
    // Probe the audio track independently: `has_audio` confirms the copy path.
    report.output_audio = out_info.has_audio;
    if !report.output_audio {
        bail!("audio stream copy failed: output clip has no audio stream");
    }
    if let Some(codec) = &out_info.video_codec {
        report.output_codec = codec.clone();
    }
    report.output_bytes = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
    if let Some(path) = keep_output {
        report.output_path = Some(path.display().to_string());
    }
    Ok(())
}

/// Headless export using the bundled runtime.
pub fn run_export(runtime: &Runtime, opts: &ExportOptions) -> Result<()> {
    let engine = if opts.backend.as_deref() == Some("cpu") {
        StudioEngine::new_cpu_only(&runtime.data_dir)?
    } else {
        StudioEngine::new(&runtime.data_dir)?
    };
    let store = UserStore::new(&runtime.user_dir);

    let recipe = match &opts.recipe {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("failed to read recipe '{}'", path.display()))?;
            StudioRecipe::from_json_str(&text)
                .with_context(|| format!("failed to parse recipe '{}'", path.display()))?
        }
        None => StudioRecipe::neutral_original(),
    };
    let temporal: TemporalParams = match &opts.motion {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("failed to read motion file '{}'", path.display()))?;
            serde_json::from_str(&text)
                .with_context(|| format!("failed to parse motion file '{}'", path.display()))?
        }
        None => TemporalParams::default(),
    };
    let codec = if opts.hardware_encode {
        match opts.codec.as_str() {
            "libx264" => "h264_nvenc".to_string(),
            "libx265" => "hevc_nvenc".to_string(),
            other => other.to_string(),
        }
    } else {
        opts.codec.clone()
    };
    let config = VideoRenderConfig {
        temporal,
        range: ClipRange::new(opts.start_frame, opts.frame_count),
        max_dim: opts.max_dim,
        backend: match opts.backend.as_deref() {
            Some("cpu") => Some(ExportBackend::CpuF64),
            Some("gpu") => Some(ExportBackend::GpuF32),
            _ => None,
        },
        encode: EncodeConfig {
            video_codec: codec,
            crf: Some(opts.crf),
            preset: Some(opts.preset.clone()),
            pixel_format: "yuv420p".to_string(),
            extra_args: Vec::new(),
        },
        audio: if opts.no_audio {
            AudioMode::None
        } else {
            AudioMode::Copy
        },
        overwrite: opts.overwrite,
        stabilize_auto_exposure: true,
        parallel_encode: !opts.sequential_encode,
        ffmpeg_dir: runtime.ffmpeg_dir().map(Path::to_path_buf),
    };
    let summary = render_video_file(
        &opts.input,
        &opts.output,
        &recipe,
        &config,
        &engine,
        &store,
        None,
        |progress| {
            if opts.json {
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
    if opts.json {
        println!("{}", serde_json::to_string_pretty(&summary)?);
    } else {
        println!(
            "Rendered {} frames ({}x{}) to {} in {} ms",
            summary.frames_rendered,
            summary.output_width,
            summary.output_height,
            summary.output,
            summary.elapsed_ms
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_gui_launch_modes() {
        assert_eq!(
            parse_args(args(&[])).unwrap(),
            LaunchMode::Gui { initial_file: None }
        );
        assert_eq!(
            parse_args(args(&["clip.mp4"])).unwrap(),
            LaunchMode::Gui {
                initial_file: Some(PathBuf::from("clip.mp4"))
            }
        );
        assert_eq!(parse_args(args(&["--help"])).unwrap(), LaunchMode::Help);
        assert_eq!(parse_args(args(&["--version"])).unwrap(), LaunchMode::Version);
        assert!(parse_args(args(&["--bogus"])).is_err());
        assert!(parse_args(args(&["a.mp4", "b.mp4"])).is_err());
    }

    #[test]
    fn parses_selftest_options() {
        let parsed = parse_args(args(&[
            "--self-test",
            "--report",
            "out.json",
            "--output",
            "clip.mp4",
        ]))
        .unwrap();
        assert_eq!(
            parsed,
            LaunchMode::SelfTest {
                report: Some(PathBuf::from("out.json")),
                output: Some(PathBuf::from("clip.mp4"))
            }
        );
        assert!(parse_args(args(&["--self-test", "--report"])).is_err());
    }

    #[test]
    fn parses_export_options() {
        let parsed = parse_args(args(&[
            "--export",
            "--input",
            "in.mp4",
            "--output",
            "out.mp4",
            "--motion",
            "m.json",
            "--recipe",
            "r.json",
            "--max-dim",
            "640",
            "--start-frame",
            "2",
            "--frame-count",
            "10",
            "--codec",
            "libx265",
            "--hardware-encode",
            "--crf",
            "20",
            "--preset",
            "fast",
            "--no-audio",
            "--sequential-encode",
            "--overwrite",
            "--backend",
            "cpu",
            "--json",
        ]))
        .unwrap();
        let LaunchMode::Export(opts) = parsed else {
            panic!("expected export mode");
        };
        assert_eq!(opts.input, PathBuf::from("in.mp4"));
        assert_eq!(opts.output, PathBuf::from("out.mp4"));
        assert_eq!(opts.motion, Some(PathBuf::from("m.json")));
        assert_eq!(opts.recipe, Some(PathBuf::from("r.json")));
        assert_eq!(opts.max_dim, Some(640));
        assert_eq!(opts.start_frame, 2);
        assert_eq!(opts.frame_count, Some(10));
        assert_eq!(opts.codec, "libx265");
        assert!(opts.hardware_encode);
        assert_eq!(opts.crf, 20);
        assert_eq!(opts.preset, "fast");
        assert!(opts.no_audio);
        assert!(opts.sequential_encode);
        assert!(opts.overwrite);
        assert_eq!(opts.backend.as_deref(), Some("cpu"));
        assert!(opts.json);
        assert!(parse_args(args(&["--export", "--input", "in.mp4"])).is_err());
        assert!(parse_args(args(&["--export", "--input", "in.mp4", "--output", "o.mp4", "--crf", "x"])).is_err());
    }
}
