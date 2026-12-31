use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spektrafilm_core::pipeline::{Pipeline, PreparedResidentChain};
use spektrafilm_core::profile;
use spektrafilm_gpu::ComputeBackend;
use spektrafilm_gpu::cpu_backend::CpuBackend;
use spektrafilm_lut::{Lut3D, LutColorSpace};
use spektrafilm_math::colorspace::{
    ADOBE_RGB_TO_XYZ_F64, REC2020_TO_XYZ_F64, SRGB_TO_XYZ_F64, XYZ_TO_ADOBE_RGB_F64,
    XYZ_TO_CANON_CINEMA_GAMUT_F64, XYZ_TO_DISPLAY_P3_F64, XYZ_TO_FGAMUT_F64, XYZ_TO_REC2020_F64,
    XYZ_TO_SGAMUT3_CINE_F64, XYZ_TO_SRGB_F64, XYZ_TO_VGAMUT_F64, DISPLAY_P3_TO_XYZ_F64,
    adobe_rgb_decode, adobe_rgb_encode, apple_log_encode, clog3_encode, convert_rgb_linear,
    flog2_encode, nlog_encode, slog3_encode, srgb_decode_f64, srgb_encode_f64, vlog_encode,
};
use spektrafilm_math::gaussian;
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::{from_f64, to_f64};

use crate::analog_defects;
use crate::catalog::ProfileSummary;
use crate::chromatic_aberration;
use crate::crop;
use crate::double_exposure::{self, DoubleExposureContext};
use crate::io::{load_image, save_image};
use crate::lut_bake;
use crate::mode3;
use crate::paper_frame;
use crate::recipe::{
    DoubleExposureMode, ExportBackend, LutPlacement, PreConditioningParams, StudioRecipe,
    WorkflowMode, WorkingColorSpace,
};
use crate::reference_match;
use crate::scanner_fx;
use crate::store::UserStore;
use crate::vintage_bokeh::{self, DepthMapBuf};

/// Global full-frame pixel geometry for resolution-independent, tile-seamless spatial effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullFrameCoord {
    pub full_width: u32,
    pub full_height: u32,
    pub origin_x: u32,
    pub origin_y: u32,
}

impl FullFrameCoord {
    pub fn full(width: u32, height: u32) -> Self {
        Self {
            full_width: width.max(1),
            full_height: height.max(1),
            origin_x: 0,
            origin_y: 0,
        }
    }

    pub fn full_long(self) -> f32 {
        self.full_width.max(self.full_height).max(1) as f32
    }
}

#[derive(Debug, Clone)]
pub struct RenderResult {
    pub linear_rec2020: ImageBuf,
    pub elapsed_ms: u64,
    pub backend_used: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderSummary {
    pub input_path: String,
    pub output_path: String,
    pub input_width: u32,
    pub input_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub color_space: WorkingColorSpace,
    pub backend_used: String,
    pub elapsed_ms: u64,
}

/// Unified render engine shared by Windows GUI, CLI, MCP server, and Phase 2 Android FFI.
#[derive(Clone)]
pub struct StudioEngine {
    data_dir: PathBuf,
    gpu_backend: Option<Arc<dyn ComputeBackend>>,
    cpu_backend: Arc<dyn ComputeBackend>,
}

/// Session-scoped cache for parsed profiles, loaded LUTs and the calibrated
/// Spektrafilm core pipeline. It deliberately lives outside `StudioEngine` so
/// existing one-off renders keep their exact behavior while video/preview
/// sessions can reuse the expensive calibration across frames.
#[derive(Default)]
struct StudioRenderCache {
    profiles: BTreeMap<(String, Option<PathBuf>), Arc<profile::Profile>>,
    luts: BTreeMap<PathBuf, Arc<Lut3D>>,
    core_pipeline: Option<CachedCorePipeline>,
    enable_post_film_cache: bool,
    post_film: Option<CachedPostFilm>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
struct BufSignature {
    width: u32,
    height: u32,
    ptr: usize,
    len: usize,
    sample_hash: u64,
}

impl BufSignature {
    fn from_scalars(width: u32, height: u32, ptr: usize, len: usize, mut at: impl FnMut(usize) -> u64) -> Self {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ (len as u64);
        let mut mix = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        };
        if len <= 65_536 {
            for i in 0..len {
                mix(at(i));
            }
        } else {
            let head = 8.min(len);
            for i in 0..head {
                mix(at(i));
            }
            let step = (len / 512).max(1);
            let mut i = 0;
            while i < len {
                mix(at(i));
                i += step;
            }
            for i in (len.saturating_sub(8))..len {
                mix(at(i));
            }
        }
        Self {
            width,
            height,
            ptr,
            len,
            sample_hash: h,
        }
    }

    fn from_image(img: &ImageBuf) -> Self {
        Self::from_scalars(
            img.width,
            img.height,
            img.data.as_ptr() as usize,
            img.data.len(),
            |i| to_f64(img.data[i]).to_bits(),
        )
    }

    fn from_depth(dm: &DepthMapBuf) -> Self {
        Self::from_scalars(
            dm.width,
            dm.height,
            dm.data.as_ptr() as usize,
            dm.data.len(),
            |i| dm.data[i].to_bits() as u64,
        )
    }
}

#[derive(PartialEq, Eq)]
struct PostFilmCheckpointKey {
    input_sig: BufSignature,
    max_dim: Option<u32>,
    backend_name: String,
    precomputed_ae_ev_bits: Option<u32>,
    overlay_dir: Option<PathBuf>,
    resolved_lut_path: Option<PathBuf>,
    depth_map_sig: Option<BufSignature>,
    second_exposure_sig: Option<(BufSignature, Option<u32>, Option<u32>)>,
    pre_and_film_fingerprint: u128,
}

struct CachedPostFilm {
    key: PostFilmCheckpointKey,
    image: ImageBuf,
    eff_coord: FullFrameCoord,
    backend_name: String,
}

fn post_film_recipe_fingerprint(recipe: &StudioRecipe) -> u128 {
    stable_fingerprint(&(
        &recipe.mode,
        recipe.film_active,
        &recipe.film_profile,
        &recipe.print_profile,
        recipe.scan_film,
        recipe.direct_negative_scan,
        recipe.force_print_positive,
        (&recipe.rotation, &recipe.crop),
        &recipe.runtime,
        &recipe.preconditioning,
        (&recipe.vintage_bokeh, &recipe.creative_optics),
        &recipe.chromatic_aberration,
        &recipe.analog_defects.light_leaks,
        &recipe.grain_style,
        &recipe.lut,
        &recipe.double_exposure,
    ))
}

#[inline]
fn f32_key_bits(v: f32) -> u32 {
    if v.is_nan() {
        f32::NAN.to_bits()
    } else if v == 0.0 {
        0
    } else {
        v.to_bits()
    }
}

struct CachedCorePipeline {
    key: CorePipelineKey,
    pipeline: Pipeline,
    spectral_ok: bool,
    film_is_bw: bool,
    resident: Option<ResidentChainCache>,
}

/// Stable, allocation-free fingerprint of the calibration-relevant runtime
/// parameters (grain seed zeroed) plus the profile/overlay identity. Replaces
/// the per-frame JSON cache key while keeping the same invalidation semantics.
#[derive(PartialEq, Eq)]
struct CorePipelineKey {
    film_profile: String,
    print_name: String,
    overlay_dir: Option<PathBuf>,
    effective_data_dir: PathBuf,
    effective_scan_film: bool,
    mono_override: bool,
    params_fingerprint: u128,
}

/// Resolution-keyed CPU-resident film chain inputs derived from the cached
/// [`Pipeline`]; rebuilt only when the pipeline or working size changes.
struct ResidentChainCache {
    width: u32,
    height: u32,
    chain: PreparedResidentChain,
}

/// Deterministic 128-bit fingerprint of a serializable value without
/// allocating a textual key.
struct FingerprintHasher {
    h1: u64,
    h2: u64,
}

impl FingerprintHasher {
    fn new() -> Self {
        Self {
            h1: 0xcbf2_9ce4_8422_2325,
            h2: 0x8422_2325_cbf2_9ce4,
        }
    }

    #[inline]
    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.h1 ^= b as u64;
            self.h1 = self.h1.wrapping_mul(0x0000_0100_0000_01b3);
            self.h2 ^= b as u64;
            self.h2 = self.h2.wrapping_mul(0x9e37_79b1_85eb_ca87);
        }
    }

    #[inline]
    fn tag(&mut self, tag: u8) {
        self.write_bytes(&[tag]);
    }

    #[inline]
    fn write_len(&mut self, len: usize) {
        self.write_bytes(&(len as u64).to_le_bytes());
    }

    #[inline]
    fn write_str(&mut self, s: &str) {
        self.tag(0x05);
        self.write_len(s.len());
        self.write_bytes(s.as_bytes());
    }

    fn finish(&self) -> u128 {
        ((self.h1 as u128) << 64) | self.h2 as u128
    }
}

#[derive(Debug)]
struct FingerprintError;

impl std::fmt::Display for FingerprintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("fingerprint serialization error")
    }
}

impl std::error::Error for FingerprintError {}

impl serde::ser::Error for FingerprintError {
    fn custom<T: std::fmt::Display>(_msg: T) -> Self {
        FingerprintError
    }
}

struct FingerprintCompound<'a> {
    hasher: &'a mut FingerprintHasher,
}

impl<'a> serde::ser::SerializeSeq for FingerprintCompound<'a> {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_element<T: ?Sized + serde::Serialize>(
        &mut self,
        value: &T,
    ) -> Result<(), Self::Error> {
        value.serialize(&mut *self.hasher)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.hasher.tag(0xFE);
        Ok(())
    }
}

impl<'a> serde::ser::SerializeTuple for FingerprintCompound<'a> {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_element<T: ?Sized + serde::Serialize>(
        &mut self,
        value: &T,
    ) -> Result<(), Self::Error> {
        value.serialize(&mut *self.hasher)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.hasher.tag(0xFE);
        Ok(())
    }
}

impl<'a> serde::ser::SerializeTupleStruct for FingerprintCompound<'a> {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_field<T: ?Sized + serde::Serialize>(
        &mut self,
        value: &T,
    ) -> Result<(), Self::Error> {
        value.serialize(&mut *self.hasher)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.hasher.tag(0xFE);
        Ok(())
    }
}

impl<'a> serde::ser::SerializeTupleVariant for FingerprintCompound<'a> {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_field<T: ?Sized + serde::Serialize>(
        &mut self,
        value: &T,
    ) -> Result<(), Self::Error> {
        value.serialize(&mut *self.hasher)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.hasher.tag(0xFE);
        Ok(())
    }
}

impl<'a> serde::ser::SerializeMap for FingerprintCompound<'a> {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_key<T: ?Sized + serde::Serialize>(
        &mut self,
        key: &T,
    ) -> Result<(), Self::Error> {
        key.serialize(&mut *self.hasher)
    }
    fn serialize_value<T: ?Sized + serde::Serialize>(
        &mut self,
        value: &T,
    ) -> Result<(), Self::Error> {
        value.serialize(&mut *self.hasher)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.hasher.tag(0xFE);
        Ok(())
    }
}

impl<'a> serde::ser::SerializeStruct for FingerprintCompound<'a> {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_field<T: ?Sized + serde::Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.hasher.write_str(key);
        value.serialize(&mut *self.hasher)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.hasher.tag(0xFE);
        Ok(())
    }
}

impl<'a> serde::ser::SerializeStructVariant for FingerprintCompound<'a> {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_field<T: ?Sized + serde::Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.hasher.write_str(key);
        value.serialize(&mut *self.hasher)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.hasher.tag(0xFE);
        Ok(())
    }
}

impl<'a> serde::Serializer for &'a mut FingerprintHasher {
    type Ok = ();
    type Error = FingerprintError;
    type SerializeSeq = FingerprintCompound<'a>;
    type SerializeTuple = FingerprintCompound<'a>;
    type SerializeTupleStruct = FingerprintCompound<'a>;
    type SerializeTupleVariant = FingerprintCompound<'a>;
    type SerializeMap = FingerprintCompound<'a>;
    type SerializeStruct = FingerprintCompound<'a>;
    type SerializeStructVariant = FingerprintCompound<'a>;

    fn serialize_bool(self, v: bool) -> Result<(), Self::Error> {
        self.tag(if v { 0xB1 } else { 0xB0 });
        Ok(())
    }
    fn serialize_i8(self, v: i8) -> Result<(), Self::Error> {
        self.tag(0x11);
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_i16(self, v: i16) -> Result<(), Self::Error> {
        self.tag(0x12);
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_i32(self, v: i32) -> Result<(), Self::Error> {
        self.tag(0x13);
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_i64(self, v: i64) -> Result<(), Self::Error> {
        self.tag(0x14);
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_i128(self, v: i128) -> Result<(), Self::Error> {
        self.tag(0x15);
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_u8(self, v: u8) -> Result<(), Self::Error> {
        self.tag(0x21);
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_u16(self, v: u16) -> Result<(), Self::Error> {
        self.tag(0x22);
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_u32(self, v: u32) -> Result<(), Self::Error> {
        self.tag(0x23);
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_u64(self, v: u64) -> Result<(), Self::Error> {
        self.tag(0x24);
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_u128(self, v: u128) -> Result<(), Self::Error> {
        self.tag(0x25);
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }
    fn serialize_f32(self, v: f32) -> Result<(), Self::Error> {
        self.tag(0x31);
        let bits = if v.is_nan() { f32::NAN.to_bits() } else { v.to_bits() };
        self.write_bytes(&bits.to_le_bytes());
        Ok(())
    }
    fn serialize_f64(self, v: f64) -> Result<(), Self::Error> {
        self.tag(0x32);
        let bits = if v.is_nan() { f64::NAN.to_bits() } else { v.to_bits() };
        self.write_bytes(&bits.to_le_bytes());
        Ok(())
    }
    fn serialize_char(self, v: char) -> Result<(), Self::Error> {
        self.tag(0x41);
        self.write_bytes(&(v as u32).to_le_bytes());
        Ok(())
    }
    fn serialize_str(self, v: &str) -> Result<(), Self::Error> {
        self.write_str(v);
        Ok(())
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<(), Self::Error> {
        self.tag(0x44);
        self.write_len(v.len());
        self.write_bytes(v);
        Ok(())
    }
    fn serialize_none(self) -> Result<(), Self::Error> {
        self.tag(0x50);
        Ok(())
    }
    fn serialize_some<T: ?Sized + serde::Serialize>(
        self,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.tag(0x51);
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<(), Self::Error> {
        self.tag(0x60);
        Ok(())
    }
    fn serialize_unit_struct(self, name: &'static str) -> Result<(), Self::Error> {
        self.tag(0x61);
        self.write_str(name);
        Ok(())
    }
    fn serialize_unit_variant(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
    ) -> Result<(), Self::Error> {
        self.tag(0x62);
        self.write_str(name);
        self.write_bytes(&variant_index.to_le_bytes());
        self.write_str(variant);
        Ok(())
    }
    fn serialize_newtype_struct<T: ?Sized + serde::Serialize>(
        self,
        name: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.tag(0x63);
        self.write_str(name);
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: ?Sized + serde::Serialize>(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.tag(0x64);
        self.write_str(name);
        self.write_bytes(&variant_index.to_le_bytes());
        self.write_str(variant);
        value.serialize(self)
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        self.tag(0x70);
        match len {
            Some(n) => {
                self.tag(1);
                self.write_len(n);
            }
            None => self.tag(0),
        }
        Ok(FingerprintCompound { hasher: self })
    }
    fn serialize_tuple(self, len: usize) -> Result<Self::SerializeTuple, Self::Error> {
        self.tag(0x71);
        self.write_len(len);
        Ok(FingerprintCompound { hasher: self })
    }
    fn serialize_tuple_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        self.tag(0x72);
        self.write_str(name);
        self.write_len(len);
        Ok(FingerprintCompound { hasher: self })
    }
    fn serialize_tuple_variant(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        self.tag(0x73);
        self.write_str(name);
        self.write_bytes(&variant_index.to_le_bytes());
        self.write_str(variant);
        self.write_len(len);
        Ok(FingerprintCompound { hasher: self })
    }
    fn serialize_map(self, len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        self.tag(0x74);
        match len {
            Some(n) => {
                self.tag(1);
                self.write_len(n);
            }
            None => self.tag(0),
        }
        Ok(FingerprintCompound { hasher: self })
    }
    fn serialize_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        self.tag(0x75);
        self.write_str(name);
        self.write_len(len);
        Ok(FingerprintCompound { hasher: self })
    }
    fn serialize_struct_variant(
        self,
        name: &'static str,
        variant_index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        self.tag(0x76);
        self.write_str(name);
        self.write_bytes(&variant_index.to_le_bytes());
        self.write_str(variant);
        self.write_len(len);
        Ok(FingerprintCompound { hasher: self })
    }
    fn is_human_readable(&self) -> bool {
        false
    }
}

fn stable_fingerprint<T: serde::Serialize>(value: &T) -> u128 {
    let mut hasher = FingerprintHasher::new();
    match serde::Serialize::serialize(value, &mut hasher) {
        Ok(()) => hasher.finish(),
        Err(_) => {
            // Every serializer method above returns Ok; keep a distinct
            // fallback so an unexpected failure can never alias a real hash.
            let mut fallback = FingerprintHasher::new();
            fallback.write_str("fingerprint-error");
            fallback.finish()
        }
    }
}

/// Reusable render context created from a [`StudioEngine`].
///
/// The context owns a cheap engine clone (sharing the same GPU/CPU backend
/// instances) and caches loaded profiles, LUTs and the calibrated film
/// pipeline across calls. Passing the same recipe across calls only reuses the
/// cache when every calibration-relevant field matches; grain seeds and other
/// dynamic parameters are applied per call.
pub struct PreparedStudioRender {
    engine: StudioEngine,
    cache: StudioRenderCache,
}

fn run_pipeline_borrowed(
    pipeline: &Pipeline,
    input_linear_rec2020: &ImageBuf,
    backend: &dyn ComputeBackend,
) -> ImageBuf {
    if backend.is_gpu() {
        if let Some(out) = pipeline.process_resident_borrowed(input_linear_rec2020, backend) {
            return out;
        }
    }
    pipeline.process(input_linear_rec2020.clone(), backend)
}

fn run_pipeline_borrowed_prepared(
    pipeline: &Pipeline,
    resident: &mut Option<ResidentChainCache>,
    input_linear_rec2020: &ImageBuf,
    backend: &dyn ComputeBackend,
) -> ImageBuf {
    if backend.is_gpu() {
        let width = input_linear_rec2020.width;
        let height = input_linear_rec2020.height;
        if resident
            .as_ref()
            .is_some_and(|c| c.width != width || c.height != height)
        {
            *resident = None;
        }
        if resident.is_none() {
            if let Some(chain) = pipeline.prepare_resident_chain(width, height) {
                *resident = Some(ResidentChainCache {
                    width,
                    height,
                    chain,
                });
            }
        }
        if let Some(cache) = resident.as_ref() {
            let grain = &pipeline.params.film_render.grain;
            if let Some(out) = cache.chain.render_resident_borrowed(
                input_linear_rec2020,
                backend,
                grain.seed,
                grain.monochrome,
            ) {
                return out;
            }
        }
    }
    run_pipeline_borrowed(pipeline, input_linear_rec2020, backend)
}

impl PreparedStudioRender {
    /// Render one frame using the session cache. `locked_ae_ev` behaves like
    /// [`StudioEngine::render_image_with_locked_ae`]; `None` measures auto
    /// exposure per frame like [`StudioEngine::render_image_cancellable`].
    #[allow(clippy::too_many_arguments)]
    pub fn render_image(
        &mut self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        locked_ae_ev: Option<f32>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<RenderResult>> {
        self.render_image_with_double_exposure(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            None,
            locked_ae_ev,
            cancel,
        )
    }

    /// Render one frame using the session cache and an optional second exposure context.
    #[allow(clippy::too_many_arguments)]
    pub fn render_image_with_double_exposure(
        &mut self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        second_exposure: Option<&DoubleExposureContext<'_>>,
        locked_ae_ev: Option<f32>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<RenderResult>> {
        self.engine.render_image_internal_cached(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            None,
            None,
            second_exposure,
            locked_ae_ev,
            cancel,
            Some(&mut self.cache),
        )
    }

    /// Render one frame using the session cache, optional external depth map,
    /// and optional second exposure context.
    #[allow(clippy::too_many_arguments)]
    pub fn render_image_with_context(
        &mut self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        depth_map: Option<&DepthMapBuf>,
        second_exposure: Option<&DoubleExposureContext<'_>>,
        locked_ae_ev: Option<f32>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<RenderResult>> {
        self.engine.render_image_internal_cached(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            None,
            depth_map,
            second_exposure,
            locked_ae_ev,
            cancel,
            Some(&mut self.cache),
        )
    }

    /// Render a pure color-science film thumbnail on CPU (`ExportBackend::CpuF64`)
    /// for the visual film-selector tile grid, reusing the session profile cache
    /// without touching the GPU device or spatial/stochastic stages.
    pub fn render_film_thumbnail(
        &mut self,
        thumb_linear_rec2020: &ImageBuf,
        film: &ProfileSummary,
        store: &UserStore,
    ) -> Result<ImageBuf> {
        let mut rec = StudioRecipe::default();
        crate::catalog::apply_stock_physical_defaults(&mut rec, film);
        rec.film_active = true;
        rec.force_print_positive = false;
        rec.rotation = crate::recipe::Rotation90::Deg0;
        rec.crop = crate::recipe::CropParams::default();
        rec.runtime.camera.auto_exposure = false;
        rec.runtime.camera.lens_blur_um = 0.0;
        rec.runtime.camera.diffusion_filter.active = false;
        rec.runtime.film_render.grain.active = false;
        rec.runtime.film_render.halation.active = false;
        rec.runtime.enlarger.lens_blur = 0.0;
        rec.runtime.enlarger.diffusion_filter.active = false;
        rec.runtime.scanner.lens_blur = 0.0;
        rec.runtime.scanner.unsharp_mask = [0.0, 0.0];
        rec.preconditioning.softening_sigma = 0.0;
        rec.preconditioning.highlight_headroom = 0.0;
        rec.vintage_bokeh.active = false;
        rec.chromatic_aberration.active = false;
        rec.analog_defects.light_leaks.active = false;
        rec.analog_defects.scratches.active = false;
        rec.analog_video.enabled = false;
        rec.paper_frame.active = false;
        rec.double_exposure.active = false;
        rec.scanner_fx.light_noise_amount = 0.0;
        rec.scanner_fx.shadow_noise_amount = 0.0;
        rec.reference_grade.active = false;
        rec.runtime.settings.rgb_to_raw_method = "mallett2019".to_string();
        rec.runtime.settings.use_enlarger_lut = false;
        rec.runtime.settings.use_scanner_lut = false;

        let res = self
            .render_image(
                thumb_linear_rec2020,
                &rec,
                store,
                None,
                Some(ExportBackend::CpuF64),
                None,
                None,
            )?
            .context("film thumbnail render cancelled unexpectedly")?;
        Ok(res.linear_rec2020)
    }

    /// Enable or disable caching the post-film `ImageBuf` checkpoint so edits
    /// to post-film controls (Reference Grade, Scanner noise, Scratches/Dust,
    /// Analog Video, Paper Frame) skip pre-film & film rendering completely.
    pub fn set_post_film_cache(&mut self, enabled: bool) {
        self.cache.enable_post_film_cache = enabled;
        if !enabled {
            self.cache.post_film = None;
        }
    }

    /// Drop all cached profiles, LUTs, pipelines and stage checkpoints (e.g.
    /// after profile overlay or user LUT files changed on disk).
    pub fn clear_cache(&mut self) {
        let keep_stage = self.cache.enable_post_film_cache;
        self.cache = StudioRenderCache {
            enable_post_film_cache: keep_stage,
            ..StudioRenderCache::default()
        };
    }
}

impl StudioEngine {
    pub fn new(data_dir: impl Into<PathBuf>) -> Result<Self> {
        Self::new_with_gpu_pref(data_dir, spektrafilm_gpu::GpuBackendPreference::Auto)
    }

    pub fn new_with_gpu_pref(
        data_dir: impl Into<PathBuf>,
        pref: spektrafilm_gpu::GpuBackendPreference,
    ) -> Result<Self> {
        let data_dir = data_dir.into();
        if !data_dir.join("profiles").is_dir() {
            bail!(
                "Spektrafilm data directory missing 'profiles' folder: {}",
                data_dir.display()
            );
        }
        let cpu_backend: Arc<dyn ComputeBackend> = Arc::new(CpuBackend);
        let selected = spektrafilm_gpu::select_backend_with_preference(pref);
        let gpu_backend: Option<Arc<dyn ComputeBackend>> = if selected.name().contains("cpu") {
            None
        } else {
            Some(Arc::from(selected))
        };
        Ok(Self {
            data_dir,
            gpu_backend,
            cpu_backend,
        })
    }

    pub fn active_adapter_summary(&self) -> String {
        self.gpu_backend
            .as_ref()
            .map(|g| g.adapter_summary().to_string())
            .unwrap_or_else(|| self.cpu_backend.adapter_summary().to_string())
    }

    /// Construct a CPU-only engine without probing/initializing a GPU (`wgpu`) adapter.
    /// Ideal for `spektrafilm-f64` reference exports so the subprocess never contends with the
    /// GUI's active Vulkan/DX12 device.
    pub fn new_cpu_only(data_dir: impl Into<PathBuf>) -> Result<Self> {
        let data_dir = data_dir.into();
        if !data_dir.join("profiles").is_dir() {
            bail!(
                "Spektrafilm data directory missing 'profiles' folder: {}",
                data_dir.display()
            );
        }
        let cpu_backend: Arc<dyn ComputeBackend> = Arc::new(CpuBackend);
        Ok(Self {
            data_dir,
            gpu_backend: None,
            cpu_backend,
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn has_gpu(&self) -> bool {
        self.gpu_backend.is_some()
    }

    pub fn select_backend(&self, requested: ExportBackend) -> Arc<dyn ComputeBackend> {
        match requested {
            ExportBackend::GpuF32 => self
                .gpu_backend
                .clone()
                .unwrap_or_else(|| self.cpu_backend.clone()),
            ExportBackend::CpuF64 => self.cpu_backend.clone(),
        }
    }

    /// Create a reusable render context that caches parsed profiles, LUTs and
    /// the calibrated core film pipeline across repeated frames.
    pub fn prepare_render(&self) -> PreparedStudioRender {
        PreparedStudioRender {
            engine: self.clone(),
            cache: StudioRenderCache::default(),
        }
    }

    /// Create a reusable render context with the post-film stage checkpoint
    /// cache enabled for interactive photo and paused video frame tuning.
    pub fn prepare_render_with_stage_cache(&self) -> PreparedStudioRender {
        let mut prepared = self.prepare_render();
        prepared.set_post_film_cache(true);
        prepared
    }

    /// List all bundled film profiles (negative, positive, B&W) sorted alphabetically.
    pub fn list_film_profiles(&self) -> Result<Vec<String>> {
        Ok(self
            .list_film_profile_summaries(None)?
            .into_iter()
            .map(|s| s.id)
            .collect())
    }

    /// List all bundled print paper profiles sorted alphabetically.
    pub fn list_print_profiles(&self) -> Result<Vec<String>> {
        Ok(self
            .list_print_profile_summaries(None)?
            .into_iter()
            .map(|s| s.id)
            .collect())
    }

    /// Rich film profile catalog merging bundled `data/profiles/` with optional user overlay updates.
    pub fn list_film_profile_summaries(
        &self,
        overlay_dir: Option<&Path>,
    ) -> Result<Vec<ProfileSummary>> {
        self.list_profile_summaries_by_kind(true, overlay_dir)
    }

    /// Rich print paper & cinema print film catalog merging bundled + overlay profiles.
    pub fn list_print_profile_summaries(
        &self,
        overlay_dir: Option<&Path>,
    ) -> Result<Vec<ProfileSummary>> {
        self.list_profile_summaries_by_kind(false, overlay_dir)
    }

    fn list_profile_summaries_by_kind(
        &self,
        want_film: bool,
        overlay_dir: Option<&Path>,
    ) -> Result<Vec<ProfileSummary>> {
        let mut by_id: BTreeMap<String, ProfileSummary> = BTreeMap::new();

        // 1. Bundled profiles first
        let bundled = self.data_dir.join("profiles");
        Self::scan_profiles_dir(&bundled, want_film, false, &mut by_id)?;

        // 2. Overlay profiles override or extend bundled catalog
        if let Some(ov) = overlay_dir {
            let ov_profiles = ov.join("profiles");
            if ov_profiles.is_dir() {
                Self::scan_profiles_dir(&ov_profiles, want_film, true, &mut by_id)?;
            }
        }

        let mut list: Vec<ProfileSummary> = by_id.into_values().collect();
        list.sort_by(|a, b| {
            a.display_name
                .to_lowercase()
                .cmp(&b.display_name.to_lowercase())
        });
        Ok(list)
    }

    fn scan_profiles_dir(
        dir: &Path,
        want_film: bool,
        is_user_override: bool,
        out: &mut BTreeMap<String, ProfileSummary>,
    ) -> Result<()> {
        if !dir.is_dir() {
            return Ok(());
        }
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(prof) = profile::load_profile(&path) else {
                continue;
            };
            let is_paper = prof.info.support.eq_ignore_ascii_case("paper")
                || prof.info.stage.eq_ignore_ascii_case("printing");
            if (want_film && !is_paper) || (!want_film && is_paper) {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    let summary =
                        ProfileSummary::from_profile(stem.to_string(), &prof, is_user_override);
                    out.insert(stem.to_string(), summary);
                }
            }
        }
        Ok(())
    }

    /// Load a profile by stem name, preferring `overlay_dir/profiles/<name>.json` if present.
    pub fn load_profile_with_overlay(
        &self,
        name: &str,
        overlay_dir: Option<&Path>,
    ) -> Result<profile::Profile> {
        if let Some(ov) = overlay_dir {
            let candidate = ov.join("profiles").join(format!("{name}.json"));
            if candidate.is_file() {
                return profile::load_profile(&candidate).map_err(|e| {
                    anyhow::anyhow!(
                        "failed to load overlay profile '{}': {e}",
                        candidate.display()
                    )
                });
            }
        }
        profile::load_profile_by_name(&self.data_dir, name)
            .map_err(|e| anyhow::anyhow!("failed to load profile '{name}': {e}"))
    }

    fn load_profile_with_overlay_cached(
        &self,
        cache: Option<&mut StudioRenderCache>,
        name: &str,
        overlay_dir: Option<&Path>,
    ) -> Result<Arc<profile::Profile>> {
        if let Some(cache) = cache {
            let key = (name.to_string(), overlay_dir.map(Path::to_path_buf));
            if let Some(profile) = cache.profiles.get(&key) {
                return Ok(profile.clone());
            }
            let profile = Arc::new(self.load_profile_with_overlay(name, overlay_dir)?);
            cache.profiles.insert(key, profile.clone());
            Ok(profile)
        } else {
            Ok(Arc::new(self.load_profile_with_overlay(name, overlay_dir)?))
        }
    }

    /// Render an in-memory linear `ITU-R BT.2020` image through the active workflow mode.
    /// When `max_dim` is `None`, output dimensions are guaranteed to equal input dimensions (100% original resolution).
    pub fn render_image(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
    ) -> Result<RenderResult> {
        self.render_image_with_context(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            None,
            None,
        )
    }

    /// Backwards-compatible tile-origin wrapper delegating to `render_image_with_context`.
    #[allow(clippy::too_many_arguments)]
    pub fn render_image_with_origin(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        origin_x: u32,
        origin_y: u32,
    ) -> Result<RenderResult> {
        let coord = FullFrameCoord {
            full_width: input_linear_rec2020.width + origin_x,
            full_height: input_linear_rec2020.height + origin_y,
            origin_x,
            origin_y,
        };
        self.render_image_with_context(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            Some(coord),
            None,
        )
    }

    /// Full-context render supporting global `FullFrameCoord` (for seamless tiled exports) and
    /// an optional per-photo external `DepthMapBuf` for Vintage Bokeh & LoCA.
    #[allow(clippy::too_many_arguments)]
    pub fn render_image_with_context(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        coord: Option<FullFrameCoord>,
        depth_map: Option<&DepthMapBuf>,
    ) -> Result<RenderResult> {
        self.render_image_with_double_exposure(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            coord,
            depth_map,
            None,
        )
    }

    /// Full-context render additionally supporting a physically simulated second exposure.
    #[allow(clippy::too_many_arguments)]
    pub fn render_image_with_double_exposure(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        coord: Option<FullFrameCoord>,
        depth_map: Option<&DepthMapBuf>,
        second_exposure: Option<&DoubleExposureContext<'_>>,
    ) -> Result<RenderResult> {
        self.render_image_internal(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            coord,
            depth_map,
            second_exposure,
            None,
            None,
        )?
        .ok_or_else(|| anyhow::anyhow!("render unexpectedly cancelled"))
    }

    /// Cancellable render for interactive GUI previews: returns `Ok(None)` immediately when `cancel`
    /// is raised by a newer user interaction so stale bokeh renders never pile up.
    #[allow(clippy::too_many_arguments)]
    pub fn render_image_cancellable(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        coord: Option<FullFrameCoord>,
        depth_map: Option<&DepthMapBuf>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<RenderResult>> {
        self.render_image_cancellable_with_double_exposure(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            coord,
            depth_map,
            None,
            cancel,
        )
    }

    /// Render with a caller-supplied, clip-locked auto-exposure EV.
    ///
    /// The supplied EV is applied by the engine as a direct linear `2^EV` scale
    /// on the preconditioned scene before pre-film effects, with auto-exposure
    /// disabled for this render. `camera.exposure_compensation_ev` is left
    /// untouched because print-exposure compensation would otherwise neutralize
    /// part of the locked lift. Ignored for non-film workflows (same guard as
    /// the engine's internal AE hoist).
    #[allow(clippy::too_many_arguments)]
    pub fn render_image_with_locked_ae(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        locked_ae_ev: f32,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<RenderResult>> {
        self.render_image_internal(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            None,
            None,
            None,
            Some(locked_ae_ev),
            cancel,
        )
    }

    /// Cancellable render additionally supporting a physically simulated second exposure.
    #[allow(clippy::too_many_arguments)]
    pub fn render_image_cancellable_with_double_exposure(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        coord: Option<FullFrameCoord>,
        depth_map: Option<&DepthMapBuf>,
        second_exposure: Option<&DoubleExposureContext<'_>>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<RenderResult>> {
        self.render_image_internal(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            coord,
            depth_map,
            second_exposure,
            None,
            cancel,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_image_internal(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        coord: Option<FullFrameCoord>,
        depth_map: Option<&DepthMapBuf>,
        second_exposure: Option<&DoubleExposureContext<'_>>,
        precomputed_ae_ev: Option<f32>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Option<RenderResult>> {
        self.render_image_internal_cached(
            input_linear_rec2020,
            recipe,
            store,
            max_dim,
            force_backend,
            coord,
            depth_map,
            second_exposure,
            precomputed_ae_ev,
            cancel,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_image_internal_cached(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        coord: Option<FullFrameCoord>,
        depth_map: Option<&DepthMapBuf>,
        second_exposure: Option<&DoubleExposureContext<'_>>,
        precomputed_ae_ev: Option<f32>,
        cancel: Option<&AtomicBool>,
        mut cache: Option<&mut StudioRenderCache>,
    ) -> Result<Option<RenderResult>> {
        recipe.validate()?;
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(None);
        }
        let start = Instant::now();
        let backend_choice = force_backend.unwrap_or(recipe.export.backend);
        let backend = self.select_backend(backend_choice);
        let backend_name = if backend.name().contains("cpu") {
            if cfg!(feature = "precision-f64") {
                "cpu-f64".to_string()
            } else {
                "cpu-f32".to_string()
            }
        } else {
            backend.name().to_string()
        };

        if recipe.is_pure_passthrough() {
            let working = match max_dim {
                Some(m) if m > 0 => resize_max_dim(input_linear_rec2020, m),
                _ => input_linear_rec2020.clone(),
            };
            return Ok(Some(RenderResult {
                linear_rec2020: working,
                elapsed_ms: start.elapsed().as_millis() as u64,
                backend_used: "original".to_string(),
            }));
        }

        let overlay_dir = store.spektrafilm_overlay_dir();
        let overlay_opt = overlay_dir.is_dir().then_some(overlay_dir.as_path());
        let resolved_lut_path: Option<PathBuf> = match (&recipe.mode, &recipe.lut.lut_id) {
            (WorkflowMode::Spektrafilm, _) => None,
            (_, Some(lut_id)) => Some(store.resolve_lut(lut_id)?),
            (_, None) => None,
        };

        let checkpoint_key = if coord.is_none()
            && cache.as_ref().is_some_and(|c| c.enable_post_film_cache)
        {
            Some(PostFilmCheckpointKey {
                input_sig: BufSignature::from_image(input_linear_rec2020),
                max_dim,
                backend_name: backend_name.clone(),
                precomputed_ae_ev_bits: precomputed_ae_ev.map(f32_key_bits),
                overlay_dir: overlay_opt.map(Path::to_path_buf),
                resolved_lut_path: resolved_lut_path.clone(),
                depth_map_sig: depth_map.map(BufSignature::from_depth),
                second_exposure_sig: second_exposure.map(|de| {
                    (
                        BufSignature::from_image(de.second_exposure),
                        de.precomputed_exp1_ae_ev.map(f32_key_bits),
                        de.precomputed_exp2_ae_ev.map(f32_key_bits),
                    )
                }),
                pre_and_film_fingerprint: post_film_recipe_fingerprint(recipe),
            })
        } else {
            None
        };

        let cached_hit = match (cache.as_deref(), checkpoint_key.as_ref()) {
            (Some(c), Some(key)) => c
                .post_film
                .as_ref()
                .filter(|entry| entry.key == *key)
                .map(|entry| (entry.image.clone(), entry.eff_coord, entry.backend_name.clone())),
            _ => None,
        };

        let (mut result_img, eff_coord, final_backend_name) = if let Some((img, eff_coord, bname)) =
            cached_hit
        {
            (img, eff_coord, bname)
        } else {
            // Stage 0: Non-destructive right-angle rotation + pre-film crop + optional working downscale
            let rot_active_full = coord.is_none() && !recipe.rotation.is_identity();
            let crop_active_full = coord.is_none() && recipe.crop.is_active();
            let rotated_depth_storage = if rot_active_full {
                depth_map.map(|dm| crop::rotate_depth_map(dm, recipe.rotation))
            } else {
                None
            };
            let post_rot_depth = rotated_depth_storage.as_ref().or(depth_map);
            let cropped_depth_storage = if crop_active_full {
                post_rot_depth.map(|dm| crop::crop_depth_map(dm, &recipe.crop))
            } else {
                None
            };
            let active_depth_map = cropped_depth_storage.as_ref().or(post_rot_depth);

            let mut working = if rot_active_full || crop_active_full {
                let rotated = if rot_active_full {
                    Some(crop::rotate_image(input_linear_rec2020, recipe.rotation))
                } else {
                    None
                };
                let after_rot = rotated.as_ref().unwrap_or(input_linear_rec2020);
                let cropped = if crop_active_full {
                    Some(crop::apply_crop(after_rot, &recipe.crop))
                } else {
                    None
                };
                let after_crop = cropped.as_ref().unwrap_or(after_rot);
                match max_dim {
                    Some(m) if m > 0 && after_crop.width.max(after_crop.height) > m => {
                        resize_max_dim(after_crop, m)
                    }
                    _ => cropped.or(rotated).unwrap_or_else(|| input_linear_rec2020.clone()),
                }
            } else {
                match max_dim {
                    Some(m) if m > 0 => resize_max_dim(input_linear_rec2020, m),
                    _ => input_linear_rec2020.clone(),
                }
            };
            let eff_coord =
                coord.unwrap_or_else(|| FullFrameCoord::full(working.width, working.height));

            // 1. Digital/AI pre-conditioning (softening + highlight headroom) in-place.
            apply_preconditioning_in_place(&mut working, &recipe.preconditioning);
            let mut conditioned = working;

            // Hoist physical camera auto-exposure BEFORE pre-film Light Leaks / Bokeh / CA by scaling
            // linear scene pixels directly by 2^ae_ev (matching `filming.rs`) WITHOUT touching
            // `exposure_compensation_ev`, which `enlarger.print_exposure_compensation` would otherwise
            // invert and cancel out! Skip AE completely when no film emulation is active.
            let mut effective_recipe = recipe.clone();
            let film_stage_active = effective_recipe.film_active
                && effective_recipe.mode != WorkflowMode::LutPlusAnalogOptics;
            let has_pre_film_fx = effective_recipe.vintage_bokeh.active
                || effective_recipe.chromatic_aberration.active
                || effective_recipe.analog_defects.light_leaks.active;
            let de_params = effective_recipe.double_exposure.sanitized();
            let de_active = de_params.active && second_exposure.is_some();

            let hoisted_ae_ev = if !film_stage_active || de_active {
                effective_recipe.runtime.camera.auto_exposure = false;
                None
            } else if let Some(ev) = precomputed_ae_ev {
                effective_recipe.runtime.camera.auto_exposure = false;
                Some(ev)
            } else if effective_recipe.runtime.camera.auto_exposure && has_pre_film_fx {
                let rgb_to_xyz =
                    spektrafilm_core::stages::filming::input_colorspace_to_xyz("ITU-R BT.2020");
                let ae_ev = spektrafilm_core::stages::filming::measure_autoexposure_ev(
                    &conditioned,
                    &rgb_to_xyz,
                    &effective_recipe.runtime.camera.auto_exposure_method,
                );
                effective_recipe.runtime.camera.auto_exposure = false;
                Some(ae_ev)
            } else {
                None
            };
            if let Some(ae_ev) = hoisted_ae_ev {
                if ae_ev.is_finite() && ae_ev.abs() > 1e-6 {
                    let scale = 2.0_f64.powf(ae_ev as f64);
                    conditioned.data.par_iter_mut().for_each(|v| {
                        let s = to_f64(*v);
                        *v = from_f64(if s.is_finite() {
                            (s * scale).max(0.0)
                        } else {
                            0.0
                        });
                    });
                }
            }
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Ok(None);
            }

            // 2. Pre-film Vintage & Swirly Bokeh (linear BT.2020) — zero-clone when inactive
            let bokeh_effective = effective_recipe.vintage_bokeh.active
                && (effective_recipe.vintage_bokeh.blur_strength > 1e-5
                    || effective_recipe.vintage_bokeh.optical_vignette > 1e-5);
            let after_bokeh = if bokeh_effective {
                let Some(out) = vintage_bokeh::apply_vintage_bokeh_cancellable(
                    &conditioned,
                    &effective_recipe.vintage_bokeh,
                    active_depth_map,
                    eff_coord,
                    cancel,
                ) else {
                    return Ok(None);
                };
                out
            } else {
                conditioned
            };

            // 3. Pre-film Spectral Lateral + Longitudinal CA + Creative Vignette/Soft-Focus
            //    On GPU backends, fuse 7-tap lateral CA + off-center Creative Vignette into one WGSL dispatch.
            let ca_lat_active = effective_recipe.chromatic_aberration.active
                && effective_recipe.chromatic_aberration.lateral_strength > 1e-5;
            let ca_ax_active = effective_recipe.chromatic_aberration.active
                && effective_recipe.chromatic_aberration.axial_strength > 1e-5;
            let vig_amount = if effective_recipe.creative_optics.vignette_amount.is_finite() {
                effective_recipe.creative_optics.vignette_amount.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let vig_active = effective_recipe.creative_optics.active && vig_amount.abs() > 1e-3;

            let gpu_fused = if backend.is_gpu() && (ca_lat_active || vig_active) {
                let p = build_pre_film_spatial_gpu_params(
                    after_bokeh.width,
                    after_bokeh.height,
                    eff_coord,
                    &effective_recipe.chromatic_aberration,
                    &effective_recipe.creative_optics,
                    ca_lat_active,
                    vig_active,
                );
                backend.try_pre_film_spatial(&after_bokeh, &p)
            } else {
                None
            };

            let mut pre_film_exp1 = if let Some(fused) = gpu_fused {
                let mut img = if ca_ax_active {
                    let mut ax_only = effective_recipe.chromatic_aberration.clone();
                    ax_only.lateral_strength = 0.0;
                    chromatic_aberration::apply_chromatic_aberration(
                        &fused,
                        &ax_only,
                        &effective_recipe.vintage_bokeh,
                        active_depth_map,
                        eff_coord,
                    )
                } else {
                    fused
                };
                if effective_recipe.creative_optics.active
                    && (effective_recipe.creative_optics.soft_focus_amount > 1e-3
                        || effective_recipe.creative_optics.blur_vignette_amount > 1e-3)
                {
                    let mut blur_only = effective_recipe.creative_optics.clone();
                    blur_only.vignette_amount = 0.0;
                    analog_defects::apply_creative_optics_in_place(&mut img, &blur_only, eff_coord);
                }
                img
            } else {
                let mut img = if ca_lat_active || ca_ax_active {
                    chromatic_aberration::apply_chromatic_aberration(
                        &after_bokeh,
                        &effective_recipe.chromatic_aberration,
                        &effective_recipe.vintage_bokeh,
                        active_depth_map,
                        eff_coord,
                    )
                } else {
                    after_bokeh
                };
                analog_defects::apply_creative_optics_in_place(
                    &mut img,
                    &effective_recipe.creative_optics,
                    eff_coord,
                );
                img
            };
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Ok(None);
            }

            // 4. Pre-film Spectral Camera Light Leaks (in-place, zero-clone when inactive)
            analog_defects::apply_light_leaks_in_place(
                &mut pre_film_exp1,
                &effective_recipe.analog_defects.light_leaks,
                eff_coord,
            );

            // Prepare optional physically aligned Exposure 2 (and auto-balance EV metering when enabled)
            let de_prepared: Option<(ImageBuf, ImageBuf)> =
                if let (true, Some(de_ctx)) = (de_active, second_exposure) {
                    let aligned_exp2 = double_exposure::sample_aligned_exposure2(
                        de_ctx.second_exposure,
                        eff_coord,
                        pre_film_exp1.width,
                        pre_film_exp1.height,
                        &de_params,
                    );
                    let rgb_to_xyz =
                        spektrafilm_core::stages::filming::input_colorspace_to_xyz("ITU-R BT.2020");
                    let raw_ae1 = if de_params.auto_balance_ev {
                        de_ctx.precomputed_exp1_ae_ev.unwrap_or_else(|| {
                            spektrafilm_core::stages::filming::measure_autoexposure_ev(
                                &pre_film_exp1,
                                &rgb_to_xyz,
                                &effective_recipe.runtime.camera.auto_exposure_method,
                            )
                        })
                    } else {
                        0.0
                    };
                    let raw_ae2 = if de_params.auto_balance_ev {
                        de_ctx.precomputed_exp2_ae_ev.unwrap_or_else(|| {
                            spektrafilm_core::stages::filming::measure_autoexposure_ev(
                                &aligned_exp2,
                                &rgb_to_xyz,
                                &effective_recipe.runtime.camera.auto_exposure_method,
                            )
                        })
                    } else {
                        0.0
                    };

                    let (src1, ae1, src2, ae2) = if de_params.swap_exposures {
                        (&aligned_exp2, raw_ae2, &pre_film_exp1, raw_ae1)
                    } else {
                        (&pre_film_exp1, raw_ae1, &aligned_exp2, raw_ae2)
                    };

                    let p1 = double_exposure::prepare_single_exposure(
                        src1,
                        ae1,
                        de_params.exp1_ev,
                        de_params.sdr_highlight_expand,
                        de_params.exp1_filter,
                        de_params.exp1_filter_strength,
                        de_params.filter_factor_comp,
                        0.0,
                        eff_coord.full_long(),
                    );
                    let p2 = double_exposure::prepare_single_exposure(
                        src2,
                        ae2,
                        de_params.exp2_ev,
                        de_params.sdr_highlight_expand,
                        de_params.exp2_filter,
                        de_params.exp2_filter_strength,
                        de_params.filter_factor_comp,
                        de_params.redscale_exp2,
                        eff_coord.full_long(),
                    );

                    // Prevent Spektrafilm's internal auto-exposure from undoing deliberate EV ratios
                    effective_recipe.runtime.camera.auto_exposure = false;
                    Some((p1, p2))
                } else {
                    None
                };

            let pre_film_ready = match (&de_prepared, de_params.mode) {
                (Some((p1, p2)), DoubleExposureMode::InCameraEmulsion) => {
                    double_exposure::combine_in_camera_exposures(
                        p1,
                        p2,
                        eff_coord,
                        &de_params,
                        !film_stage_active,
                    )
                }
                _ => pre_film_exp1,
            };

            let loaded_lut: Option<Arc<Lut3D>> = if let Some(path) = resolved_lut_path {
                if let Some(cache) = cache.as_deref_mut() {
                    if let Some(lut) = cache.luts.get(&path) {
                        Some(lut.clone())
                    } else {
                        let lut = Arc::new(Lut3D::from_file(&path)?);
                        cache.luts.insert(path, lut.clone());
                        Some(lut)
                    }
                } else {
                    Some(Arc::new(Lut3D::from_file(&path)?))
                }
            } else {
                None
            };

            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Ok(None);
            }

            // Helper for Modus B (Negative Sandwich) & Modus C (Paper Split-Print)
            let darkroom_double_mode = de_prepared.is_some()
                && matches!(
                    de_params.mode,
                    DoubleExposureMode::NegativeSandwich | DoubleExposureMode::PaperSplitPrint
                );

            // 5. Core workflow branch
            let out_img = match effective_recipe.mode {
                WorkflowMode::Spektrafilm => {
                    if darkroom_double_mode {
                        let (p1, p2) = de_prepared.as_ref().unwrap();
                        self.run_darkroom_double_exposure(
                            p1,
                            p2,
                            &effective_recipe,
                            &de_params,
                            eff_coord,
                            overlay_opt,
                            &*backend,
                        )?
                    } else if effective_recipe.film_active {
                        self.run_spektrafilm_core(
                            &pre_film_ready,
                            &effective_recipe,
                            overlay_opt,
                            &*backend,
                            cache.as_deref_mut(),
                        )?
                    } else {
                        pre_film_ready
                    }
                }
                WorkflowMode::SpektrafilmPlusLut => {
                    let mut img = pre_film_ready;
                    if let Some(ref lut) = loaded_lut {
                        if effective_recipe.lut.placement == LutPlacement::PreFilm
                            && !darkroom_double_mode
                        {
                            apply_lut_to_linear_rec2020_in_place(
                                &mut img,
                                lut,
                                effective_recipe.lut.input_space,
                                effective_recipe.lut.strength,
                            );
                        }
                    }
                    if darkroom_double_mode {
                        let (p1, p2) = de_prepared.as_ref().unwrap();
                        let (lut_p1, lut_p2) = if let Some(ref lut) = loaded_lut {
                            if effective_recipe.lut.placement == LutPlacement::PreFilm {
                                (
                                    apply_lut_to_linear_rec2020(
                                        p1,
                                        lut,
                                        effective_recipe.lut.input_space,
                                        effective_recipe.lut.strength,
                                    ),
                                    apply_lut_to_linear_rec2020(
                                        p2,
                                        lut,
                                        effective_recipe.lut.input_space,
                                        effective_recipe.lut.strength,
                                    ),
                                )
                            } else {
                                (p1.clone(), p2.clone())
                            }
                        } else {
                            (p1.clone(), p2.clone())
                        };
                        img = self.run_darkroom_double_exposure(
                            &lut_p1,
                            &lut_p2,
                            &effective_recipe,
                            &de_params,
                            eff_coord,
                            overlay_opt,
                            &*backend,
                        )?;
                    } else if effective_recipe.film_active {
                        img = self.run_spektrafilm_core(
                            &img,
                            &effective_recipe,
                            overlay_opt,
                            &*backend,
                            cache.as_deref_mut(),
                        )?;
                    }
                    if let Some(ref lut) = loaded_lut {
                        if effective_recipe.lut.placement == LutPlacement::PostFilm {
                            apply_lut_to_linear_rec2020_in_place(
                                &mut img,
                                lut,
                                effective_recipe.lut.input_space,
                                effective_recipe.lut.strength,
                            );
                        }
                    }
                    img
                }
                WorkflowMode::LutPlusAnalogOptics => mode3::render_lut_plus_analog_optics(
                    &pre_film_ready,
                    &effective_recipe,
                    loaded_lut.as_deref(),
                    &*backend,
                ),
            };

            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Ok(None);
            }

            if let (Some(cache), Some(key)) = (cache.as_deref_mut(), checkpoint_key) {
                cache.post_film = Some(CachedPostFilm {
                    key,
                    image: out_img.clone(),
                    eff_coord,
                    backend_name: backend_name.clone(),
                });
            }

            (out_img, eff_coord, backend_name)
        };

        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Ok(None);
        }

        // Always resolve film traits AFTER the post-film checkpoint so toggling a
        // monochrome `reference_grade` immediately updates Stage 7 scratch purity.
        let (film_is_positive, film_is_bw) =
            self.resolve_film_traits_cached(recipe, overlay_opt, cache.as_deref_mut());

        // 5b. Pointwise OKLab residual reference color grade (in-place)
        reference_match::apply_reference_grade_in_place(&mut result_img, &recipe.reference_grade);

        // 5c. Pointwise darkroom chemical toning / split-toning (in-place)
        analog_defects::apply_darkroom_toning_in_place(&mut result_img, &recipe.darkroom_toning);

        // 6. Post-scan photonic scanner light noise & shadow read noise (in-place)
        scanner_fx::apply_scanner_light_noise_in_place(
            &mut result_img,
            &recipe.scanner_fx,
            eff_coord.origin_x,
            eff_coord.origin_y,
        );

        // 7. Post-film procedural emulsion scratches, dust specks & lint/hair fibers (in-place)
        analog_defects::apply_scratches_and_dust_in_place(
            &mut result_img,
            &recipe.analog_defects.scratches,
            film_is_positive,
            film_is_bw,
            eff_coord,
        );

        // 7a. Post-film physical textures & environmental aging (B&W-safe, seam-free via FullFrameCoord)
        analog_defects::apply_analog_textures_in_place(
            &mut result_img,
            &recipe.analog_defects.textures,
            eff_coord,
            film_is_bw,
        );

        // 7b. Whole-frame analog electronic video (VHS-Phys / ntsc-rs + CRT).
        //     Applied ONLY on full-frame renders; tiled export applies it once post-stitch.
        if coord.is_none() && recipe.analog_video.is_active() {
            result_img = crate::analog_video::apply_analog_video_frame(
                &result_img,
                &recipe.analog_video,
                0,
            );
        }

        // 8. Final physical photo-paper frame/border (ONLY on full-frame renders; tiled export
        //    applies the frame once after stitching all full-resolution tiles!).
        if coord.is_none() && recipe.paper_frame.active {
            let paper_base =
                self.resolve_paper_base_rec2020_cached(recipe, overlay_opt, cache.as_deref_mut());
            result_img = paper_frame::apply_paper_frame(&result_img, &recipe.paper_frame, paper_base);
        }

        Ok(Some(RenderResult {
            linear_rec2020: result_img,
            elapsed_ms: start.elapsed().as_millis() as u64,
            backend_used: final_backend_name,
        }))
    }

    /// Resolve `(film_is_positive, film_is_bw)` for the active recipe (accounting for both
    /// B&W film stocks and monochrome OKLab reference grades).
    pub fn resolve_film_traits(
        &self,
        recipe: &StudioRecipe,
        overlay_dir: Option<&Path>,
    ) -> (bool, bool) {
        self.resolve_film_traits_cached(recipe, overlay_dir, None)
    }

    fn resolve_film_traits_cached(
        &self,
        recipe: &StudioRecipe,
        overlay_dir: Option<&Path>,
        cache: Option<&mut StudioRenderCache>,
    ) -> (bool, bool) {
        let film_stage_active =
            recipe.film_active && recipe.mode != WorkflowMode::LutPlusAnalogOptics;
        let (is_positive, mut is_bw) = if !film_stage_active {
            (false, false)
        } else if let Ok(f) =
            self.load_profile_with_overlay_cached(cache, &recipe.film_profile, overlay_dir)
        {
            (f.is_positive(), f.is_bw())
        } else {
            (false, false)
        };
        if recipe.reference_grade.is_monochrome() {
            is_bw = true;
        }
        (is_positive, is_bw)
    }

    /// Resolve the physical unexposed paper-white reflectance (linear BT.2020) from the active
    /// print paper profile (`recipe.print_profile` or film's `target_print` or default lab paper).
    pub fn resolve_paper_base_rec2020(
        &self,
        recipe: &StudioRecipe,
        overlay_dir: Option<&Path>,
    ) -> Option<[f64; 3]> {
        self.resolve_paper_base_rec2020_cached(recipe, overlay_dir, None)
    }

    fn resolve_paper_base_rec2020_cached(
        &self,
        recipe: &StudioRecipe,
        overlay_dir: Option<&Path>,
        mut cache: Option<&mut StudioRenderCache>,
    ) -> Option<[f64; 3]> {
        let paper_id = if let Some(ref explicit) = recipe.print_profile {
            explicit.clone()
        } else if let Ok(film) = self.load_profile_with_overlay_cached(
            cache.as_deref_mut(),
            &recipe.film_profile,
            overlay_dir,
        ) {
            if let Some(ref target) = film.info.target_print {
                target.clone()
            } else if film.is_bw() {
                "ilford_mgrc_deluxe_grade2".to_string()
            } else {
                "kodak_portra_endura".to_string()
            }
        } else {
            "kodak_portra_endura".to_string()
        };
        let prof = self
            .load_profile_with_overlay_cached(cache, &paper_id, overlay_dir)
            .ok()?;
        Some(paper_frame::compute_paper_base_rec2020(&prof))
    }

    /// Load an input file, render through `recipe`, and save with ICC profile (non-destructive by default).
    #[allow(clippy::too_many_arguments)]
    pub fn render_file_to_file(
        &self,
        input: &Path,
        output: &Path,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        overwrite: bool,
    ) -> Result<RenderSummary> {
        self.render_file_to_file_with_depth(
            input,
            output,
            recipe,
            store,
            max_dim,
            force_backend,
            overwrite,
            None,
        )
    }

    /// Load an input file, render through `recipe` with an optional external `DepthMapBuf`, and save with ICC.
    #[allow(clippy::too_many_arguments)]
    pub fn render_file_to_file_with_depth(
        &self,
        input: &Path,
        output: &Path,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        overwrite: bool,
        depth_map: Option<&DepthMapBuf>,
    ) -> Result<RenderSummary> {
        self.render_file_to_file_with_context(
            input,
            output,
            recipe,
            store,
            max_dim,
            force_backend,
            overwrite,
            depth_map,
            None,
        )
    }

    /// Load an input file, render through `recipe` with optional external `DepthMapBuf` and/or
    /// second-exposure image path, and save with ICC profile.
    #[allow(clippy::too_many_arguments)]
    pub fn render_file_to_file_with_context(
        &self,
        input: &Path,
        output: &Path,
        recipe: &StudioRecipe,
        store: &UserStore,
        max_dim: Option<u32>,
        force_backend: Option<ExportBackend>,
        overwrite: bool,
        depth_map: Option<&DepthMapBuf>,
        second_exposure_path: Option<&Path>,
    ) -> Result<RenderSummary> {
        guard_non_destructive(input, output, overwrite)?;
        let fallback_space = recipe
            .input_color_space_override
            .unwrap_or(recipe.export.output_color_space);
        let loaded = load_image(input, fallback_space)?;
        let second_loaded = match second_exposure_path {
            Some(p) if recipe.double_exposure.active => Some(load_image(p, fallback_space)?),
            _ => None,
        };
        let second_buf = second_loaded.as_ref().map(|l| &l.linear_rec2020);
        let long_dim = loaded
            .linear_rec2020
            .width
            .max(loaded.linear_rec2020.height);
        let rendered = if max_dim.is_none() && long_dim > 2560 {
            crate::tiled::render_image_tiled_with_context(
                self,
                &loaded.linear_rec2020,
                recipe,
                store,
                2048,
                64,
                force_backend,
                depth_map,
                second_buf,
                None,
                None,
            )?
        } else {
            let de_ctx = second_buf.map(DoubleExposureContext::new);
            self.render_image_with_double_exposure(
                &loaded.linear_rec2020,
                recipe,
                store,
                max_dim,
                force_backend,
                None,
                depth_map,
                de_ctx.as_ref(),
            )?
        };

        save_image(
            output,
            &rendered.linear_rec2020,
            &recipe.export,
            &self.data_dir,
            Some(&loaded.metadata),
        )?;

        Ok(RenderSummary {
            input_path: input.display().to_string(),
            output_path: output.display().to_string(),
            input_width: loaded.metadata.original_width,
            input_height: loaded.metadata.original_height,
            output_width: rendered.linear_rec2020.width,
            output_height: rendered.linear_rec2020.height,
            color_space: recipe.export.output_color_space,
            backend_used: rendered.backend_used,
            elapsed_ms: rendered.elapsed_ms,
        })
    }

    /// Bake the color transform of `recipe` into a Lumix S9 / LUMIX Lab-compatible 3D `.cube` LUT.
    #[allow(clippy::too_many_arguments)]
    pub fn bake_universal_lut(
        &self,
        recipe: &StudioRecipe,
        store: &UserStore,
        input_space: LutColorSpace,
        output_space: WorkingColorSpace,
        size: usize,
        format: spektrafilm_lut::LutFileFormat,
        output: &Path,
    ) -> Result<()> {
        lut_bake::bake_universal_lut(
            self,
            recipe,
            store,
            input_space,
            output_space,
            size,
            format,
            output,
        )
    }

    pub fn bake_lumix_lut(
        &self,
        recipe: &StudioRecipe,
        store: &UserStore,
        input_space: LutColorSpace,
        size: usize,
        output: &Path,
    ) -> Result<()> {
        lut_bake::bake_lumix_lut(self, recipe, store, input_space, size, output)
    }

    fn run_spektrafilm_core(
        &self,
        input_linear_rec2020: &ImageBuf,
        recipe: &StudioRecipe,
        overlay_dir: Option<&Path>,
        backend: &dyn ComputeBackend,
        mut cache: Option<&mut StudioRenderCache>,
    ) -> Result<ImageBuf> {
        let film_arc = self
            .load_profile_with_overlay_cached(
                cache.as_deref_mut(),
                &recipe.film_profile,
                overlay_dir,
            )
            .with_context(|| format!("failed to load film profile '{}'", recipe.film_profile))?;
        let film = film_arc.as_ref();

        // CRITICAL FIX: Positive (slide / reversal) films such as Fujifilm Provia 100F,
        // Velvia 100, Kodak Ektachrome 100, Kodachrome 64, and Tri-X Reversal 7266 are positive
        // transparencies. Printing them onto a negative paper like `kodak_portra_endura` inverts
        // all colors! Always route positive films through direct slide scanning unless the user
        // explicitly enables `force_print_positive` (cross-process experiment).
        let direct_negative_scan = recipe.direct_negative_scan && !film.is_positive();
        let effective_scan_film = if film.is_positive() && !recipe.force_print_positive {
            true
        } else if direct_negative_scan {
            true
        } else {
            recipe.scan_film
        };

        let print_name = if effective_scan_film {
            recipe.film_profile.clone()
        } else if let Some(ref p) = recipe.print_profile {
            p.clone()
        } else if let Some(ref target) = film.info.target_print {
            target.clone()
        } else if film.is_bw() {
            "kodak_2302".to_string()
        } else {
            "kodak_portra_endura".to_string()
        };

        let print_arc = if effective_scan_film {
            film_arc.clone()
        } else {
            self.load_profile_with_overlay_cached(cache.as_deref_mut(), &print_name, overlay_dir)
                .with_context(|| format!("failed to load print profile '{print_name}'"))?
        };
        let mut params = recipe.runtime.clone();
        params.io.input_color_space = "ITU-R BT.2020".to_string();
        params.io.input_cctf_decoding = false;
        params.io.output_color_space = "ITU-R BT.2020".to_string();
        params.io.output_cctf_encoding = false;
        // Upstream cam16ucs output gamut compression only supports sRGB output;
        // explicitly disable it in wide-gamut BT.2020 interchange to avoid error spam.
        params.io.output_gamut_compress.algorithm = "off".to_string();
        params.io.scan_film = effective_scan_film;
        params.io.scan_negative_invert = effective_scan_film && direct_negative_scan;
        params.io.crop = false;
        params.io.upscale_factor = 1.0;
        params.settings.preview_mode = false;

        // Honor film format mm down to 8mm (4.8mm)
        params.camera.film_format_mm = params.camera.film_format_mm.clamp(4.0, 300.0);

        // Support updated spectral LUTs / neutral_filters from overlay when complete
        let effective_data_dir = overlay_dir
            .filter(|ov| ov.join("luts").is_dir() && ov.join("filters").is_dir())
            .unwrap_or(&self.data_dir);

        let color_sat = recipe.grain_style.color_saturation.clamp(0.0, 1.5);
        let grain_active = params.film_render.grain.active;
        let mono_override =
            grain_active && !film.is_bw() && (color_sat - 1.0).abs() >= 0.01 && color_sat <= 0.01;
        let apply_chroma_sat =
            grain_active && !film.is_bw() && (color_sat - 1.0).abs() >= 0.01 && color_sat > 0.01;

        let cache_key = cache.as_deref().map(|_| {
            // The grain seed advances per frame and must not invalidate the
            // calibrated pipeline cache. Hash all other parameters directly
            // instead of allocating a JSON string on every frame.
            let grain_seed = params.film_render.grain.seed;
            params.film_render.grain.seed = 0;
            let params_fingerprint = stable_fingerprint(&params);
            params.film_render.grain.seed = grain_seed;
            CorePipelineKey {
                film_profile: recipe.film_profile.clone(),
                print_name: print_name.clone(),
                overlay_dir: overlay_dir.map(|p| p.to_path_buf()),
                effective_data_dir: effective_data_dir.to_path_buf(),
                effective_scan_film,
                mono_override,
                params_fingerprint,
            }
        });

        if let (Some(cache), Some(key)) = (cache.as_deref_mut(), cache_key.as_ref()) {
            if let Some(entry) = cache.core_pipeline.as_mut().filter(|e| e.key == *key) {
                entry.pipeline.params.film_render.grain.seed = params.film_render.grain.seed;
                entry.pipeline.params.film_render.grain.monochrome = if mono_override {
                    true
                } else if entry.spectral_ok {
                    entry.film_is_bw
                } else {
                    params.film_render.grain.monochrome
                };
                let mut out = run_pipeline_borrowed_prepared(
                    &entry.pipeline,
                    &mut entry.resident,
                    input_linear_rec2020,
                    backend,
                );
                if apply_chroma_sat {
                    apply_grain_chroma_saturation(&mut out, color_sat);
                }
                return Ok(out);
            }
        }

        let mut build_params = params.clone();
        if mono_override {
            build_params.film_render.grain.monochrome = true;
        }
        let (mut pipeline, spectral_ok) = match Pipeline::new_with_spectral(
            film_arc.as_ref().clone(),
            print_arc.as_ref().clone(),
            build_params.clone(),
            effective_data_dir,
        ) {
            Ok(pipeline) => (pipeline, true),
            Err(e) => {
                tracing::warn!("falling back to non-spectral pipeline: {e}");
                (
                    Pipeline::new(
                        film_arc.as_ref().clone(),
                        print_arc.as_ref().clone(),
                        build_params,
                    ),
                    false,
                )
            }
        };
        // Note: Pipeline::new_with_spectral resets grain.monochrome = film.is_bw(),
        // so re-apply monochrome override on the constructed pipeline when requested!
        if mono_override {
            pipeline.params.film_render.grain.monochrome = true;
        }

        let mut resident = None;
        let mut out = run_pipeline_borrowed_prepared(
            &pipeline,
            &mut resident,
            input_linear_rec2020,
            backend,
        );
        if apply_chroma_sat {
            apply_grain_chroma_saturation(&mut out, color_sat);
        }

        if let (Some(cache), Some(key)) = (cache.as_deref_mut(), cache_key) {
            cache.core_pipeline = Some(CachedCorePipeline {
                key,
                pipeline,
                spectral_ok,
                film_is_bw: film_arc.is_bw(),
                resident,
            });
        }

        Ok(out)
    }

    /// Execute darkroom double exposure modes B (`NegativeSandwich`, Beer-Lambert `D1 + D2`)
    /// and C (`PaperSplitPrint`, linear additive enlarger paper irradiance before paper H&D curve).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_darkroom_double_exposure(
        &self,
        exp1_prep: &ImageBuf,
        exp2_prep: &ImageBuf,
        recipe: &StudioRecipe,
        de: &crate::recipe::DoubleExposureParams,
        coord: FullFrameCoord,
        overlay_dir: Option<&Path>,
        backend: &dyn ComputeBackend,
    ) -> Result<ImageBuf> {
        let film1_id = if recipe.film_profile.trim().is_empty() {
            "kodak_portra_400"
        } else {
            recipe.film_profile.as_str()
        };
        let film1 = self
            .load_profile_with_overlay(film1_id, overlay_dir)
            .with_context(|| format!("failed to load film profile '{film1_id}'"))?;
        let film2_id = de.second_film_profile.as_deref().unwrap_or(film1_id);
        let film2 = self
            .load_profile_with_overlay(film2_id, overlay_dir)
            .unwrap_or_else(|_| film1.clone());

        let effective_scan_film = if film1.is_positive() && !recipe.force_print_positive {
            true
        } else {
            recipe.scan_film
        };

        let print_name = if effective_scan_film {
            film1_id.to_string()
        } else if let Some(ref p) = recipe.print_profile {
            p.clone()
        } else if let Some(ref target) = film1.info.target_print {
            target.clone()
        } else if film1.is_bw() {
            "kodak_2302".to_string()
        } else {
            "kodak_portra_endura".to_string()
        };
        let print1 = if effective_scan_film {
            film1.clone()
        } else {
            self.load_profile_with_overlay(&print_name, overlay_dir)
                .with_context(|| format!("failed to load print profile '{print_name}'"))?
        };

        let effective_data_dir = overlay_dir
            .filter(|ov| ov.join("luts").is_dir() && ov.join("filters").is_dir())
            .unwrap_or(&self.data_dir);

        let build_params = |scan_flag: bool, gamma_mult: f32, mono_override: bool| {
            let mut p = recipe.runtime.clone();
            p.io.input_color_space = "ITU-R BT.2020".to_string();
            p.io.input_cctf_decoding = false;
            p.io.output_color_space = "ITU-R BT.2020".to_string();
            p.io.output_cctf_encoding = false;
            p.io.output_gamut_compress.algorithm = "off".to_string();
            p.io.scan_film = scan_flag;
            p.io.crop = false;
            p.io.upscale_factor = 1.0;
            p.settings.preview_mode = false;
            p.camera.auto_exposure = false;
            p.camera.film_format_mm = p.camera.film_format_mm.clamp(4.0, 300.0);
            p.film_render.density_curve_gamma =
                (p.film_render.density_curve_gamma * gamma_mult).clamp(0.4, 2.5);
            if mono_override {
                p.film_render.grain.monochrome = true;
            }
            p
        };

        let color_sat = recipe.grain_style.color_saturation.clamp(0.0, 1.5);
        let mono_override =
            recipe.runtime.film_render.grain.active && !film1.is_bw() && color_sat <= 0.01;

        let p1_params = build_params(effective_scan_film, 1.0, mono_override);
        let mut pipe1 = Pipeline::new_with_spectral(
            film1.clone(),
            print1.clone(),
            p1_params.clone(),
            effective_data_dir,
        )
        .unwrap_or_else(|e| {
            tracing::warn!("falling back to non-spectral pipeline1: {e}");
            Pipeline::new(film1.clone(), print1.clone(), p1_params.clone())
        });
        if mono_override {
            pipe1.params.film_render.grain.monochrome = true;
        }

        let scan_film2 = if film2.is_positive() && !recipe.force_print_positive {
            true
        } else {
            effective_scan_film
        };
        let p2_params = build_params(scan_film2, de.exp2_density_gamma, mono_override);
        let print2 = if scan_film2 {
            film2.clone()
        } else {
            print1.clone()
        };
        let mut pipe2 = Pipeline::new_with_spectral(
            film2.clone(),
            print2.clone(),
            p2_params.clone(),
            effective_data_dir,
        )
        .unwrap_or_else(|e| {
            tracing::warn!("falling back to non-spectral pipeline2: {e}");
            Pipeline::new(film2.clone(), print2.clone(), p2_params.clone())
        });
        if mono_override {
            pipe2.params.film_render.grain.monochrome = true;
        }

        let d1 = pipe1.film_to_density(exp1_prep, backend);
        let d2 = pipe2.film_to_density(exp2_prep, backend);

        let mut out = match de.mode {
            DoubleExposureMode::NegativeSandwich => {
                // Beer-Lambert optical density stacking: D_total = w1*m1*D1 + w2*m2*D2
                let d_total = double_exposure::combine_sandwich_densities(&d1, &d2, coord, de);
                let extra_base = (de.sandwich_base_layers - 1.0).max(0.0) as f64;
                pipe1.print_and_scan_from_density(
                    &d_total,
                    extra_base,
                    de.darkroom_enlarger_comp_ev as f64,
                    backend,
                )
            }
            DoubleExposureMode::PaperSplitPrint => {
                if effective_scan_film {
                    // Positive slide guard: combine linearly scanned positive projections so slides never invert!
                    let s1 = pipe1.print_and_scan_from_density(&d1, 0.0, 0.0, backend);
                    let s2 = pipe2.print_and_scan_from_density(&d2, 0.0, 0.0, backend);
                    double_exposure::combine_paper_exposures(&s1, &s2, coord, de)
                } else {
                    // Negative split-print: sum linear enlarger paper irradiances before paper H&D curve
                    let raw_p1 = pipe1.expose_paper_linear_raw(&d1, backend);
                    let raw_p2 = pipe2.expose_paper_linear_raw(&d2, backend);
                    let raw_total =
                        double_exposure::combine_paper_exposures(&raw_p1, &raw_p2, coord, de);
                    pipe1.develop_paper_and_scan(&raw_total, backend)
                }
            }
            DoubleExposureMode::InCameraEmulsion => {
                unreachable!("InCameraEmulsion handled before run_darkroom_double_exposure")
            }
        };

        if recipe.runtime.film_render.grain.active
            && !film1.is_bw()
            && color_sat > 0.01
            && (color_sat - 1.0).abs() >= 0.01
        {
            apply_grain_chroma_saturation(&mut out, color_sat);
        }
        Ok(out)
    }
}

/// Adjust high-frequency chroma micro-fluctuation (color grain) relative to luminance grain
/// while preserving macro image colors. `sat = 0.0` removes micro chroma grain, `1.0` is identity,
/// `>1.0` boosts dye-cloud color grain slightly.
fn apply_grain_chroma_saturation(img: &mut ImageBuf, sat: f32) {
    let w = img.width as usize;
    let h = img.height as usize;
    if w < 3 || h < 3 {
        return;
    }
    let smooth = gaussian::gaussian_blur(img, 1.4);
    let sat_f = sat as f64;
    img.data
        .par_chunks_exact_mut(3)
        .zip(smooth.data.par_chunks_exact(3))
        .for_each(|(px, sm)| {
            let dr = to_f64(px[0]) - to_f64(sm[0]);
            let dg = to_f64(px[1]) - to_f64(sm[1]);
            let db = to_f64(px[2]) - to_f64(sm[2]);
            let dl = 0.2627 * dr + 0.6780 * dg + 0.0593 * db;
            let nr = to_f64(sm[0]) + dl + (dr - dl) * sat_f;
            let ng = to_f64(sm[1]) + dl + (dg - dl) * sat_f;
            let nb = to_f64(sm[2]) + dl + (db - dl) * sat_f;
            px[0] = from_f64(nr.clamp(0.0, 2.0));
            px[1] = from_f64(ng.clamp(0.0, 2.0));
            px[2] = from_f64(nb.clamp(0.0, 2.0));
        });
}

pub fn guard_non_destructive(input: &Path, output: &Path, overwrite: bool) -> Result<()> {
    if !overwrite {
        if output.exists() {
            bail!(
                "refusing to overwrite existing output '{}' (pass overwrite=true to allow)",
                output.display()
            );
        }
        if let (Ok(cin), Ok(cout)) = (input.canonicalize(), output.canonicalize()) {
            if cin == cout {
                bail!("refusing to overwrite input image '{}'", input.display());
            }
        }
    }
    Ok(())
}

/// Optional optical micro-softening and smooth highlight headroom compression for sharp digital/AI images.
pub fn apply_preconditioning(img: &ImageBuf, pre: &PreConditioningParams) -> ImageBuf {
    let mut work = if pre.softening_sigma > 0.05 {
        gaussian::gaussian_blur(img, pre.softening_sigma)
    } else {
        img.clone()
    };
    apply_preconditioning_highlight_in_place(&mut work, pre);
    work
}

/// In-place variant of the highlight-headroom half of pre-conditioning.
fn apply_preconditioning_highlight_in_place(work: &mut ImageBuf, pre: &PreConditioningParams) {
    let h = pre.highlight_headroom.clamp(0.0, 1.0) as f64;
    if h > 0.001 {
        let knee = 0.65;
        let strength = h * 1.5;
        work.data.par_iter_mut().for_each(|v| {
            let x = to_f64(*v).max(0.0);
            let out = if x > knee {
                let excess = x - knee;
                knee + excess / (1.0 + strength * excess)
            } else {
                x
            };
            *v = from_f64(out);
        });
    }
}

/// Apply pre-conditioning in place on an owned frame buffer, avoiding the
/// extra full-frame clone when neither softening nor headroom compression is
/// active and reusing the existing buffer when softening is active.
fn apply_preconditioning_in_place(work: &mut ImageBuf, pre: &PreConditioningParams) {
    if pre.softening_sigma > 0.05 {
        let softened = gaussian::gaussian_blur(work, pre.softening_sigma);
        *work = softened;
    }
    apply_preconditioning_highlight_in_place(work, pre);
}

/// Convert linear `ITU-R BT.2020` -> LUT encoded input space -> apply tetrahedral LUT -> decode output back to linear `ITU-R BT.2020`.
///
/// For `LutColorSpace::VLog` (Panasonic V-Log `.cube` / `.vlt`), LUTs are camera-log-to-display-RGB look transforms:
/// input is encoded via V-Gamut + V-Log OETF, and output is decoded from display sRGB/Rec.709 into linear Rec.2020.
/// Strength blending is always performed in linear `ITU-R BT.2020` so partial strengths work cleanly across log/display LUTs.
/// In-place variant of [`apply_lut_to_linear_rec2020`].
pub fn apply_lut_to_linear_rec2020_in_place(
    img: &mut ImageBuf,
    lut: &Lut3D,
    space: LutColorSpace,
    strength: f32,
) {
    let s = strength.clamp(0.0, 1.0) as f64;
    if s <= 0.0 {
        return;
    }

    let (xyz_to_in, in_enc_fn, out_to_xyz, out_dec_fn): (
        &[[f64; 3]; 3],
        fn(f64) -> f64,
        &[[f64; 3]; 3],
        fn(f64) -> f64,
    ) = match space {
        LutColorSpace::Srgb => (
            &XYZ_TO_SRGB_F64,
            srgb_encode_f64,
            &SRGB_TO_XYZ_F64,
            srgb_decode_f64,
        ),
        LutColorSpace::AdobeRgb => (
            &XYZ_TO_ADOBE_RGB_F64,
            adobe_rgb_encode,
            &ADOBE_RGB_TO_XYZ_F64,
            adobe_rgb_decode,
        ),
        LutColorSpace::DisplayP3 => (
            &XYZ_TO_DISPLAY_P3_F64,
            srgb_encode_f64,
            &DISPLAY_P3_TO_XYZ_F64,
            srgb_decode_f64,
        ),
        LutColorSpace::VLog => (
            &XYZ_TO_VGAMUT_F64,
            vlog_encode,
            &SRGB_TO_XYZ_F64,
            srgb_decode_f64,
        ),
        LutColorSpace::SLog3 => (
            &XYZ_TO_SGAMUT3_CINE_F64,
            slog3_encode,
            &SRGB_TO_XYZ_F64,
            srgb_decode_f64,
        ),
        LutColorSpace::CLog3 => (
            &XYZ_TO_CANON_CINEMA_GAMUT_F64,
            clog3_encode,
            &SRGB_TO_XYZ_F64,
            srgb_decode_f64,
        ),
        LutColorSpace::NLog => (
            &XYZ_TO_REC2020_F64,
            nlog_encode,
            &SRGB_TO_XYZ_F64,
            srgb_decode_f64,
        ),
        LutColorSpace::FLog2 => (
            &XYZ_TO_FGAMUT_F64,
            flog2_encode,
            &SRGB_TO_XYZ_F64,
            srgb_decode_f64,
        ),
        LutColorSpace::AppleLog => (
            &XYZ_TO_REC2020_F64,
            apple_log_encode,
            &SRGB_TO_XYZ_F64,
            srgb_decode_f64,
        ),
    };

    img.par_pixels_mut().for_each(|px| {
        let lin_2020 = [to_f64(px[0]), to_f64(px[1]), to_f64(px[2])];
        let lin_in = convert_rgb_linear(lin_2020, &REC2020_TO_XYZ_F64, xyz_to_in);
        let enc = [
            in_enc_fn(lin_in[0]) as f32,
            in_enc_fn(lin_in[1]) as f32,
            in_enc_fn(lin_in[2]) as f32,
        ];
        let mapped_enc = lut.sample_tetrahedral(enc);
        let mapped_lin_out = [
            out_dec_fn(mapped_enc[0] as f64),
            out_dec_fn(mapped_enc[1] as f64),
            out_dec_fn(mapped_enc[2] as f64),
        ];
        let mapped_2020 = convert_rgb_linear(mapped_lin_out, out_to_xyz, &XYZ_TO_REC2020_F64);
        for c in 0..3 {
            let blended = lin_2020[c] * (1.0 - s) + mapped_2020[c].max(0.0) * s;
            px[c] = from_f64(blended.max(0.0));
        }
    });
}

pub fn apply_lut_to_linear_rec2020(
    img: &ImageBuf,
    lut: &Lut3D,
    space: LutColorSpace,
    strength: f32,
) -> ImageBuf {
    let mut out = img.clone();
    apply_lut_to_linear_rec2020_in_place(&mut out, lut, space, strength);
    out
}

pub(crate) fn build_pre_film_spatial_gpu_params(
    w: u32,
    h: u32,
    coord: FullFrameCoord,
    ca: &crate::recipe::ChromaticAberrationParams,
    co: &crate::recipe::CreativeOpticsParams,
    ca_active: bool,
    vig_active: bool,
) -> spektrafilm_gpu::PreFilmSpatialGpuParams {
    let full_w = coord.full_width.max(w) as f32;
    let full_h = coord.full_height.max(h) as f32;
    let full_long = full_w.max(full_h);
    let aspect = full_w / full_h.max(1.0);
    let fin = |v: f32, d: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
    let mid = fin(co.vignette_midpoint, 0.55, 0.05, 1.0);
    let feather = fin(co.vignette_feather, 0.65, 0.08, 1.0);
    let half_f = (feather * 0.55).max(0.06);
    let r0 = (mid - half_f).max(0.0);
    let r1 = (mid + half_f).max(r0 + 0.04);
    spektrafilm_gpu::PreFilmSpatialGpuParams {
        full_width: coord.full_width.max(w),
        full_height: coord.full_height.max(h),
        origin_x: coord.origin_x,
        origin_y: coord.origin_y,
        ca_active,
        vig_active,
        ca_cx: ca.center_x.clamp(0.3, 0.7) * full_w,
        ca_cy: ca.center_y.clamp(0.3, 0.7) * full_h,
        ca_half_diag: (0.5 * full_w).hypot(0.5 * full_h).max(1.0),
        ca_max_disp: ca.lateral_strength.clamp(0.0, 1.0) * 0.0065 * full_long,
        ca_red_cyan: ca.red_cyan.clamp(-1.0, 1.0),
        ca_blue_yellow: ca.blue_yellow.clamp(-1.0, 1.0),
        ca_rad_pow: ca.radial_power.clamp(1.0, 3.0),
        vig_amount: fin(co.vignette_amount, 0.0, -1.0, 1.0),
        vig_r0: r0,
        vig_r1: r1,
        vig_cx: fin(co.vignette_center_x, 0.5, 0.0, 1.0),
        vig_cy: fin(co.vignette_center_y, 0.5, 0.0, 1.0),
        vig_aspect_x: aspect.max(1.0),
        vig_aspect_y: (1.0 / aspect).max(1.0),
        taps: chromatic_aberration::spectral_kernel_taps(),
    }
}

#[cfg(test)]
mod cache_key_tests {
    use super::*;
    use spektrafilm_core::params::RuntimeParams;

    #[test]
    fn runtime_params_fingerprint_is_stable_and_sensitive() {
        let baseline = RuntimeParams::default();
        assert_eq!(
            stable_fingerprint(&baseline),
            stable_fingerprint(&RuntimeParams::default())
        );

        let mut ev = RuntimeParams::default();
        ev.camera.exposure_compensation_ev = 0.75;
        assert_ne!(
            stable_fingerprint(&baseline),
            stable_fingerprint(&ev),
            "exposure compensation must change the calibration key"
        );

        let mut grain_blur = RuntimeParams::default();
        grain_blur.film_render.grain.blur += 0.1;
        assert_ne!(
            stable_fingerprint(&baseline),
            stable_fingerprint(&grain_blur),
            "look parameters must change the key"
        );

        let mut method = RuntimeParams::default();
        method.camera.auto_exposure_method = "spot".to_string();
        assert_ne!(
            stable_fingerprint(&baseline),
            stable_fingerprint(&method),
            "string parameters must change the key"
        );

        let mut seed_a = RuntimeParams::default();
        seed_a.film_render.grain.seed = 41;
        let mut seed_b = RuntimeParams::default();
        seed_b.film_render.grain.seed = 99;
        assert_ne!(
            stable_fingerprint(&seed_a),
            stable_fingerprint(&seed_b),
            "the raw serializer must distinguish seeds"
        );
        seed_a.film_render.grain.seed = 0;
        seed_b.film_render.grain.seed = 0;
        assert_eq!(
            stable_fingerprint(&seed_a),
            stable_fingerprint(&seed_b),
            "callers zero the seed before fingerprinting"
        );
    }

    #[test]
    fn post_film_stage_checkpoint_matches_uncached_and_invalidates_properly() {
        let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("data");
        let engine = StudioEngine::new_cpu_only(data_dir).unwrap();
        let tmp = std::env::temp_dir().join(format!("sf_stage_cache_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let store = UserStore::new(&tmp);

        let mut img = ImageBuf::new(64, 48);
        for y in 0..48u32 {
            for x in 0..64u32 {
                img.set(
                    x,
                    y,
                    [
                        from_f64(0.1 + 0.7 * (x as f64 / 63.0)),
                        from_f64(0.15 + 0.5 * (y as f64 / 47.0)),
                        from_f64(0.25),
                    ],
                );
            }
        }

        let mut prepared = engine.prepare_render_with_stage_cache();
        let mut r = StudioRecipe::default();
        r.film_profile = "kodak_portra_400".into();
        r.runtime.camera.auto_exposure = false;
        r.runtime.film_render.grain.active = false;
        r.runtime.film_render.halation.active = false;

        // 1. Prime cache
        let cached_base = prepared
            .render_image_with_context(&img, &r, &store, None, Some(ExportBackend::CpuF64), None, None, None, None)
            .unwrap()
            .unwrap();
        let fresh_base = engine
            .render_image(&img, &r, &store, None, Some(ExportBackend::CpuF64))
            .unwrap();
        assert_eq!(cached_base.linear_rec2020.data, fresh_base.linear_rec2020.data);

        // 2. Post-film changes (scratches, scanner_fx, reference_grade monochrome) must match uncached bit-for-bit
        r.scanner_fx.light_noise_amount = 0.25;
        r.analog_defects.scratches.active = true;
        r.analog_defects.scratches.scratch_density = 0.6;
        r.analog_defects.scratches.emulsion_color_scratches = 1.0;
        r.analog_defects.scratches.seed = 9001;
        r.reference_grade.active = true;
        r.reference_grade.strength = 1.0;
        r.reference_grade.chroma_matrix = [[0.0, 0.0], [0.0, 0.0]];

        let cached_post = prepared
            .render_image_with_context(&img, &r, &store, None, Some(ExportBackend::CpuF64), None, None, None, None)
            .unwrap()
            .unwrap();
        let fresh_post = engine
            .render_image(&img, &r, &store, None, Some(ExportBackend::CpuF64))
            .unwrap();
        assert_eq!(cached_post.linear_rec2020.data, fresh_post.linear_rec2020.data);

        // 3. Pre-film change (crop + exposure) must invalidate checkpoint & match uncached bit-for-bit
        r.crop = crate::recipe::CropParams::centered_for_aspect(
            64,
            48,
            crate::recipe::CropAspectPreset::XPan,
            crate::recipe::CropOrientation::Landscape,
        );
        r.runtime.camera.exposure_compensation_ev = 0.5;
        let cached_crop = prepared
            .render_image_with_context(&img, &r, &store, None, Some(ExportBackend::CpuF64), None, None, None, None)
            .unwrap()
            .unwrap();
        let fresh_crop = engine
            .render_image(&img, &r, &store, None, Some(ExportBackend::CpuF64))
            .unwrap();
        assert_eq!(
            (cached_crop.linear_rec2020.width, cached_crop.linear_rec2020.height),
            (fresh_crop.linear_rec2020.width, fresh_crop.linear_rec2020.height)
        );
        assert_eq!(cached_crop.linear_rec2020.data, fresh_crop.linear_rec2020.data);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn render_film_thumbnail_distinguishes_portra_velvia_and_hp5() {
        let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("data");
        let engine = StudioEngine::new_cpu_only(data_dir).unwrap();
        let tmp = std::env::temp_dir().join(format!("sf_film_thumb_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let store = UserStore::new(&tmp);

        let mut img = ImageBuf::new(24, 16);
        for y in 0..16u32 {
            for x in 0..24u32 {
                let u = x as f64 / 23.0;
                let v = y as f64 / 15.0;
                img.set(
                    x,
                    y,
                    [
                        from_f64(0.08 + 0.72 * u),
                        from_f64(0.12 + 0.55 * v),
                        from_f64(0.18 + 0.60 * (1.0 - u)),
                    ],
                );
            }
        }

        let films = engine.list_film_profile_summaries(None).unwrap();
        let find = |id: &str| {
            films
                .iter()
                .find(|f| f.id == id)
                .unwrap_or_else(|| panic!("missing profile {id}"))
                .clone()
        };
        let portra = find("kodak_portra_400");
        let velvia = find("fujifilm_velvia_50");
        let hp5 = find("ilford_hp5_plus");

        let mut prepared = engine.prepare_render();
        let out_portra = prepared.render_film_thumbnail(&img, &portra, &store).unwrap();
        let out_velvia = prepared.render_film_thumbnail(&img, &velvia, &store).unwrap();
        let out_hp5 = prepared.render_film_thumbnail(&img, &hp5, &store).unwrap();

        for out in [&out_portra, &out_velvia, &out_hp5] {
            assert_eq!((out.width, out.height), (24, 16));
        }
        let mean_abs_diff = |a: &ImageBuf, b: &ImageBuf| -> f64 {
            a.data
                .iter()
                .zip(b.data.iter())
                .map(|(x, y)| (to_f64(*x) - to_f64(*y)).abs())
                .sum::<f64>()
                / a.data.len() as f64
        };
        assert!(mean_abs_diff(&out_portra, &out_velvia) > 0.01);
        assert!(mean_abs_diff(&out_portra, &out_hp5) > 0.01);
        assert!(mean_abs_diff(&out_velvia, &out_hp5) > 0.01);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn gpu_pre_film_spatial_matches_cpu_parity() {
        let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("data");
        let engine = StudioEngine::new(data_dir).unwrap();
        if !engine.has_gpu() {
            eprintln!("SKIP gpu_pre_film_spatial_matches_cpu_parity: no GPU adapter");
            return;
        }
        let mut img = ImageBuf::new(160, 108);
        for y in 0..108u32 {
            for x in 0..160u32 {
                let u = x as f64 / 159.0;
                let v = y as f64 / 107.0;
                let checker = if ((x / 8) + (y / 8)) % 2 == 0 { 0.85 } else { 0.12 };
                img.set(
                    x,
                    y,
                    [
                        from_f64(0.05 + 0.75 * u * checker),
                        from_f64(0.08 + 0.72 * v * checker),
                        from_f64(0.10 + 0.70 * (1.0 - u) * checker),
                    ],
                );
            }
        }
        let mut ca = crate::recipe::ChromaticAberrationParams::default();
        ca.active = true;
        ca.lateral_strength = 0.75;
        ca.axial_strength = 0.0;
        let mut co = crate::recipe::CreativeOpticsParams::default();
        co.active = true;
        co.vignette_amount = -0.65;
        co.vignette_center_x = 0.42;
        co.vignette_center_y = 0.56;
        let bokeh = crate::recipe::VintageBokehParams::default();
        let coord = FullFrameCoord::full(160, 108);

        let mut cpu_out = chromatic_aberration::apply_chromatic_aberration(&img, &ca, &bokeh, None, coord);
        analog_defects::apply_creative_optics_in_place(&mut cpu_out, &co, coord);

        let p = build_pre_film_spatial_gpu_params(160, 108, coord, &ca, &co, true, true);
        let gpu_backend = engine.select_backend(ExportBackend::GpuF32);
        let gpu_out = gpu_backend
            .try_pre_film_spatial(&img, &p)
            .expect("GPU pre_film_spatial should succeed");

        let max_diff = cpu_out
            .data
            .iter()
            .zip(gpu_out.data.iter())
            .map(|(a, b)| (to_f64(*a) - to_f64(*b)).abs())
            .fold(0.0f64, f64::max);
        eprintln!(
            "PRE_FILM_SPATIAL_PARITY adapter={} max_abs_diff={max_diff:.6}",
            engine.active_adapter_summary()
        );
        assert!(
            max_diff < 0.01,
            "GPU pre_film_spatial diverged from CPU: max_abs_diff={max_diff}"
        );
    }
}

/// Infer `ExportFormat` from an output file extension if recognized (keeps `Png16` when `.png` and fallback is `Png16`).
pub fn infer_export_format(
    path: &Path,
    fallback: crate::recipe::ExportFormat,
) -> crate::recipe::ExportFormat {
    use crate::recipe::ExportFormat;
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => ExportFormat::Jpeg,
        Some("png") => {
            if fallback == ExportFormat::Png16 {
                ExportFormat::Png16
            } else {
                ExportFormat::Png8
            }
        }
        Some("tif" | "tiff") => {
            if fallback == ExportFormat::Tiff8 {
                ExportFormat::Tiff8
            } else {
                ExportFormat::Tiff16
            }
        }
        Some("webp") => {
            if fallback == ExportFormat::WebpLossless {
                ExportFormat::WebpLossless
            } else {
                ExportFormat::Webp
            }
        }
        Some("avif") => ExportFormat::Avif,
        Some("jxl") => ExportFormat::Jxl,
        Some("exr") => ExportFormat::Exr,
        Some("bmp") => ExportFormat::Bmp,
        _ => fallback,
    }
}

/// Bilinear downscale keeping aspect ratio so `max(w, h) <= max_dim`. Never upscales.
pub fn resize_max_dim(img: &ImageBuf, max_dim: u32) -> ImageBuf {
    let long = img.width.max(img.height);
    if long <= max_dim || max_dim == 0 {
        return img.clone();
    }
    let scale = max_dim as f64 / long as f64;
    let dst_w = ((img.width as f64 * scale).round() as u32).max(1);
    let dst_h = ((img.height as f64 * scale).round() as u32).max(1);

    let mut out = ImageBuf::new(dst_w, dst_h);
    let sx_ratio = img.width as f64 / dst_w as f64;
    let sy_ratio = img.height as f64 / dst_h as f64;
    let max_x = (img.width - 1) as f64;
    let max_y = (img.height - 1) as f64;

    out.par_rows_mut().enumerate().for_each(|(y, row)| {
        let sy = ((y as f64 + 0.5) * sy_ratio - 0.5).clamp(0.0, max_y);
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(img.height - 1);
        let fy = sy - y0 as f64;
        for x in 0..dst_w {
            let sx = ((x as f64 + 0.5) * sx_ratio - 0.5).clamp(0.0, max_x);
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(img.width - 1);
            let fx = sx - x0 as f64;

            let p00 = img.get(x0, y0);
            let p10 = img.get(x1, y0);
            let p01 = img.get(x0, y1);
            let p11 = img.get(x1, y1);
            for c in 0..3 {
                let top = to_f64(p00[c]) * (1.0 - fx) + to_f64(p10[c]) * fx;
                let bot = to_f64(p01[c]) * (1.0 - fx) + to_f64(p11[c]) * fx;
                row[(x as usize) * 3 + c] = from_f64(top * (1.0 - fy) + bot * fy);
            }
        }
    });
    out
}
