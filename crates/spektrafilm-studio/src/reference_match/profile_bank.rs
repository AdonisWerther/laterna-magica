//! Precomputed scene-neutral 256-patch color-response fingerprint bank over all bundled + overlay
//! Spektrafilm film profiles, respecting Spektrafilm positive direct-scan vs. negative print-paper physics.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

use anyhow::{Context, Result};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use spektrafilm_math::colorspace::{
    SRGB_TO_XYZ_F64, XYZ_TO_REC2020_F64, convert_rgb_linear, srgb_decode_f64,
};
use spektrafilm_math::image::ImageBuf;
use spektrafilm_math::precision::from_f64;

use crate::catalog::{ProfileSummary, apply_stock_physical_defaults, stock_rms_granularity};
use crate::engine::StudioEngine;
use crate::recipe::{ExportBackend, StudioRecipe};
use crate::store::UserStore;

use super::analyze::{ColorSignature, analyze_color_signature};

const BANK_VERSION: u32 = 2;

const REPRESENTATIVE_COLOR_PAPERS: &[&str] = &[
    "fujifilm_crystal_archive_typeii",
    "kodak_portra_endura",
    "kodak_2383",
];

const REPRESENTATIVE_BW_PAPERS: &[&str] = &["ilford_mgrc_deluxe_grade2", "kodak_2302"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileFingerprint {
    pub film_id: String,
    pub film_name: String,
    pub print_profile: Option<String>,
    pub print_name: Option<String>,
    pub scan_film: bool,
    pub is_bw: bool,
    pub is_positive: bool,
    pub is_approximate: bool,
    #[serde(default)]
    pub is_false_color: bool,
    #[serde(default)]
    pub is_experimental_creative: bool,
    pub stock_rms: f32,
    pub antihalation: String,
    pub color: ColorSignature,
}

pub(crate) fn classify_experimental_stock(film_id: &str, display_name: &str) -> (bool, bool) {
    let low = format!("{film_id} {display_name}").to_lowercase();
    let is_false_color = low.contains("infrared")
        || low.contains("aerochrome")
        || low.contains("turquoise")
        || low.contains("lomochrome_purple")
        || low.contains("redscale");
    let is_experimental_creative = is_false_color
        || low.contains("metropolis")
        || low.contains("phoenix");
    (is_false_color, is_experimental_creative)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileColorBank {
    pub bank_version: u32,
    pub fingerprint: String,
    pub entries: Vec<ProfileFingerprint>,
}

static BANK_CACHE: LazyLock<Mutex<HashMap<String, Arc<ProfileColorBank>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static BANK_BUILD_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

/// Build the deterministic 16x16 (256-patch) natural-photography linear Rec.2020 probe chart:
/// - 32 pure neutral gray ramp patches spanning sRGB 0.03..0.97 (clean shadow/mid/highlight tint anchor)
/// - 24 Macbeth ColorChecker natural reflectance patches (skin, sky, foliage, wood, primaries, neutrals)
/// - 200 realistic photographic-gamut patches (6x6x6 grid softly desaturated 42% toward neutral gray so
///   probe chroma matches real photography instead of extreme neon RGB corners)
pub fn build_neutral_probe_chart() -> ImageBuf {
    let mut img = ImageBuf::new(16, 16);
    let mut patches: Vec<[f64; 3]> = Vec::with_capacity(256);

    // 1. 32 pure neutral gray ramp patches evenly spanning display sRGB 0.03..0.97
    for i in 0..32 {
        let s = 0.03 + (i as f64 / 31.0) * 0.94;
        let g = srgb_decode_f64(s).clamp(0.002, 1.0);
        patches.push([g, g, g]);
    }

    // 2. 24 Macbeth ColorChecker-inspired sRGB triples decoded to linear Rec.2020
    const MACBETH_SRGB: [[f64; 3]; 24] = [
        [0.451, 0.322, 0.267], // dark skin
        [0.761, 0.588, 0.510], // light skin
        [0.384, 0.478, 0.616], // blue sky
        [0.341, 0.424, 0.263], // foliage
        [0.522, 0.502, 0.694], // blue flower
        [0.404, 0.741, 0.667], // bluish green
        [0.839, 0.494, 0.173], // orange
        [0.314, 0.357, 0.651], // purplish blue
        [0.757, 0.353, 0.388], // moderate red
        [0.369, 0.235, 0.424], // purple
        [0.616, 0.737, 0.251], // yellow green
        [0.878, 0.639, 0.180], // orange yellow
        [0.220, 0.239, 0.588], // blue
        [0.275, 0.580, 0.286], // green
        [0.686, 0.212, 0.235], // red
        [0.906, 0.780, 0.122], // yellow
        [0.733, 0.337, 0.584], // magenta
        [0.031, 0.522, 0.631], // cyan
        [0.953, 0.953, 0.945], // white
        [0.784, 0.784, 0.784], // neutral 8
        [0.627, 0.627, 0.627], // neutral 6.5
        [0.478, 0.478, 0.478], // neutral 5
        [0.333, 0.333, 0.333], // neutral 3.5
        [0.204, 0.204, 0.204], // black
    ];
    for srgb in MACBETH_SRGB {
        let lin_srgb = [
            srgb_decode_f64(srgb[0]),
            srgb_decode_f64(srgb[1]),
            srgb_decode_f64(srgb[2]),
        ];
        let rec2020 = convert_rgb_linear(lin_srgb, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64);
        patches.push([
            rec2020[0].max(0.0),
            rec2020[1].max(0.0),
            rec2020[2].max(0.0),
        ]);
    }

    // 3. 200 natural photographic gamut samples (6x6x6 cube pulled 42% toward neutral gray so
    //    average chromatic saturation reflects real outdoor/portrait photography, not neon RGB corners)
    const GRID: [f64; 6] = [0.08, 0.24, 0.40, 0.56, 0.72, 0.88];
    for &b in &GRID {
        for &g in &GRID {
            for &r in &GRID {
                let gray = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                // Natural photographic reflectance keeps saturation ~58% of synthetic RGB cube extremes
                let nr = gray + (r - gray) * 0.58;
                let ng = gray + (g - gray) * 0.58;
                let nb = gray + (b - gray) * 0.58;
                let lin_srgb = [srgb_decode_f64(nr), srgb_decode_f64(ng), srgb_decode_f64(nb)];
                let rec2020 = convert_rgb_linear(lin_srgb, &SRGB_TO_XYZ_F64, &XYZ_TO_REC2020_F64);
                patches.push([
                    rec2020[0].max(0.0),
                    rec2020[1].max(0.0),
                    rec2020[2].max(0.0),
                ]);
            }
        }
    }

    for (idx, rgb) in patches.into_iter().take(256).enumerate() {
        let x = (idx % 16) as u32;
        let y = (idx / 16) as u32;
        img.set(x, y, [from_f64(rgb[0]), from_f64(rgb[1]), from_f64(rgb[2])]);
    }
    img
}

/// Strip only spatial/stochastic stages while preserving the full default `hanatos2025` spectral
/// upsampling and enlarger/scanner LUT pipeline used by real user renders and `.cube` LUT exports.
pub(crate) fn strip_spatial_keep_spectral(recipe: &mut StudioRecipe) {
    recipe.film_active = true;
    recipe.runtime.camera.auto_exposure = false;
    recipe.runtime.camera.lens_blur_um = 0.0;
    recipe.runtime.camera.diffusion_filter.active = false;
    recipe.runtime.film_render.grain.active = false;
    recipe.runtime.film_render.halation.active = false;
    recipe.runtime.enlarger.lens_blur = 0.0;
    recipe.runtime.enlarger.diffusion_filter.active = false;
    recipe.runtime.scanner.lens_blur = 0.0;
    recipe.runtime.scanner.unsharp_mask = [0.0, 0.0];
    recipe.preconditioning.softening_sigma = 0.0;
    recipe.preconditioning.highlight_headroom = 0.0;
    recipe.vintage_bokeh.active = false;
    recipe.chromatic_aberration.active = false;
    recipe.analog_defects.light_leaks.active = false;
    recipe.analog_defects.scratches.active = false;
    recipe.paper_frame.active = false;
    recipe.scanner_fx.light_noise_amount = 0.0;
    recipe.scanner_fx.shadow_noise_amount = 0.0;
    recipe.reference_grade.active = false;
}

/// Strip all spatial/stochastic stages so a recipe renders pure color science on the 16x16 probe.
/// Uses the fast analytical `mallett2019` spectral basis for probe screening/optimization (~30x faster
/// than rebuilding the Hanatos 3D TC-LUT on every 256-pixel probe); Top-3 finalists are re-evaluated
/// with full `hanatos2025` spectral upsampling before fitting `ReferenceGradeParams`.
pub(crate) fn strip_spatial_for_probe(recipe: &mut StudioRecipe) {
    strip_spatial_keep_spectral(recipe);
    recipe.runtime.settings.rgb_to_raw_method = "mallett2019".to_string();
    recipe.runtime.settings.use_enlarger_lut = false;
    recipe.runtime.settings.use_scanner_lut = false;
}

pub(crate) fn scalar_stock_rms(film_id: &str) -> f32 {
    stock_rms_granularity(film_id)
        .map(|rgb| ((rgb[0] + rgb[1] + rgb[2]) / 3.0) as f32)
        .unwrap_or(10.0)
}

fn dir_fingerprint(dir: &Path) -> String {
    let mut items: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let meta = entry.metadata().ok();
            let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            items.push(format!("{name}:{len}:{mtime}"));
        }
    }
    items.sort();
    // FNV-1a 64-bit hash of sorted metadata entries
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for s in &items {
        for &b in s.as_bytes() {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
        }
        hash ^= 0xFF;
    }
    format!("v{BANK_VERSION}_{}_{:016x}", items.len(), hash)
}

fn compute_catalog_fingerprint(engine: &StudioEngine, overlay_opt: Option<&Path>) -> String {
    let base_fp = dir_fingerprint(&engine.data_dir().join("profiles"));
    let ov_fp = overlay_opt
        .map(|o| dir_fingerprint(&o.join("profiles")))
        .unwrap_or_else(|| "none".to_string());
    format!("{base_fp}__{ov_fp}")
}

fn candidate_paper_pairings(
    film: &ProfileSummary,
    print_map: &HashMap<String, String>,
) -> Vec<(bool, Option<String>, Option<String>)> {
    if film.is_positive {
        // Spektrafilm physics: positive slide/reversal films scan directly (never negative-printed).
        return vec![(true, None, None)];
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut push_paper = |id: &str| {
        if let Some(name) = print_map.get(id) {
            if seen.insert(id.to_string()) {
                out.push((false, Some(id.to_string()), Some(name.clone())));
            }
        }
    };

    if let Some(ref target) = film.target_print {
        push_paper(target);
    }
    let reps = if film.is_bw {
        REPRESENTATIVE_BW_PAPERS
    } else {
        REPRESENTATIVE_COLOR_PAPERS
    };
    for &p in reps {
        push_paper(p);
    }
    if out.is_empty() {
        // Fallback if custom overlay renamed standard papers: pick first available print paper
        if let Some((id, name)) = print_map.iter().next() {
            out.push((false, Some(id.clone()), Some(name.clone())));
        }
    }
    out
}

pub fn get_or_build_profile_bank(
    engine: &StudioEngine,
    store: &UserStore,
    use_disk_cache: bool,
) -> Result<Arc<ProfileColorBank>> {
    let overlay_dir = store.spektrafilm_overlay_dir();
    let overlay_opt = overlay_dir.is_dir().then_some(overlay_dir.as_path());
    let fp = compute_catalog_fingerprint(engine, overlay_opt);
    let mem_key = format!("{}::{}", engine.data_dir().display(), fp);

    // 1. Fast in-memory cache hit (lock-free of build lock)
    if let Ok(guard) = BANK_CACHE.lock() {
        if let Some(bank) = guard.get(&mem_key) {
            return Ok(bank.clone());
        }
    }

    // Single-flight build guard so parallel callers share one bank build instead of duplicating work
    let _build_guard = BANK_BUILD_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Ok(guard) = BANK_CACHE.lock() {
        if let Some(bank) = guard.get(&mem_key) {
            return Ok(bank.clone());
        }
    }

    // 2. Optional JSON disk cache hit
    let cache_path = store.root().join("cache").join("profile_bank_v2.json");
    if use_disk_cache && cache_path.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&cache_path) {
            if let Ok(bank) = serde_json::from_str::<ProfileColorBank>(&raw) {
                if bank.bank_version == BANK_VERSION
                    && bank.fingerprint == fp
                    && !bank.entries.is_empty()
                {
                    let arc = Arc::new(bank);
                    if let Ok(mut guard) = BANK_CACHE.lock() {
                        guard.insert(mem_key, arc.clone());
                    }
                    return Ok(arc);
                }
            }
        }
    }

    // 3. Build bank in parallel across all bundled + overlay film stocks
    let films = engine
        .list_film_profile_summaries(overlay_opt)
        .context("failed to list film profiles for ProfileColorBank")?;
    let prints = engine
        .list_print_profile_summaries(overlay_opt)
        .context("failed to list print profiles for ProfileColorBank")?;
    let print_map: HashMap<String, String> = prints
        .into_iter()
        .map(|p| (p.id, p.display_name))
        .collect();

    let probe = build_neutral_probe_chart();
    let mut jobs: Vec<(ProfileSummary, bool, Option<String>, Option<String>)> = Vec::new();
    for film in films {
        if film.is_paper_or_print {
            continue;
        }
        for (scan_film, print_id, print_name) in candidate_paper_pairings(&film, &print_map) {
            jobs.push((film.clone(), scan_film, print_id, print_name));
        }
    }

    let entries: Vec<ProfileFingerprint> = jobs
        .par_iter()
        .filter_map(|(film, scan_film, print_id, print_name)| {
            let mut rec = StudioRecipe::default();
            apply_stock_physical_defaults(&mut rec, film);
            rec.scan_film = *scan_film;
            rec.print_profile = print_id.clone();
            rec.force_print_positive = false;
            strip_spatial_for_probe(&mut rec);

            let rendered = engine
                .render_image(&probe, &rec, store, None, Some(ExportBackend::CpuF64))
                .ok()?;
            let color = analyze_color_signature(&rendered.linear_rec2020);
            let (is_false_color, is_experimental_creative) =
                classify_experimental_stock(&film.id, &film.display_name);
            Some(ProfileFingerprint {
                film_id: film.id.clone(),
                film_name: film.display_name.clone(),
                print_profile: print_id.clone(),
                print_name: print_name.clone(),
                scan_film: *scan_film,
                is_bw: film.is_bw,
                is_positive: film.is_positive,
                is_approximate: film.is_approximate,
                is_false_color,
                is_experimental_creative,
                stock_rms: scalar_stock_rms(&film.id),
                antihalation: film.antihalation.clone(),
                color,
            })
        })
        .collect();

    let bank = Arc::new(ProfileColorBank {
        bank_version: BANK_VERSION,
        fingerprint: fp,
        entries,
    });

    if use_disk_cache {
        if let Some(parent) = cache_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&*bank) {
            let _ = std::fs::write(&cache_path, json);
        }
    }

    if let Ok(mut guard) = BANK_CACHE.lock() {
        guard.insert(mem_key, bank.clone());
    }
    Ok(bank)
}
