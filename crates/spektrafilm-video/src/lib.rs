//! Clip-based video processing pipeline for Laterna Magica.
//!
//! The crate wraps the existing still-photo look engine (`StudioEngine`) with:
//! * FFmpeg-CLI backed probing, 16-bit raw-frame decoding and encoding,
//! * frame-exact clip trimming and timeline mapping,
//! * temporal film effects (Film Breath, Gate Weave, animated Film Damage),
//! * per-frame spectral grain seeding for boiling film grain,
//! * optional audio stream copy.
//!
//! Static look controls (spectral film profiles, LUTs, optics, photo frames,
//! photo defects) stay in [`spektrafilm_studio::StudioRecipe`]; only temporal
//! motion lives in [`TemporalParams`].

pub use spektrafilm_studio::analog_video;
pub mod color;
pub mod ffmpeg;
pub mod motion;
pub mod process;
pub mod session;
pub mod shutter;
pub mod timeline;
pub use spektrafilm_studio::vhs_phys;

pub use color::{
    RGB48LE_BYTES_PER_PIXEL, linear_rec2020_pixel_to_rgb48le, linear_rec2020_to_rgb48le,
    rgb48le_frame_len, rgb48le_pixel_to_linear_rec2020, rgb48le_to_linear_rec2020,
};
pub use ffmpeg::{
    AudioMode, AvailableHwEncoders, DecodeFilter, EncodeConfig, FfmpegFrameEncoder,
    FfmpegFrameSource, FfmpegTools, Rational, VideoCodecPreset, VideoInfo, probe_hw_encoders,
    probe_video,
};
pub use motion::{
    DamageLayerParams, FilmBreathParams, FilmBreathSample, FilmDamageParams, FilmDamageSample,
    FrameMotion, GateWeaveParams, GateWeaveSample, TemporalParams, TransportDefectParams,
    TransportDefectSample, apply_film_breath, apply_gate_weave,
};
pub use process::{
    VideoProgress, VideoRenderConfig, VideoRenderSummary, probe_video_file, render_video_file,
    render_video_frame_linear,
};
pub use session::{PreparedVideoFrame, PreparedVideoSession};
pub use shutter::{ShutterParams, ShutterWeights, blend_shutter_frames};
pub use timeline::{ClipRange, FrameTime, TimelinePlan, scaled_dimensions};
pub use analog_video::{
    AnalogVideoModel, AnalogVideoParams, AnalogVideoProcessor, CrtParams, TapePreset,
    TapeSignalParams, TapeSpeed, apply_analog_video_frame,
};
pub use vhs_phys::{TubeKind, VhsPhysParams, VhsPhysPreset, VhsPhysStandard};
