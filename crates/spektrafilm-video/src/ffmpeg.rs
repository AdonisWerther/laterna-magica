//! FFmpeg-CLI backed video probing, raw-frame decoding and encoding.
//!
//! Using the external `ffmpeg`/`ffprobe` binaries keeps the crate free of
//! native FFmpeg build dependencies, works on Windows/Linux/macOS and can be
//! bundled with the portable Laterna Magica release. Later a MediaCodec/JNI
//! backend can implement the same pipeline on Android without changing the
//! motion or studio crates.

use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::thread::JoinHandle;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use spektrafilm_math::image::ImageBuf;

use crate::color::{linear_rec2020_to_rgb48le, rgb48le_frame_len, rgb48le_to_linear_rec2020};

/// Windows: prevent console tools (`ffmpeg.exe` / `ffprobe.exe`) from opening
/// visible console windows when spawned by a GUI-subsystem application such as
/// the Laterna Magica desktop GUI or Video Magica.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Build a command for an external console tool without a visible console
/// window (Windows `CREATE_NO_WINDOW`). On other platforms this is a normal
/// `Command::new`.
fn hidden_command(program: &Path) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Exact rational frame rate (for example `30000/1001`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rational {
    pub num: u32,
    pub den: u32,
}

impl Rational {
    pub fn new(num: u32, den: u32) -> Self {
        let den = den.max(1);
        let g = gcd(num.max(1), den);
        Self {
            num: (num.max(1) / g).max(1),
            den: den / g,
        }
    }

    pub fn as_f64(self) -> f64 {
        self.num as f64 / self.den.max(1) as f64
    }

    pub fn ffmpeg_str(self) -> String {
        format!("{}/{}", self.num.max(1), self.den.max(1))
    }

    pub fn parse(text: &str) -> Option<Self> {
        let (num, den) = text.split_once('/')?;
        let num: u32 = num.trim().parse().ok()?;
        let den: u32 = den.trim().parse().ok()?;
        if num == 0 || den == 0 {
            return None;
        }
        Some(Self::new(num, den))
    }
}

impl Default for Rational {
    fn default() -> Self {
        Self { num: 24, den: 1 }
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a.max(1)
}

/// Resolved location of the external FFmpeg command-line tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegTools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

fn binary_names() -> (&'static str, &'static str) {
    if cfg!(windows) {
        ("ffmpeg.exe", "ffprobe.exe")
    } else {
        ("ffmpeg", "ffprobe")
    }
}

impl FfmpegTools {
    /// Resolve FFmpeg and FFprobe.
    ///
    /// Lookup order:
    /// 1. `explicit_dir`
    /// 2. `SPEKTRAFILM_FFMPEG_DIR`
    /// 3. `SPEKTRAFILM_FFMPEG` / `SPEKTRAFILM_FFPROBE` (both or sibling FFprobe)
    /// 4. next to the running executable (and its `ffmpeg/` / `ffmpeg/bin/` folders)
    /// 5. `PATH`
    pub fn discover(explicit_dir: Option<&Path>) -> Result<Self> {
        let (ffmpeg_name, ffprobe_name) = binary_names();

        if let Some(dir) = explicit_dir {
            return Self::from_dir(dir);
        }
        if let Some(dir) = std::env::var_os("SPEKTRAFILM_FFMPEG_DIR") {
            if !dir.is_empty() {
                return Self::from_dir(Path::new(&dir));
            }
        }
        let ffmpeg_env = std::env::var_os("SPEKTRAFILM_FFMPEG");
        let ffprobe_env = std::env::var_os("SPEKTRAFILM_FFPROBE");
        if ffmpeg_env.is_some() || ffprobe_env.is_some() {
            let ffmpeg = ffmpeg_env
                .map(PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
                .context("SPEKTRAFILM_FFMPEG is set but empty")?;
            let ffprobe = match ffprobe_env
                .map(PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
            {
                Some(p) => p,
                None => ffmpeg.parent().map(|dir| dir.join(ffprobe_name)).context(
                    "SPEKTRAFILM_FFMPEG has no parent directory; set SPEKTRAFILM_FFPROBE too",
                )?,
            };
            if !ffmpeg.is_file() {
                bail!("FFmpeg binary not found: {}", ffmpeg.display());
            }
            if !ffprobe.is_file() {
                bail!("FFprobe binary not found: {}", ffprobe.display());
            }
            return Ok(Self { ffmpeg, ffprobe });
        }

        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for candidate in [
                    dir.to_path_buf(),
                    dir.join("ffmpeg"),
                    dir.join("ffmpeg").join("bin"),
                    dir.join("..").join("Resources").join("ffmpeg"),
                ] {
                    if let Some(tools) =
                        Self::from_dir_if_present(&candidate, ffmpeg_name, ffprobe_name)
                    {
                        return Ok(tools);
                    }
                }
                // Dev convenience: look up to 4 ancestor directories for `packaging/ffmpeg`.
                let mut ancestor = dir.to_path_buf();
                for _ in 0..4 {
                    let candidate = ancestor.join("packaging").join("ffmpeg");
                    if let Some(tools) =
                        Self::from_dir_if_present(&candidate, ffmpeg_name, ffprobe_name)
                    {
                        return Ok(tools);
                    }
                    if !ancestor.pop() {
                        break;
                    }
                }
            }
        }
        #[cfg(target_os = "macos")]
        for candidate in ["/opt/homebrew/bin", "/usr/local/bin"] {
            if let Some(tools) =
                Self::from_dir_if_present(Path::new(candidate), ffmpeg_name, ffprobe_name)
            {
                return Ok(tools);
            }
        }

        if let (Some(ffmpeg), Some(ffprobe)) =
            (find_in_path(ffmpeg_name), find_in_path(ffprobe_name))
        {
            return Ok(Self { ffmpeg, ffprobe });
        }

        bail!(
            "ffmpeg/ffprobe not found. Install FFmpeg, add it to PATH, set SPEKTRAFILM_FFMPEG_DIR, \
             or pass an explicit FFmpeg directory."
        )
    }

    pub fn from_dir(dir: &Path) -> Result<Self> {
        let (ffmpeg_name, ffprobe_name) = binary_names();
        let ffmpeg = dir.join(ffmpeg_name);
        let ffprobe = dir.join(ffprobe_name);
        if !ffmpeg.is_file() {
            bail!("ffmpeg not found at {}", ffmpeg.display());
        }
        if !ffprobe.is_file() {
            bail!("ffprobe not found at {}", ffprobe.display());
        }
        Ok(Self { ffmpeg, ffprobe })
    }

    fn from_dir_if_present(dir: &Path, ffmpeg_name: &str, ffprobe_name: &str) -> Option<Self> {
        let ffmpeg = dir.join(ffmpeg_name);
        let ffprobe = dir.join(ffprobe_name);
        if ffmpeg.is_file() && ffprobe.is_file() {
            Some(Self { ffmpeg, ffprobe })
        } else {
            None
        }
    }
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Basic information about a video clip reported by `ffprobe`.
///
/// `width` and `height` are **display dimensions** after auto-rotation; FFmpeg
/// auto-rotates decoded frames to this orientation by default.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub fps: Rational,
    pub frame_count: Option<u64>,
    pub duration_secs: Option<f64>,
    pub rotation_deg: i32,
    pub video_codec: Option<String>,
    pub pixel_format: Option<String>,
    pub bit_depth: Option<u32>,
    pub color_primaries: Option<String>,
    pub color_transfer: Option<String>,
    pub color_space: Option<String>,
    pub color_range: Option<String>,
    pub has_audio: bool,
    pub audio_codec: Option<String>,
    pub container: Option<String>,
}

impl VideoInfo {
    /// True when the transfer characteristics indicate PQ or HLG HDR.
    pub fn is_hdr(&self) -> bool {
        matches!(
            self.color_transfer.as_deref(),
            Some("smpte2084") | Some("arib-std-b67") | Some("pq") | Some("hlg")
        )
    }
}

fn json_f64(v: &serde_json::Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
}

fn json_opt_string(v: Option<&serde_json::Value>) -> Option<String> {
    let s = v?.as_str()?.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("unknown") || s.eq_ignore_ascii_case("reserved") {
        None
    } else {
        Some(s.to_string())
    }
}

fn stream_rotation(stream: &serde_json::Value) -> i32 {
    let raw = stream
        .get("side_data_list")
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .find_map(|sd| sd.get("rotation").and_then(json_f64))
        })
        .or_else(|| {
            stream
                .get("tags")
                .and_then(|t| t.get("rotate"))
                .and_then(json_f64)
        });
    let Some(raw) = raw else { return 0 };
    let rounded = raw.round() as i32;
    let norm = ((rounded % 360) + 360) % 360;
    if norm > 180 { norm - 360 } else { norm }
}

fn pixel_format_bit_depth(pix_fmt: &str, stream: &serde_json::Value) -> Option<u32> {
    if let Some(bits) = stream
        .get("bits_per_raw_sample")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|b| *b > 0)
    {
        return Some(bits);
    }
    for bits in [16u32, 14, 12, 10, 9] {
        if pix_fmt.contains(&format!("{bits}le")) || pix_fmt.contains(&format!("{bits}be")) {
            return Some(bits);
        }
    }
    Some(8)
}

/// Probe a video file using `ffprobe -print_format json`.
pub fn probe_video(input: &Path, tools: &FfmpegTools) -> Result<VideoInfo> {
    if !input.is_file() {
        bail!("video input not found: {}", input.display());
    }
    let output = hidden_command(&tools.ffprobe)
        .arg("-v")
        .arg("error")
        .arg("-print_format")
        .arg("json")
        .arg("-show_format")
        .arg("-show_streams")
        .arg(input)
        .output()
        .with_context(|| format!("failed to launch {}", tools.ffprobe.display()))?;
    if !output.status.success() {
        bail!(
            "ffprobe failed for {} ({}): {}",
            input.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).context("failed to parse ffprobe JSON output")?;
    parse_ffprobe_json(&json)
}

fn parse_ffprobe_json(json: &serde_json::Value) -> Result<VideoInfo> {
    let streams = json
        .get("streams")
        .and_then(|v| v.as_array())
        .context("ffprobe output has no streams array")?;
    let video = streams
        .iter()
        .find(|s| {
            s.get("codec_type").and_then(|v| v.as_str()) == Some("video")
                && s.get("disposition")
                    .and_then(|d| d.get("attached_pic"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0)
                    == 0
        })
        .context("no video stream found in input")?;

    let coded_w = video
        .get("width")
        .and_then(|v| v.as_u64())
        .filter(|v| *v > 0)
        .context("video stream has no positive width")? as u32;
    let coded_h = video
        .get("height")
        .and_then(|v| v.as_u64())
        .filter(|v| *v > 0)
        .context("video stream has no positive height")? as u32;
    let rotation_deg = stream_rotation(video);
    let (width, height) = if rotation_deg.rem_euclid(180) == 90 {
        (coded_h, coded_w)
    } else {
        (coded_w, coded_h)
    };

    let fps = ["avg_frame_rate", "r_frame_rate"]
        .iter()
        .find_map(|key| {
            video
                .get(*key)
                .and_then(|v| v.as_str())
                .and_then(Rational::parse)
        })
        .context(
            "ffprobe did not report a usable constant frame rate (VFR is not supported yet)",
        )?;

    let format = json.get("format");
    let frame_count = video
        .get("nb_frames")
        .and_then(|v| {
            v.as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .or_else(|| v.as_u64())
        })
        .filter(|n| *n > 0);
    let duration_secs = video
        .get("duration")
        .and_then(json_f64)
        .or_else(|| format.and_then(|f| f.get("duration")).and_then(json_f64))
        .filter(|d| d.is_finite() && *d >= 0.0);

    let pixel_format = json_opt_string(video.get("pix_fmt"));
    let bit_depth = pixel_format
        .as_deref()
        .and_then(|p| pixel_format_bit_depth(p, video));

    let audio = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(|v| v.as_str()) == Some("audio"));
    let audio_codec = audio
        .and_then(|a| a.get("codec_name"))
        .and_then(|v| v.as_str())
        .map(str::to_string);

    Ok(VideoInfo {
        width,
        height,
        fps,
        frame_count,
        duration_secs,
        rotation_deg,
        video_codec: json_opt_string(video.get("codec_name")),
        pixel_format,
        bit_depth,
        color_primaries: json_opt_string(video.get("color_primaries")),
        color_transfer: json_opt_string(video.get("color_transfer")),
        color_space: json_opt_string(video.get("color_space")),
        color_range: json_opt_string(video.get("color_range")),
        has_audio: audio.is_some(),
        audio_codec,
        container: json_opt_string(format.and_then(|f| f.get("format_name"))),
    })
}

fn collect_stderr(handle: JoinHandle<String>) -> String {
    handle.join().unwrap_or_default().trim().to_string()
}

fn spawn_stderr_reader<R: Read + Send + 'static>(mut reader: R) -> JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = reader.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
}

/// Optional decode-time FFmpeg filter applied before piping raw `rgb48le` frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DecodeFilter {
    /// Non-destructive right-angle rotation applied first (before crop/scale).
    pub rotation: spektrafilm_studio::Rotation90,
    /// Source crop rectangle `(x, y, width, height)` in rotated display-oriented pixels.
    pub crop: Option<(u32, u32, u32, u32)>,
    /// Target output `(width, height)` after optional rotation and crop.
    pub scale: Option<(u32, u32)>,
}

impl DecodeFilter {
    pub fn is_identity(self) -> bool {
        self.rotation.is_identity() && self.crop.is_none() && self.scale.is_none()
    }

    pub fn output_dimensions(self, src_w: u32, src_h: u32) -> (u32, u32) {
        let (rw, rh) = self.rotation.rotated_dimensions(src_w, src_h);
        let (cw, ch) = match self.crop {
            Some((_, _, w, h)) if w > 0 && h > 0 => (w, h),
            _ => (rw, rh),
        };
        match self.scale {
            Some((dw, dh)) if dw > 0 && dh > 0 => (dw, dh),
            _ => (cw, ch),
        }
    }

    fn build_vf_expr(self, src_w: u32, src_h: u32) -> Option<String> {
        let mut filters: Vec<String> = Vec::new();
        match self.rotation {
            spektrafilm_studio::Rotation90::Deg0 => {}
            spektrafilm_studio::Rotation90::Deg90 => filters.push("transpose=1".to_string()),
            spektrafilm_studio::Rotation90::Deg180 => filters.push("hflip,vflip".to_string()),
            spektrafilm_studio::Rotation90::Deg270 => filters.push("transpose=2".to_string()),
        }
        let (mut cur_w, mut cur_h) = self.rotation.rotated_dimensions(src_w, src_h);
        if let Some((x, y, w, h)) = self.crop {
            if w > 0 && h > 0 && (x != 0 || y != 0 || w != cur_w || h != cur_h) {
                filters.push(format!("crop={w}:{h}:{x}:{y}"));
                cur_w = w;
                cur_h = h;
            }
        }
        if let Some((dw, dh)) = self.scale {
            if dw > 0 && dh > 0 && (dw != cur_w || dh != cur_h) {
                filters.push(format!("scale={dw}:{dh}:flags=bilinear"));
            }
        }
        (!filters.is_empty()).then(|| filters.join(","))
    }
}

/// Sequential FFmpeg raw-frame decoder (`rgb48le` -> linear Rec.2020).
pub struct FfmpegFrameSource {
    child: Option<Child>,
    stdout: Option<ChildStdout>,
    stderr: Option<JoinHandle<String>>,
    pub info: VideoInfo,
    decode_width: u32,
    decode_height: u32,
    frame_bytes: usize,
    frames_read: u64,
}

impl FfmpegFrameSource {
    /// Open a decode stream starting at `start_frame`, optionally limiting
    /// output to `frame_count` frames.
    pub fn open(
        input: &Path,
        tools: &FfmpegTools,
        info: &VideoInfo,
        start_frame: u64,
        frame_count: Option<u64>,
    ) -> Result<Self> {
        Self::open_filtered(
            input,
            tools,
            info,
            start_frame,
            frame_count,
            DecodeFilter::default(),
        )
    }

    /// Open a decode stream with optional FFmpeg `-vf crop/scale` so preview
    /// and scrubbing avoid piping full 4K `rgb48le` frames across the pipe.
    pub fn open_filtered(
        input: &Path,
        tools: &FfmpegTools,
        info: &VideoInfo,
        start_frame: u64,
        frame_count: Option<u64>,
        filter: DecodeFilter,
    ) -> Result<Self> {
        if info.is_hdr() {
            bail!(
                "HDR video (transfer {:?}) is not supported yet; transcode the clip to SDR BT.709 first",
                info.color_transfer
            );
        }
        if frame_count == Some(0) {
            bail!("frame_count must be greater than zero");
        }
        if let Some(total) = info.frame_count {
            if start_frame >= total {
                bail!("start_frame {start_frame} is outside the source clip ({total} frames)");
            }
        }
        if let Some((x, y, w, h)) = filter.crop {
            let (rot_w, rot_h) = filter.rotation.rotated_dimensions(info.width, info.height);
            if w == 0 || h == 0 || x.saturating_add(w) > rot_w || y.saturating_add(h) > rot_h {
                bail!(
                    "decode crop ({x},{y},{w}x{h}) exceeds rotated video bounds ({rot_w}x{rot_h})"
                );
            }
        }

        let (decode_width, decode_height) = filter.output_dimensions(info.width, info.height);
        let frame_bytes = rgb48le_frame_len(decode_width, decode_height);
        if decode_width == 0 || decode_height == 0 || frame_bytes == 0 {
            bail!("invalid zero-sized video frame dimensions");
        }

        let mut cmd = hidden_command(&tools.ffmpeg);
        cmd.arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-nostdin");
        if start_frame > 0 {
            let start_secs = start_frame as f64 / info.fps.as_f64();
            cmd.arg("-ss").arg(format!("{start_secs:.6}"));
        }
        cmd.arg("-i").arg(input);
        if let Some(count) = frame_count {
            cmd.arg("-frames:v").arg(count.to_string());
        }
        cmd.arg("-map")
            .arg("0:v:0")
            .arg("-an")
            .arg("-sn")
            .arg("-dn");
        if let Some(vf) = filter.build_vf_expr(info.width, info.height) {
            cmd.arg("-vf").arg(vf);
        }
        cmd.arg("-fps_mode")
            .arg("passthrough")
            .arg("-f")
            .arg("rawvideo")
            .arg("-pix_fmt")
            .arg("rgb48le")
            .arg("pipe:1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .with_context(|| format!("failed to launch {} for decoding", tools.ffmpeg.display()))?;
        let stdout = child
            .stdout
            .take()
            .context("failed to capture ffmpeg stdout")?;
        let stderr = child
            .stderr
            .take()
            .context("failed to capture ffmpeg stderr")?;
        let stderr = spawn_stderr_reader(stderr);
        Ok(Self {
            child: Some(child),
            stdout: Some(stdout),
            stderr: Some(stderr),
            info: info.clone(),
            decode_width,
            decode_height,
            frame_bytes,
            frames_read: 0,
        })
    }

    /// Output dimensions produced by this decoder (after optional crop/scale filter).
    pub fn decode_dimensions(&self) -> (u32, u32) {
        (self.decode_width, self.decode_height)
    }

    /// Number of frames successfully returned so far.
    pub fn frames_read(&self) -> u64 {
        self.frames_read
    }

    /// Read and convert the next frame, returning `Ok(None)` at clean EOF.
    pub fn next_frame(&mut self) -> Result<Option<ImageBuf>> {
        let Some(stdout) = self.stdout.as_mut() else {
            return Ok(None);
        };
        let mut buf = vec![0u8; self.frame_bytes];
        let mut filled = 0usize;
        while filled < buf.len() {
            match stdout.read(&mut buf[filled..]) {
                Ok(0) => {
                    if filled == 0 {
                        return Ok(None);
                    }
                    bail!(
                        "ffmpeg decode stream ended inside a frame ({filled}/{} bytes)",
                        buf.len()
                    );
                }
                Ok(n) => filled += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e).context("failed reading raw frames from ffmpeg stdout"),
            }
        }
        let img = rgb48le_to_linear_rec2020(&buf, self.decode_width, self.decode_height)?;
        self.frames_read += 1;
        Ok(Some(img))
    }

    fn wait_and_collect(&mut self) -> Result<()> {
        self.stdout.take();
        let status = match self.child.take() {
            Some(mut child) => Some(child.wait().context("failed waiting for ffmpeg decoder")?),
            None => None,
        };
        let stderr = self.stderr.take().map(collect_stderr).unwrap_or_default();
        if let Some(status) = status {
            if !status.success() {
                bail!("ffmpeg decoder failed ({status}): {stderr}");
            }
        }
        Ok(())
    }

    /// Wait for the decoder to exit and verify a clean exit status.
    pub fn finish(mut self) -> Result<()> {
        self.wait_and_collect()
    }

    /// Stop decoding immediately and reap the child process.
    pub fn abort(&mut self) {
        self.stdout.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(stderr) = self.stderr.take() {
            let _ = stderr.join();
        }
    }
}

impl Drop for FfmpegFrameSource {
    fn drop(&mut self) {
        self.abort();
    }
}

/// Audio handling for the exported video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AudioMode {
    /// Copy the source clip's first audio stream without re-encoding.
    #[default]
    Copy,
    /// Export video without an audio stream.
    None,
}

/// High-level video export codec presets mapped onto FFmpeg encoders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VideoCodecPreset {
    #[default]
    H264,
    H265,
    Av1,
    ProRes422Hq,
    ProRes4444,
    DnxhR,
    Vp9Webm,
    Gif,
    AnimatedWebp,
}

impl VideoCodecPreset {
    pub fn extension(self) -> &'static str {
        match self {
            Self::H264 | Self::H265 | Self::Av1 => "mp4",
            Self::ProRes422Hq | Self::ProRes4444 | Self::DnxhR => "mov",
            Self::Vp9Webm => "webm",
            Self::Gif => "gif",
            Self::AnimatedWebp => "webp",
        }
    }

    pub fn software_encoder(self) -> &'static str {
        match self {
            Self::H264 => "libx264",
            Self::H265 => "libx265",
            Self::Av1 => "libsvtav1",
            Self::ProRes422Hq | Self::ProRes4444 => "prores_ks",
            Self::DnxhR => "dnxhd",
            Self::Vp9Webm => "libvpx-vp9",
            Self::Gif => "gif",
            Self::AnimatedWebp => "libwebp_anim",
        }
    }

    pub fn default_pixel_format(self) -> &'static str {
        match self {
            Self::H264 | Self::H265 | Self::Av1 | Self::Vp9Webm | Self::AnimatedWebp => "yuv420p",
            Self::ProRes422Hq | Self::DnxhR => "yuv422p10le",
            Self::ProRes4444 => "yuva444p10le",
            Self::Gif => "rgb8",
        }
    }

    pub fn from_codec_name(codec: &str) -> Option<Self> {
        match codec.trim().to_ascii_lowercase().as_str() {
            "h264" | "libx264" | "h264_nvenc" | "h264_amf" | "h264_qsv" | "h264_videotoolbox" => {
                Some(Self::H264)
            }
            "h265" | "hevc" | "libx265" | "hevc_nvenc" | "hevc_amf" | "hevc_qsv"
            | "hevc_videotoolbox" => Some(Self::H265),
            "av1" | "libsvtav1" | "libaom-av1" | "av1_nvenc" | "av1_amf" | "av1_qsv" => {
                Some(Self::Av1)
            }
            "prores_422_hq" | "prores422hq" | "prores_ks" | "prores" => Some(Self::ProRes422Hq),
            "prores_4444" | "prores4444" => Some(Self::ProRes4444),
            "dnxhr" | "dnxhd" => Some(Self::DnxhR),
            "vp9" | "vp9_webm" | "libvpx-vp9" | "webm" => Some(Self::Vp9Webm),
            "gif" => Some(Self::Gif),
            "webp" | "animated_webp" | "libwebp_anim" => Some(Self::AnimatedWebp),
            _ => None,
        }
    }
}

/// Discovered hardware encoders available in the active FFmpeg binary (probed once per process).
#[derive(Debug, Clone, Default)]
pub struct AvailableHwEncoders {
    pub h264: Option<&'static str>,
    pub h265: Option<&'static str>,
    pub av1: Option<&'static str>,
}

/// Probe once per process which hardware video encoders are actually present and runnable.
pub fn probe_hw_encoders(tools: &FfmpegTools) -> AvailableHwEncoders {
    use std::sync::OnceLock;
    static CACHE: OnceLock<AvailableHwEncoders> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let Ok(out) = hidden_command(&tools.ffmpeg)
                .args(["-hide_banner", "-encoders"])
                .output()
            else {
                return AvailableHwEncoders::default();
            };
            let list = String::from_utf8_lossy(&out.stdout);
            let can_use = |enc: &str| -> bool {
                if !list.contains(enc) {
                    return false;
                }
                let ok = hidden_command(&tools.ffmpeg)
                    .args([
                        "-hide_banner",
                        "-loglevel",
                        "error",
                        "-f",
                        "lavfi",
                        "-i",
                        "nullsrc=size=256x256:rate=30:duration=0.05",
                        "-frames:v",
                        "1",
                        "-pix_fmt",
                        "yuv420p",
                        "-c:v",
                        enc,
                        "-f",
                        "null",
                        "-",
                    ])
                    .output()
                    .is_ok_and(|o| o.status.success());
                ok
            };
            let first = |cands: &[&'static str]| -> Option<&'static str> {
                cands.iter().copied().find(|c| can_use(c))
            };
            AvailableHwEncoders {
                h264: first(&["h264_nvenc", "h264_videotoolbox", "h264_amf", "h264_qsv"]),
                h265: first(&["hevc_nvenc", "hevc_videotoolbox", "hevc_amf", "hevc_qsv"]),
                av1: first(&["av1_nvenc", "av1_amf", "av1_qsv"]),
            }
        })
        .clone()
}

/// Video encoder settings for the FFmpeg CLI backend.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EncodeConfig {
    /// FFmpeg video encoder name (`libx264`, `libx265`, `prores_ks`, `dnxhd`, `libvpx-vp9`, `gif`, `libwebp_anim`, ...).
    pub video_codec: String,
    /// Constant-rate-factor quality for codecs that support `-crf`.
    pub crf: Option<u32>,
    /// Speed/efficiency preset for x264/x265.
    pub preset: Option<String>,
    /// Output pixel format (`yuv420p` for maximum player compatibility).
    pub pixel_format: String,
    /// Automatically prefer a probed hardware encoder (NVENC / VideoToolbox / AMF / QSV) when available.
    #[serde(default)]
    pub use_hardware_encoder: bool,
    /// Additional raw FFmpeg output arguments for advanced users.
    pub extra_args: Vec<String>,
}

impl Default for EncodeConfig {
    fn default() -> Self {
        Self {
            video_codec: "libx264".to_string(),
            crf: Some(18),
            preset: Some("medium".to_string()),
            pixel_format: "yuv420p".to_string(),
            use_hardware_encoder: false,
            extra_args: Vec::new(),
        }
    }
}

fn resolve_encoder_name(tools: &FfmpegTools, config: &EncodeConfig) -> String {
    if !config.use_hardware_encoder {
        return config.video_codec.clone();
    }
    let hw = probe_hw_encoders(tools);
    match config.video_codec.as_str() {
        "libx264" => hw.h264.unwrap_or("libx264").to_string(),
        "libx265" => hw.h265.unwrap_or("libx265").to_string(),
        "libsvtav1" | "libaom-av1" => hw.av1.unwrap_or(config.video_codec.as_str()).to_string(),
        other => other.to_string(),
    }
}

fn codec_supports_crf(codec: &str) -> bool {
    matches!(
        codec,
        "libx264" | "libx265" | "libvpx" | "libvpx-vp9" | "libaom-av1" | "libsvtav1" | "libx264rgb"
    )
}

fn codec_supports_preset(codec: &str) -> bool {
    matches!(codec, "libx264" | "libx265")
}

fn codec_is_nvenc(codec: &str) -> bool {
    matches!(codec, "h264_nvenc" | "hevc_nvenc" | "av1_nvenc")
}

fn codec_is_qsv_or_amf(codec: &str) -> bool {
    codec.ends_with("_qsv") || codec.ends_with("_amf") || codec.ends_with("_videotoolbox")
}

fn codec_supports_audio(codec: &str, output: &Path) -> bool {
    let ext = output
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    !matches!(codec, "gif" | "libwebp_anim" | "libwebp") && !matches!(ext.as_str(), "gif" | "webp")
}

fn nvenc_preset(preset: &str) -> &str {
    match preset {
        "ultrafast" | "veryfast" => "p1",
        "faster" | "fast" => "p2",
        "medium" => "p4",
        "slow" => "p5",
        "slower" => "p6",
        "veryslow" => "p7",
        p if matches!(p, "p1" | "p2" | "p3" | "p4" | "p5" | "p6" | "p7") => p,
        _ => "p4",
    }
}

/// Streaming raw-frame encoder that pipes `rgb48le` frames into FFmpeg.
pub struct FfmpegFrameEncoder {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    stderr: Option<JoinHandle<String>>,
    output: PathBuf,
    width: u32,
    height: u32,
    frames_written: u64,
}

impl FfmpegFrameEncoder {
    /// Start an FFmpeg encode process. `start_secs` is used to seek the audio
    /// stream when copying audio; `duration_secs` trims output to the video
    /// duration.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        tools: &FfmpegTools,
        input: &Path,
        output: &Path,
        fps: Rational,
        width: u32,
        height: u32,
        start_secs: f64,
        duration_secs: Option<f64>,
        audio: AudioMode,
        config: &EncodeConfig,
        overwrite: bool,
    ) -> Result<Self> {
        if width == 0 || height == 0 {
            bail!("output dimensions must be greater than zero");
        }
        if output.exists() && !overwrite {
            bail!(
                "output file already exists: {} (pass --overwrite to replace it)",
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
        let effective_codec = resolve_encoder_name(tools, config);
        let is_gif = effective_codec == "gif";
        let is_webp_anim = matches!(effective_codec.as_str(), "libwebp_anim" | "libwebp");
        let is_prores = effective_codec == "prores_ks";
        let is_dnxhr = effective_codec == "dnxhd";
        let pixel_format = if is_gif {
            "rgb8"
        } else if is_prores && config.pixel_format == "yuv420p" {
            "yuv422p10le"
        } else if is_dnxhr && config.pixel_format == "yuv420p" {
            "yuv422p10le"
        } else {
            config.pixel_format.trim()
        };
        if pixel_format.is_empty() {
            bail!("encoder pixel_format must not be empty");
        }
        if pixel_format.starts_with("yuv420") && (width % 2 != 0 || height % 2 != 0) {
            bail!(
                "{pixel_format} requires even output dimensions, got {width}x{height}; \
                 choose another pixel format such as yuv444p"
            );
        }

        let copy_audio = matches!(audio, AudioMode::Copy)
            && start_secs >= 0.0
            && codec_supports_audio(&effective_codec, output);
        let mut cmd = hidden_command(&tools.ffmpeg);
        cmd.arg("-hide_banner").arg("-loglevel").arg("error");
        cmd.arg(if overwrite { "-y" } else { "-n" });
        cmd.arg("-f")
            .arg("rawvideo")
            .arg("-pix_fmt")
            .arg("rgb48le")
            .arg("-s")
            .arg(format!("{width}x{height}"))
            .arg("-r")
            .arg(fps.ffmpeg_str())
            .arg("-i")
            .arg("pipe:0");

        if copy_audio {
            if start_secs > 0.0 {
                cmd.arg("-ss").arg(format!("{start_secs:.6}"));
            }
            cmd.arg("-i").arg(input);
        }

        cmd.arg("-map").arg("0:v:0");
        if copy_audio {
            cmd.arg("-map").arg("1:a:0?");
        }
        cmd.arg("-c:v").arg(&effective_codec);
        if is_prores {
            let profile = if pixel_format.contains("444") { "4" } else { "3" };
            cmd.args(["-profile:v", profile, "-vendor", "apl0"]);
        } else if is_dnxhr {
            cmd.args(["-profile:v", "dnxhr_hqx"]);
        } else if effective_codec == "libvpx-vp9" {
            cmd.args(["-b:v", "0", "-row-mt", "1"]);
        } else if effective_codec == "libsvtav1" {
            cmd.args(["-preset", "6"]);
        }
        if codec_supports_preset(&effective_codec) {
            if let Some(preset) = config.preset.as_deref().filter(|p| !p.is_empty()) {
                cmd.arg("-preset").arg(preset);
            }
        }
        if codec_supports_crf(&effective_codec) {
            if let Some(crf) = config.crf {
                cmd.arg("-crf").arg(crf.to_string());
            }
        } else if codec_is_nvenc(&effective_codec) {
            let preset = config
                .preset
                .as_deref()
                .filter(|p| !p.is_empty())
                .map(nvenc_preset)
                .unwrap_or("p4");
            cmd.arg("-preset").arg(preset).arg("-tune").arg("hq");
            if let Some(crf) = config.crf {
                cmd.arg("-rc").arg("vbr").arg("-cq").arg(crf.to_string()).arg("-b:v").arg("0");
            }
        } else if codec_is_qsv_or_amf(&effective_codec) {
            if let Some(crf) = config.crf {
                let flag = if effective_codec.ends_with("_videotoolbox") { "-q:v" } else { "-global_quality" };
                cmd.arg(flag).arg(crf.to_string());
            }
        } else if is_webp_anim {
            cmd.args(["-loop", "0", "-lossless", "0"]);
            if let Some(crf) = config.crf {
                let q = (100u32.saturating_sub(crf * 2)).clamp(30, 98);
                cmd.arg("-quality").arg(q.to_string());
            }
        }
        if copy_audio {
            // Re-encode audio to opus for webm containers so stream copy doesn't fail
            let out_ext = output.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if out_ext == "webm" {
                cmd.args(["-c:a", "libopus", "-b:a", "192k"]);
            } else {
                cmd.args(["-c:a", "copy"]);
            }
        } else {
            cmd.arg("-an");
        }

        if is_gif {
            cmd.args(["-vf", "split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=3", "-loop", "0"]);
        } else {
            if pixel_format.starts_with("yuv") {
                cmd.arg("-vf").arg(format!(
                    "scale=out_color_matrix=bt709:out_range=tv,format={pixel_format},setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv"
                ));
            }
            cmd.arg("-pix_fmt").arg(pixel_format);
            if !is_webp_anim {
                cmd.arg("-colorspace")
                    .arg("bt709")
                    .arg("-color_primaries")
                    .arg("bt709")
                    .arg("-color_trc")
                    .arg("bt709")
                    .arg("-color_range")
                    .arg("tv");
            }
        }

        if copy_audio {
            if let Some(duration) = duration_secs.filter(|d| d.is_finite() && *d > 0.0) {
                cmd.arg("-t").arg(format!("{duration:.6}"));
            }
        }
        if let Some(ext) = output.extension().and_then(|e| e.to_str()) {
            if matches!(ext.to_ascii_lowercase().as_str(), "mp4" | "mov" | "m4v")
                && !is_gif
                && !is_webp_anim
            {
                cmd.arg("-movflags").arg("+faststart");
            }
        }
        for arg in &config.extra_args {
            cmd.arg(arg);
        }
        cmd.arg(output);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .with_context(|| format!("failed to launch {} for encoding", tools.ffmpeg.display()))?;
        let stdin = child
            .stdin
            .take()
            .context("failed to capture ffmpeg stdin")?;
        let stderr = child
            .stderr
            .take()
            .context("failed to capture ffmpeg stderr")?;
        let stderr = spawn_stderr_reader(stderr);
        Ok(Self {
            child: Some(child),
            stdin: Some(stdin),
            stderr: Some(stderr),
            output: output.to_path_buf(),
            width,
            height,
            frames_written: 0,
        })
    }

    pub fn frames_written(&self) -> u64 {
        self.frames_written
    }

    /// Convert one linear Rec.2020 frame to display RGB and write it to FFmpeg.
    pub fn write_frame(&mut self, img: &ImageBuf) -> Result<()> {
        if img.width != self.width || img.height != self.height {
            bail!(
                "frame is {}x{} but encoder expects {}x{}",
                img.width,
                img.height,
                self.width,
                self.height
            );
        }
        let bytes = linear_rec2020_to_rgb48le(img);
        let stdin = self
            .stdin
            .as_mut()
            .context("encoder stdin is already closed")?;
        if let Err(e) = stdin.write_all(&bytes) {
            self.stdin.take();
            let message = self.stderr.take().map(collect_stderr).unwrap_or_default();
            bail!("failed writing frame to ffmpeg encoder: {e}; ffmpeg stderr: {message}");
        }
        self.frames_written += 1;
        Ok(())
    }

    fn finish_inner(&mut self) -> Result<()> {
        self.stdin.take();
        let status = match self.child.take() {
            Some(mut child) => Some(child.wait().context("failed waiting for ffmpeg encoder")?),
            None => None,
        };
        let stderr = self.stderr.take().map(collect_stderr).unwrap_or_default();
        if let Some(status) = status {
            if !status.success() {
                let _ = std::fs::remove_file(&self.output);
                bail!("ffmpeg encoder failed ({status}): {stderr}");
            }
        }
        Ok(())
    }

    /// Close the frame stream, wait for the encoder, and verify success.
    pub fn finish(mut self) -> Result<()> {
        self.finish_inner()
    }

    /// Abort encoding, kill FFmpeg, and delete any partial output file.
    pub fn abort(&mut self) {
        self.stdin.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(stderr) = self.stderr.take() {
            let _ = stderr.join();
        }
        let _ = std::fs::remove_file(&self.output);
    }
}

impl Drop for FfmpegFrameEncoder {
    fn drop(&mut self) {
        if self.child.is_some() {
            self.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rational_parses_and_normalizes() {
        let r = Rational::parse("30000/1001").unwrap();
        assert_eq!(
            r,
            Rational {
                num: 30000,
                den: 1001
            }
        );
        assert!((r.as_f64() - 29.970_029_970).abs() < 1e-6);
        assert_eq!(Rational::parse("0/0"), None);
        assert_eq!(Rational::new(50, 100), Rational { num: 1, den: 2 });
    }

    #[test]
    fn ffprobe_json_parses_display_orientation_and_audio() {
        let json: serde_json::Value = serde_json::from_str(
            r#"{
              "streams": [
                {"codec_type":"audio","codec_name":"aac"},
                {"codec_type":"video","codec_name":"h264","width":1920,"height":1080,
                 "pix_fmt":"yuv420p10le","avg_frame_rate":"30000/1001","r_frame_rate":"30000/1001",
                 "nb_frames":"60","duration":"2.002","color_transfer":"bt709",
                 "color_primaries":"bt709","color_space":"bt709","color_range":"tv",
                 "side_data_list":[{"rotation":-90}],
                 "disposition":{"attached_pic":0}}
              ],
              "format":{"format_name":"mov,mp4","duration":"2.002"}
            }"#,
        )
        .unwrap();
        let info = parse_ffprobe_json(&json).unwrap();
        assert_eq!((info.width, info.height), (1080, 1920));
        assert_eq!(info.rotation_deg, -90);
        assert_eq!(
            info.fps,
            Rational {
                num: 30000,
                den: 1001
            }
        );
        assert_eq!(info.frame_count, Some(60));
        assert_eq!(info.bit_depth, Some(10));
        assert!(info.has_audio);
        assert_eq!(info.audio_codec.as_deref(), Some("aac"));
        assert!(!info.is_hdr());
    }

    #[test]
    fn hdr_transfer_is_detected() {
        let mut info = VideoInfo {
            width: 3840,
            height: 2160,
            fps: Rational::default(),
            frame_count: None,
            duration_secs: None,
            rotation_deg: 0,
            video_codec: Some("hevc".into()),
            pixel_format: Some("yuv420p10le".into()),
            bit_depth: Some(10),
            color_primaries: Some("bt2020".into()),
            color_transfer: Some("smpte2084".into()),
            color_space: Some("bt2020nc".into()),
            color_range: Some("tv".into()),
            has_audio: false,
            audio_codec: None,
            container: Some("mp4".into()),
        };
        assert!(info.is_hdr());
        info.color_transfer = Some("bt709".into());
        assert!(!info.is_hdr());
    }

    #[test]
    fn nvenc_codec_and_preset_mapping() {
        assert!(codec_is_nvenc("h264_nvenc"));
        assert!(codec_is_nvenc("hevc_nvenc"));
        assert!(codec_is_nvenc("av1_nvenc"));
        assert!(!codec_is_nvenc("libx264"));
        assert_eq!(nvenc_preset("ultrafast"), "p1");
        assert_eq!(nvenc_preset("fast"), "p2");
        assert_eq!(nvenc_preset("medium"), "p4");
        assert_eq!(nvenc_preset("slow"), "p5");
        assert_eq!(nvenc_preset("veryslow"), "p7");
        assert_eq!(nvenc_preset("p6"), "p6");
        assert_eq!(nvenc_preset("unknown"), "p4");
    }
}
